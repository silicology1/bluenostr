use std::time::Duration;

use dioxus_logger::tracing::error;
use nostr_sdk::prelude::*;

use crate::hooks::Session;

/// Parameterized-replaceable "generic list" kind, per NIP-51, used here
/// to store the current user's ordered list of saved curated feeds.
const SAVED_FEEDS_KIND: Kind = Kind::Custom(30001);
const SAVED_FEEDS_D_TAG: &str = "saved-curated-feeds";

#[derive(Clone, PartialEq, Debug)]
pub struct SavedFeed {
    pub creator_npub: String,
    pub keyword: String,
}

impl SavedFeed {
    /// Identity for dedup/removal, independent of tag order.
    fn key(&self) -> (String, String) {
        (
            self.creator_npub.clone(),
            self.keyword.trim().to_lowercase(),
        )
    }
}

/// Fetch the current user's saved-feeds list, in the order they were
/// saved — Nostr events don't reorder tags, so tag order in the event
/// *is* the display order.
pub async fn fetch_saved_feeds(session: &Session) -> Vec<SavedFeed> {
    let pubkey = session.keys.public_key();
    let filter = Filter::new()
        .kind(SAVED_FEEDS_KIND)
        .author(pubkey)
        .identifier(SAVED_FEEDS_D_TAG)
        .limit(1);

    match session
        .client
        .fetch_events(filter, Duration::from_secs(10))
        .await
    {
        Ok(events) => {
            let Some(event) = events.into_iter().next() else {
                return Vec::new();
            };
            event
                .tags
                .iter()
                .filter_map(|t| {
                    let v = t.clone().to_vec();
                    match v.as_slice() {
                        [name, creator, keyword, ..] if name == "feed" => Some(SavedFeed {
                            creator_npub: creator.clone(),
                            keyword: keyword.clone(),
                        }),
                        _ => None,
                    }
                })
                .collect()
        }
        Err(e) => {
            error!("failed to fetch saved feeds: {e}");
            Vec::new()
        }
    }
}

/// Replace the current user's saved-feeds list with exactly `feeds`, in
/// the given order. Same kind + d-tag every time, so this is a plain
/// NIP-33 replacement — no shard bookkeeping needed like the curated
/// lists themselves, since this list only holds a handful of pointers.
pub async fn publish_saved_feeds(
    session: &Session,
    feeds: &[SavedFeed],
) -> Result<(), String> {
    let mut builder =
        EventBuilder::new(SAVED_FEEDS_KIND, "").tag(Tag::identifier(SAVED_FEEDS_D_TAG));

    for feed in feeds {
        match Tag::parse(["feed", &feed.creator_npub, &feed.keyword]) {
            Ok(tag) => builder = builder.tag(tag),
            Err(e) => return Err(format!("couldn't build tag for saved feed: {e}")),
        }
    }

    let event = builder
        .sign_with_keys(&session.keys)
        .map_err(|e| format!("couldn't sign saved feeds list: {e}"))?;

    session
        .client
        .send_event(&event)
        .await
        .map_err(|e| format!("couldn't publish saved feeds list: {e}"))?;

    Ok(())
}

/// Add `feed` if it's not already saved. Returns whether it was added.
pub fn add_saved_feed(feeds: &mut Vec<SavedFeed>, feed: SavedFeed) -> bool {
    if feeds.iter().any(|f| f.key() == feed.key()) {
        false
    } else {
        feeds.push(feed);
        true
    }
}

/// Remove the feed matching `creator_npub`/`keyword`, if present.
pub fn remove_saved_feed(feeds: &mut Vec<SavedFeed>, creator_npub: &str, keyword: &str) {
    let target = SavedFeed {
        creator_npub: creator_npub.to_string(),
        keyword: keyword.to_string(),
    }
    .key();
    feeds.retain(|f| f.key() != target);
}

/// Move the entry at `index` up one spot.
pub fn move_up(feeds: &mut [SavedFeed], index: usize) {
    if index > 0 && index < feeds.len() {
        feeds.swap(index - 1, index);
    }
}

/// Move the entry at `index` down one spot.
pub fn move_down(feeds: &mut [SavedFeed], index: usize) {
    if index + 1 < feeds.len() {
        feeds.swap(index, index + 1);
    }
}

/// Parse a link someone shared — a full URL, an app-relative path, or
/// bare `npub1.../keyword` — into a `SavedFeed`. Accepts anything that
/// contains `/list/creator_npub/keyword` somewhere in it.
pub fn parse_feed_link(input: &str) -> Option<SavedFeed> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    let path = match input.find("/list/") {
        Some(idx) => &input[idx + "/list/".len()..],
        None => input,
    };
    let path = path.trim_start_matches('/').trim_end_matches('/');
    let mut parts = path.splitn(2, '/');
    let creator = parts.next()?.trim();
    let keyword = parts.next()?.trim();
    if creator.is_empty() || keyword.is_empty() {
        return None;
    }
    // Reject anything that isn't really an npub, so garbage pastes fail
    // loudly instead of silently saving a broken entry.
    PublicKey::from_bech32(creator).ok()?;
    Some(SavedFeed {
        creator_npub: creator.to_string(),
        keyword: keyword.to_lowercase(),
    })
}
