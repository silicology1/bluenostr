use dioxus_logger::tracing::error;
use nostr_sdk::prelude::*;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::hooks::Session;

/// How many rows a followers/following page renders at a time. Also used
/// as the client-side chunk size when paging over a single "following"
/// event's tags.
pub const LIST_PAGE_SIZE: usize = 30;

/// How many raw kind:3 events we're willing to pull from relays in order
/// to compute a follower *count*. This is a ceiling, not a target — for
/// most accounts we'll get an exact number well under this. For an
/// account with lakhs of followers we deliberately stop here and report
/// an approximate "N+" instead of paying for the full scan.
const FOLLOWER_COUNT_CAP: usize = 1000;

/// A follower/following count that may be exact or a floor, depending on
/// whether the underlying query had to be capped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ApproxCount {
    Exact(usize),
    /// We stopped counting at this many and there were more.
    AtLeast(usize),
}

impl ApproxCount {
    pub fn display(&self) -> String {
        match self {
            ApproxCount::Exact(n) => n.to_string(),
            ApproxCount::AtLeast(n) => format!("{n}+"),
        }
    }
}

/// Fetches the NIP-02 contact list (kind 3) for an arbitrary pubkey and
/// returns the set of pubkeys they follow, as hex strings. Used both for
/// "my" following (`fetch_following`) and for showing someone else's
/// Following page.
///
/// NIP-02 stores the entire follow list as tags on a single replaceable
/// event, so unlike followers there's no relay-side way to page through
/// it — we always fetch the whole list in one event. Relays cap max
/// event size, which naturally bounds how large this can get; page the
/// *rendering* of the result instead (see `LIST_PAGE_SIZE`).
pub async fn fetch_contact_list_for(
    session: &Session,
    target_pubkey_hex: &str,
) -> HashSet<String> {
    let Ok(pubkey) = PublicKey::from_hex(target_pubkey_hex) else {
        return HashSet::new();
    };
    let filter = Filter::new()
        .author(pubkey)
        .kind(Kind::ContactList)
        .limit(1);

    match session
        .client
        .fetch_events(filter, Duration::from_secs(10))
        .await
    {
        Ok(events) => events
            .into_iter()
            .max_by_key(|e| e.created_at)
            .map(|event| {
                event
                    .tags
                    .iter()
                    .filter_map(|t| {
                        let v = t.clone().to_vec();
                        match v.as_slice() {
                            [kind, pubkey_hex, ..] if kind == "p" => Some(pubkey_hex.clone()),
                            _ => None,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Err(e) => {
            error!("failed to fetch contact list: {e}");
            HashSet::new()
        }
    }
}

/// Fetches the current user's NIP-02 contact list (kind 3) from the
/// connected relays and returns the set of followed pubkeys as hex
/// strings. Returns an empty set if no contact list has been published
/// yet, or if the fetch fails.
pub async fn fetch_following(session: &Session) -> HashSet<String> {
    fetch_contact_list_for(session, &session.keys.public_key().to_hex()).await
}

/// A page of followers, newest-active first, plus a cursor to fetch the
/// next page.
pub struct FollowersPage {
    pub authors: Vec<String>,
    /// Pass this back in as `until` to fetch the next page. `None` means
    /// there's nothing more to fetch.
    pub next_cursor: Option<Timestamp>,
}

/// Fetches one page of followers of `target_pubkey_hex`, ordered by the
/// most recently updated contact-list first.
///
/// Nostr has no dedicated "followers" event — this is derived (as NIP-45
/// itself notes) by asking relays for kind:3 events that tag the target
/// as `p`, which is why it's paginated with a plain `limit`/`until`
/// cursor over those raw events rather than over unique followers: a
/// batch of N events can dedupe down to fewer than N distinct people
/// (duplicate/stale revisions of the same author, or someone who has
/// since unfollowed), so we over-fetch a little per page to make that
/// case rare, and it's still an approximation rather than a
/// mathematically exact list — normal for this kind of derived query on
/// Nostr, and the same limitation any client hits.
pub async fn fetch_followers_page(
    session: &Session,
    target_pubkey_hex: &str,
    until: Option<Timestamp>,
    page_size: usize,
) -> FollowersPage {
    let Ok(target) = PublicKey::from_hex(target_pubkey_hex) else {
        return FollowersPage {
            authors: Vec::new(),
            next_cursor: None,
        };
    };

    let raw_limit = (page_size * 2).max(page_size + 10);
    let mut filter = Filter::new()
        .kind(Kind::ContactList)
        .pubkeys(vec![target])
        .limit(raw_limit);
    if let Some(cursor) = until {
        filter = filter.until(cursor);
    }

    match session
        .client
        .fetch_events(filter, Duration::from_secs(10))
        .await
    {
        Ok(events) => {
            let mut events: Vec<Event> = events.into_iter().collect();
            events.sort_by(|a, b| b.created_at.cmp(&a.created_at));
            let fetched_count = events.len();

            let mut seen_authors: HashSet<String> = HashSet::new();
            let mut authors = Vec::new();
            let mut oldest_seen: Option<Timestamp> = None;

            for event in &events {
                oldest_seen = Some(event.created_at);
                let author = event.pubkey.to_hex();
                // Only the newest revision per author counts; since
                // events are sorted newest-first, the first time we see
                // an author here is their current contact list.
                if !seen_authors.insert(author.clone()) {
                    continue;
                }
                let still_following = event.tags.iter().any(|t| {
                    let v = t.clone().to_vec();
                    matches!(v.as_slice(), [kind, pk, ..] if kind == "p" && pk == target_pubkey_hex)
                });
                if still_following {
                    authors.push(author);
                }
                if authors.len() >= page_size {
                    break;
                }
            }

            // If the relay pool handed back at least as many raw events
            // as we asked for, assume there may be more beyond this
            // page.
            let next_cursor = if fetched_count >= raw_limit {
                oldest_seen.map(|ts| Timestamp::from(ts.as_u64().saturating_sub(1)))
            } else {
                None
            };

            FollowersPage { authors, next_cursor }
        }
        Err(e) => {
            error!("failed to fetch followers page: {e}");
            FollowersPage {
                authors: Vec::new(),
                next_cursor: None,
            }
        }
    }
}

/// Computes a follower count for `target_pubkey_hex`, capped at
/// `FOLLOWER_COUNT_CAP` raw events so an account with lakhs of followers
/// doesn't force a full scan just to show a number in a profile header.
/// Returns `ApproxCount::AtLeast` when the cap was hit.
pub async fn fetch_follower_count(
    session: &Session,
    target_pubkey_hex: &str,
) -> ApproxCount {
    let Ok(target) = PublicKey::from_hex(target_pubkey_hex) else {
        return ApproxCount::Exact(0);
    };
    let filter = Filter::new()
        .kind(Kind::ContactList)
        .pubkeys(vec![target])
        .limit(FOLLOWER_COUNT_CAP);

    match session
        .client
        .fetch_events(filter, Duration::from_secs(10))
        .await
    {
        Ok(events) => {
            let events: Vec<Event> = events.into_iter().collect();
            let hit_cap = events.len() >= FOLLOWER_COUNT_CAP;

            let mut latest: HashMap<String, Event> = HashMap::new();
            for event in events {
                let author = event.pubkey.to_hex();
                let is_newer = latest
                    .get(&author)
                    .map(|existing| event.created_at > existing.created_at)
                    .unwrap_or(true);
                if is_newer {
                    latest.insert(author, event);
                }
            }

            let count = latest
                .into_values()
                .filter(|event| {
                    event.tags.iter().any(|t| {
                        let v = t.clone().to_vec();
                        matches!(
                            v.as_slice(),
                            [kind, pk, ..] if kind == "p" && pk == target_pubkey_hex
                        )
                    })
                })
                .count();

            if hit_cap {
                ApproxCount::AtLeast(count)
            } else {
                ApproxCount::Exact(count)
            }
        }
        Err(e) => {
            error!("failed to fetch follower count: {e}");
            ApproxCount::Exact(0)
        }
    }
}

/// Publishes a fresh NIP-02 contact list (kind 3) containing exactly the
/// given set of pubkeys, replacing whatever contact list previously
/// existed on the relays (this is how NIP-02 "follow"/"unfollow" works —
/// there's no separate add/remove event, just a full replacement list).
pub async fn publish_contact_list(
    session: &Session,
    following: &HashSet<String>,
) -> Result<(), String> {
    let mut builder = EventBuilder::new(Kind::ContactList, "");

    for pk in following {
        match PublicKey::from_hex(pk) {
            Ok(public_key) => {
                builder = builder.tag(Tag::public_key(public_key));
            }
            Err(e) => error!("skipping invalid pubkey '{pk}' in contact list: {e}"),
        }
    }

    let event = builder
        .sign_with_keys(&session.keys)
        .map_err(|e| format!("Couldn't sign contact list: {e}"))?;

    session
        .client
        .send_event(&event)
        .await
        .map_err(|e| format!("Couldn't publish contact list: {e}"))?;

    Ok(())
}
