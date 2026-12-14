#![allow(non_snake_case)]

use dioxus::prelude::*;
use nostr_sdk::prelude::*;
use std::collections::HashSet;
use std::time::Duration;

use api::hooks::{
    fetch_bookmarks, fetch_contact_list_for, fetch_follower_count, fetch_following,
    publish_bookmarks, publish_contact_list, use_encrypted_blob, use_session, ApproxCount,
    Session, SessionHandle,
};
use crate::components::NoteCard;

#[derive(Clone, PartialEq)]
struct NoteItem {
    id: String,
    author_hex: String,
    content: String,
    created_at: u64,
}

/// Shared Following feed — works on web, desktop, and mobile.
#[component]
pub fn Following() -> Element {
    let session_data = use_session();
    let encrypted_blob = use_encrypted_blob();

    let nav = use_navigator();

    use_effect(move || {
        if session_data().is_none() {
            nav.push("/login");
        }
    });

    if session_data().is_none() {
        return rsx! {
            div { class: "text-gray-500 dark:text-gray-400 text-center py-8", "Redirecting..." }
        };
    }

    let mut notes: Signal<Vec<NoteItem>> = use_signal(Vec::new);
    let mut loading_feed = use_signal(|| false);
    let mut status = use_signal(|| Option::<String>::None);
    let mut follow_count = use_signal(|| 0usize);
    let mut bookmarks: Signal<HashSet<String>> = use_signal(HashSet::new);

    let session = use_resource(move || {
        let data = session_data();
        async move {
            match data {
                Some(session_data) => match Session::new(&session_data.nsec).await {
                    Ok(session) => Some(SessionHandle::from(session)),
                    Err(e) => {
                        println!("Failed to create session: {}", e);
                        None
                    }
                },
                None => None,
            }
        }
    });

    let mut fetch_notes = move || {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };

        loading_feed.set(true);
        status.set(None);

        spawn(async move {
            let follows = fetch_following(&session.0).await;
            follow_count.set(follows.len());
            bookmarks.set(fetch_bookmarks(&session.0).await);

            if follows.is_empty() {
                notes.set(Vec::new());
                loading_feed.set(false);
                return;
            }

            let authors: Vec<PublicKey> = follows
                .iter()
                .filter_map(|pk| PublicKey::from_hex(pk).ok())
                .collect();

            let filter = Filter::new()
                .kind(Kind::TextNote)
                .authors(authors)
                .limit(80);

            match session
                .0
                .client
                .fetch_events(filter, Duration::from_secs(10))
                .await
            {
                Ok(events) => {
                    let mut items: Vec<NoteItem> = events
                        .into_iter()
                        .map(|e| NoteItem {
                            id: e.id.to_hex(),
                            author_hex: e.pubkey.to_hex(),
                            content: e.content.clone(),
                            created_at: e.created_at.as_secs(),
                        })
                        .collect();
                    items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
                    notes.set(items);
                }
                Err(e) => status.set(Some(format!("Couldn't fetch following feed: {e}"))),
            }
            loading_feed.set(false);
        });
    };

    use_effect(move || {
        fetch_notes();
    });

    let toggle_bookmark = move |note_id: String| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        spawn(async move {
            let mut updated = bookmarks();
            if updated.contains(&note_id) {
                updated.remove(&note_id);
            } else {
                updated.insert(note_id);
            }
            match publish_bookmarks(&session.0, &updated).await {
                Ok(_) => bookmarks.set(updated),
                Err(e) => status.set(Some(e)),
            }
        });
    };

    let session_for_cards = session.peek().clone().flatten();

    rsx! {
        div { class: "max-w-2xl mx-auto px-4 py-8",

            div { class: "flex items-center justify-between mb-6",
                div {
                    h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100",
                        "Following"
                    }
                    p { class: "text-xs text-gray-500 dark:text-gray-500 mt-0.5",
                        "{follow_count()} people followed"
                    }
                }
                button {
                    class: "text-xs text-purple-600 dark:text-purple-400 hover:text-purple-500 dark:hover:text-purple-300",
                    onclick: move |_| fetch_notes(),
                    if loading_feed() {
                        "Refreshing..."
                    } else {
                        "Refresh"
                    }
                }
            }

            if let Some(msg) = status() {
                div { class: "mb-4 text-sm text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 border border-purple-200 dark:border-purple-900 rounded-lg p-3",
                    "{msg}"
                }
            }

            div { class: "space-y-3 pb-8",
                if follow_count() == 0 && !loading_feed() {
                    div { class: "text-center py-12",
                        p { class: "text-sm text-gray-500 dark:text-gray-500 mb-2",
                            "You're not following anyone yet."
                        }
                        Link {
                            to: "/public",
                            class: "text-sm text-purple-600 dark:text-purple-400 hover:text-purple-500 dark:hover:text-purple-300",
                            "Browse the public feed to find people to follow →"
                        }
                    }
                } else if notes().is_empty() && !loading_feed() {
                    p { class: "text-sm text-gray-500 dark:text-gray-500",
                        "No notes from people you follow yet."
                    }
                }
                for note in notes() {
                    NoteCard {
                        id: note.id.clone(),
                        author_hex: note.author_hex.clone(),
                        content: note.content.clone(),
                        created_at: note.created_at,
                        session: session_for_cards.clone(),
                        bookmarked: bookmarks().contains(&note.id),
                        on_toggle_bookmark: {
                            let note_id = note.id.clone();
                            move |_| toggle_bookmark(note_id.clone())
                        },
                    }
                }
            }
        }
    }
}
