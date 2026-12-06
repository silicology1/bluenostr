use std::collections::HashSet;
use std::time::Duration;

use dioxus_logger::tracing::error;
use nostr_sdk::prelude::*;

use crate::hooks::Session;

/// How many members go in a single shard event. Kept well under typical
/// relay message-size limits (a few hundred `p` tags is on the order of
/// 20-30KB).
pub const SHARD_SIZE: usize = 300;

/// Upper bound on how many shards we'll ever look for when reading a
/// list back. Raise this if a single curated list needs to grow past
/// `SHARD_SIZE * MAX_SHARDS` members.
pub const MAX_SHARDS: usize = 64;

/// Parameterized-replaceable "people list" kind, per NIP-51.
const CURATED_LIST_KIND: Kind = Kind::Custom(30000);

#[derive(Clone, PartialEq)]
pub struct CuratedNote {
    pub id: String,
    pub author_hex: String,
    pub content: String,
    pub created_at: u64,
    pub tags: Vec<String>,
}

fn shard_identifier(keyword: &str, index: usize) -> String {
    format!("curated:{}:{}", keyword.trim().to_lowercase(), index)
}

/// A curated list is scoped by (author, "d" tag) automatically — since
/// list events are signed and published by whoever creates them, there's
/// no separate "admin" concept: anyone can publish their own
/// `curated:{keyword}:*` list under their own pubkey, and it's their
/// list. `creator_npub` just tells us *whose* list to read.
///
/// Fetch every shard of `creator_npub`'s curated list for `keyword` in
/// one round trip, and return the union of members (as npubs) plus how
/// many shard slots currently exist (so a later edit knows how many
/// stale shards it may need to clear). Missing shards (list smaller
/// than `SHARD_SIZE * MAX_SHARDS`) simply don't come back from the
/// relay and are skipped.
pub async fn fetch_curated_shards(
    session: &Session,
    creator_npub: &str,
    keyword: &str,
) -> (HashSet<String>, usize) {
    let mut members = HashSet::new();
    let mut shard_count = 0usize;

    let Ok(creator_pk) = PublicKey::from_bech32(creator_npub) else {
        error!("invalid creator npub: {creator_npub}");
        return (members, shard_count);
    };

    let identifiers: Vec<String> = (0..MAX_SHARDS)
        .map(|i| shard_identifier(keyword, i))
        .collect();

    let filter = Filter::new()
        .kind(CURATED_LIST_KIND)
        .author(creator_pk)
        .identifiers(identifiers);

    match session
        .client
        .fetch_events(filter, Duration::from_secs(10))
        .await
    {
        Ok(events) => {
            for event in events.iter() {
                if let Some(d) = event.tags.identifier() {
                    if let Some(idx) = d.rsplit(':').next().and_then(|s| s.parse::<usize>().ok()) {
                        shard_count = shard_count.max(idx + 1);
                    }
                }
                for pk in event.tags.public_keys() {
                    if let Ok(npub) = pk.to_bech32() {
                        members.insert(npub);
                    }
                }
            }
        }
        Err(e) => error!("failed to fetch curated list '{keyword}' for {creator_npub}: {e}"),
    }

    (members, shard_count)
}

/// Convenience wrapper for callers (like the feed) that only care about
/// membership, not the editor's shard bookkeeping.
pub async fn fetch_curated_list(
    session: &Session,
    creator_npub: &str,
    keyword: &str,
) -> HashSet<String> {
    fetch_curated_shards(session, creator_npub, keyword).await.0
}

/// Replace the *currently logged-in* session's curated list for
/// `keyword` with exactly `members` (a set of npubs). Since list events
/// are authored by whoever calls this, there's nothing to check — every
/// account manages only its own lists this way. Publishes one
/// kind-30000 event per shard of `SHARD_SIZE` members.
/// `previous_shard_count`, from a prior `fetch_curated_shards` call,
/// tells us how many shard slots may still hold stale members; any slot
/// beyond the new member count is overwritten with an empty list so
/// removed members don't linger.
pub async fn publish_curated_list(
    session: &Session,
    keyword: &str,
    members: &HashSet<String>,
    previous_shard_count: usize,
) -> Result<(), String> {
    let mut sorted: Vec<&String> = members.iter().collect();
    sorted.sort();

    let chunks: Vec<&[&String]> = sorted.chunks(SHARD_SIZE).collect();
    let new_shard_count = chunks.len().max(1); // always (re)publish shard 0, even if empty
    let total_slots = new_shard_count.max(previous_shard_count).min(MAX_SHARDS);

    for i in 0..total_slots {
        let mut builder = EventBuilder::new(CURATED_LIST_KIND, "")
            .tag(Tag::identifier(shard_identifier(keyword, i)))
            .tag(Tag::hashtag(keyword.trim().to_lowercase()));

        if let Some(chunk) = chunks.get(i) {
            for npub in chunk.iter() {
                match PublicKey::from_bech32(npub.as_str()) {
                    Ok(pk) => builder = builder.tag(Tag::public_key(pk)),
                    Err(e) => return Err(format!("invalid npub '{npub}': {e}")),
                }
            }
        }
        // else: shard `i` is beyond the new member count — publish it
        // with no `p` tags, which overwrites the old (stale) shard.

        let event = builder
            .sign_with_keys(&session.keys)
            .map_err(|e| format!("couldn't sign shard {i}: {e}"))?;

        session
            .client
            .send_event(&event)
            .await
            .map_err(|e| format!("couldn't publish shard {i}: {e}"))?;
    }

    Ok(())
}

/// Fetch one page of notes written by members of `creator_npub`'s
/// curated list for `keyword`. The list itself is what scopes the
/// topic — this returns **every** text note from an approved member,
/// not just ones individually tagged `#keyword` (Nostr hashtag
/// matching is an exact-string match, so requiring the tag on every
/// post tends to hide posts that were tagged slightly differently, or
/// not tagged at all). Pass the `created_at` of the oldest note from
/// the previous page as `until` to page backwards in time. Returns the
/// page of notes plus the full member set (so the caller can show a
/// member count without an extra fetch).
pub async fn fetch_curated_feed(
    session: &Session,
    creator_npub: &str,
    keyword: &str,
    until: Option<u64>,
    page_size: usize,
) -> Result<(Vec<CuratedNote>, HashSet<String>), String> {
    let members = fetch_curated_list(session, creator_npub, keyword).await;
    if members.is_empty() {
        return Ok((Vec::new(), members));
    }

    // Note: relays commonly cap how many `authors` values a single
    // filter accepts. For very large lists you may need to split this
    // into several filters (one per chunk of authors) and merge/sort
    // the results client-side.
    let authors: Vec<PublicKey> = members
        .iter()
        .filter_map(|npub| PublicKey::from_bech32(npub).ok())
        .collect();

    let mut filter = Filter::new()
        .kind(Kind::TextNote)
        .authors(authors)
        .limit(page_size);

    if let Some(until_ts) = until {
        filter = filter.until(Timestamp::from(until_ts));
    }

    let events = session
        .client
        .fetch_events(filter, Duration::from_secs(10))
        .await
        .map_err(|e| format!("couldn't fetch curated feed: {e}"))?;

    let mut notes: Vec<CuratedNote> = events
        .into_iter()
        .map(|e| {
            let tag_values: Vec<String> = e.tags.hashtags().map(|t| t.to_string()).collect();
            CuratedNote {
                id: e.id.to_hex(),
                author_hex: e.pubkey.to_hex(),
                content: e.content.clone(),
                created_at: e.created_at.as_secs(),
                tags: tag_values,
            }
        })
        .collect();

    notes.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok((notes, members))
}
