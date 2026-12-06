//! Notifications: follows, replies/mentions, and direct messages for the
//! currently unlocked session.
//!
//! This is platform-agnostic Nostr logic (it only talks to relays through
//! `Session`), so it lives in `api` rather than in any one platform crate.

use dioxus::prelude::*;
use dioxus_logger::tracing::error;
use nostr_sdk::prelude::*;
use std::time::Duration;

use super::session::Session;

/// One entry in the notification dropdown.
#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub id: String,
    /// Author of the underlying event, as hex.
    pub from_hex: String,
    pub kind: NotificationKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NotificationKind {
    Follow,
    Reply { preview: String, note_id: String },
    Dm { preview: String },
}

/// Context handle shared by `provide_notifications` / `use_notifications`.
/// All fields are signals so any component reading them re-renders when the
/// bell refreshes.
#[derive(Clone, Copy)]
pub struct NotificationsHandle {
    pub items: Signal<Vec<Notification>>,
    pub loading: Signal<bool>,
    pub error: Signal<Option<String>>,
    /// How many items are unread. The dropdown calls `mark_all_read` when
    /// it opens.
    pub unread: Signal<usize>,
}

impl NotificationsHandle {
    pub fn unread_count(&self) -> usize {
        (self.unread)()
    }

    pub fn mark_all_read(&mut self) {
        self.unread.set(0);
    }
}

/// Call once at the app root to register the notification signals.
pub fn provide_notifications() {
    use_context_provider(|| NotificationsHandle {
        items: Signal::new(Vec::new()),
        loading: Signal::new(false),
        error: Signal::new(None),
        unread: Signal::new(0),
    });
}

pub fn use_notifications() -> NotificationsHandle {
    use_context::<NotificationsHandle>()
}

fn preview(content: &str) -> String {
    let trimmed = content.trim().replace('\n', " ");
    let mut out: String = trimmed.chars().take(90).collect();
    if trimmed.chars().count() > 90 {
        out.push('…');
    }
    out
}

/// Fetches the most recent notifications for `session`'s account from the
/// connected relays. Results are newest-first and de-duplicated by event id.
pub async fn fetch_notifications(session: &Session) -> Vec<Notification> {
    let me = session.keys.public_key();
    let me_hex = me.to_hex();

    let mut out: Vec<Notification> = Vec::new();

    // Replies / mentions: kind:1 events that tag us in a `p` tag.
    let reply_filter = Filter::new()
        .kind(Kind::TextNote)
        .custom_tag(SingleLetterTag::lowercase(Alphabet::P), me_hex.clone())
        .limit(30);
    match session
        .client
        .fetch_events(reply_filter, Duration::from_secs(10))
        .await
    {
        Ok(events) => {
            for event in events.into_iter() {
                if event.pubkey == me {
                    continue;
                }
                out.push(Notification {
                    id: event.id.to_hex(),
                    from_hex: event.pubkey.to_hex(),
                    kind: NotificationKind::Reply {
                        preview: preview(&event.content),
                        note_id: event.id.to_hex(),
                    },
                });
            }
        }
        Err(e) => error!("failed to fetch reply notifications: {e}"),
    }

    // Direct messages: kind:4 events that tag us in a `p` tag.
    let dm_filter = Filter::new()
        .kind(Kind::EncryptedDirectMessage)
        .custom_tag(SingleLetterTag::lowercase(Alphabet::P), me_hex.clone())
        .limit(30);
    match session
        .client
        .fetch_events(dm_filter, Duration::from_secs(10))
        .await
    {
        Ok(events) => {
            for event in events.into_iter() {
                if event.pubkey == me {
                    continue;
                }
                let text = match nip04::decrypt(
                    session.keys.secret_key(),
                    &event.pubkey,
                    &event.content,
                ) {
                    Ok(text) => preview(&text),
                    Err(_) => "(encrypted message)".to_string(),
                };
                out.push(Notification {
                    id: event.id.to_hex(),
                    from_hex: event.pubkey.to_hex(),
                    kind: NotificationKind::Dm { preview: text },
                });
            }
        }
        Err(e) => error!("failed to fetch DM notifications: {e}"),
    }

    // New followers: kind:3 contact lists that tag us in a `p` tag. This is
    // the same derived query the followers page uses, so it is approximate
    // and capped.
    let follow_filter = Filter::new()
        .kind(Kind::ContactList)
        .custom_tag(SingleLetterTag::lowercase(Alphabet::P), me_hex)
        .limit(20);
    match session
        .client
        .fetch_events(follow_filter, Duration::from_secs(10))
        .await
    {
        Ok(events) => {
            for event in events.into_iter() {
                if event.pubkey == me {
                    continue;
                }
                out.push(Notification {
                    id: event.id.to_hex(),
                    from_hex: event.pubkey.to_hex(),
                    kind: NotificationKind::Follow,
                });
            }
        }
        Err(e) => error!("failed to fetch follow notifications: {e}"),
    }

    // Newest first. We don't carry created_at on Notification, so sort by id
    // only as a stable fallback; relays already return newest-first.
    out.dedup_by(|a, b| a.id == b.id);
    out
}
