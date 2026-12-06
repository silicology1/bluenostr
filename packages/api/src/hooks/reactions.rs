use dioxus_logger::tracing::error;
use nostr_sdk::prelude::*;
use std::time::Duration;

use crate::hooks::Session;

/// Fetches kind:7 reaction events for `note_id` and returns
/// `(like_count, did_current_user_like_it)`. Reactions whose content is
/// "-" are a NIP-25 "dislike" and are excluded from the like count.
pub async fn fetch_reactions(session: &Session, note_id: &str) -> (usize, bool) {
    let Ok(event_id) = EventId::from_hex(note_id) else {
        return (0, false);
    };

    let filter = Filter::new().kind(Kind::Reaction).event(event_id).limit(500);
    match session
        .client
        .fetch_events(filter, Duration::from_secs(8))
        .await
    {
        Ok(events) => {
            let my_pubkey = session.keys.public_key();
            let likes: Vec<_> = events.into_iter().filter(|e| e.content != "-").collect();
            let liked_by_me = likes.iter().any(|e| e.pubkey == my_pubkey);
            (likes.len(), liked_by_me)
        }
        Err(e) => {
            error!("failed to fetch reactions for {note_id}: {e}");
            (0, false)
        }
    }
}

/// Publishes a NIP-25 "+" reaction (a like) on `note_id`, authored by
/// `author_hex`.
pub async fn publish_like(
    session: &Session,
    note_id: &str,
    author_hex: &str,
) -> Result<(), String> {
    let event_id = EventId::from_hex(note_id).map_err(|e| format!("Invalid note id: {e}"))?;
    let author = PublicKey::from_hex(author_hex).map_err(|e| format!("Invalid author: {e}"))?;

    let builder = EventBuilder::new(Kind::Reaction, "+")
        .tag(Tag::event(event_id))
        .tag(Tag::public_key(author));

    let event = builder
        .sign_with_keys(&session.keys)
        .map_err(|e| format!("Couldn't sign like: {e}"))?;

    session
        .client
        .send_event(&event)
        .await
        .map_err(|e| format!("Couldn't publish like: {e}"))?;

    Ok(())
}

/// Fetches how many kind:1 notes reference `note_id` via an "e" tag — used
/// as a simple reply count on feed cards.
pub async fn fetch_reply_count(session: &Session, note_id: &str) -> usize {
    let Ok(event_id) = EventId::from_hex(note_id) else {
        return 0;
    };
    let filter = Filter::new()
        .kind(Kind::TextNote)
        .event(event_id)
        .limit(500);
    match session
        .client
        .fetch_events(filter, Duration::from_secs(8))
        .await
    {
        Ok(events) => events.len(),
        Err(e) => {
            error!("failed to fetch replies for {note_id}: {e}");
            0
        }
    }
}
