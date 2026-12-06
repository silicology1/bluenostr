use dioxus_logger::tracing::error;
use nostr_sdk::prelude::*;
use std::collections::HashSet;
use std::time::Duration;

use crate::hooks::Session;

/// NIP-51 "bookmark list" kind.
const BOOKMARK_LIST_KIND: u16 = 10003;

/// Fetches the current user's bookmark list and returns the set of
/// bookmarked note ids (hex). Empty if nothing has been bookmarked yet.
pub async fn fetch_bookmarks(session: &Session) -> HashSet<String> {
    let pubkey = session.keys.public_key();
    let filter = Filter::new()
        .author(pubkey)
        .kind(Kind::Custom(BOOKMARK_LIST_KIND))
        .limit(1);

    match session
        .client
        .fetch_events(filter, Duration::from_secs(8))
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
                            [kind, id, ..] if kind == "e" => Some(id.clone()),
                            _ => None,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Err(e) => {
            error!("failed to fetch bookmarks: {e}");
            HashSet::new()
        }
    }
}

/// Publishes a fresh bookmark list containing exactly the given set of note
/// ids, replacing whatever list previously existed (same
/// replace-the-whole-list approach the NIP-02 contact list uses).
pub async fn publish_bookmarks(
    session: &Session,
    bookmarks: &HashSet<String>,
) -> Result<(), String> {
    let mut builder = EventBuilder::new(Kind::Custom(BOOKMARK_LIST_KIND), "");

    for id in bookmarks {
        match EventId::from_hex(id) {
            Ok(event_id) => builder = builder.tag(Tag::event(event_id)),
            Err(e) => error!("skipping invalid note id '{id}' in bookmark list: {e}"),
        }
    }

    let event = builder
        .sign_with_keys(&session.keys)
        .map_err(|e| format!("Couldn't sign bookmark list: {e}"))?;

    session
        .client
        .send_event(&event)
        .await
        .map_err(|e| format!("Couldn't publish bookmarks: {e}"))?;

    Ok(())
}
