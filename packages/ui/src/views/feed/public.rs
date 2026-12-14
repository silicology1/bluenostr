#![allow(non_snake_case)]

use dioxus::prelude::*;
use nostr_sdk::prelude::*;
use std::collections::HashSet;
use std::time::Duration;

use crate::components::NoteCard;
use api::hooks::{
    fetch_bookmarks, fetch_contact_list_for, fetch_following, publish_bookmarks,
    publish_contact_list, use_encrypted_blob, use_session, Session, SessionHandle,
};

#[derive(Clone, PartialEq)]
struct NoteItem {
    id: String,
    author_hex: String,
    content: String,
    created_at: u64,
}

/// Shared Public feed — works on web, desktop, and mobile.
#[component]
pub fn Public() -> Element {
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
    let mut following: Signal<HashSet<String>> = use_signal(HashSet::new);
    let mut follow_busy: Signal<Option<String>> = use_signal(|| None);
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

    let my_pubkey_hex = session_data()
        .as_ref()
        .and_then(|s| PublicKey::from_bech32(&s.npub).ok())
        .map(|pk| pk.to_hex())
        .unwrap_or_default();

    let mut fetch_notes = move || {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };

        loading_feed.set(true);
        spawn(async move {
            let follows = fetch_following(&session.0).await;
            following.set(follows);
            bookmarks.set(fetch_bookmarks(&session.0).await);

            let filter = Filter::new().kind(Kind::TextNote).limit(50);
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
                Err(e) => status.set(Some(format!("Couldn't fetch public feed: {e}"))),
            }
            loading_feed.set(false);
        });
    };

    use_effect(move || {
        fetch_notes();
    });

    let mut toggle_follow = move |author_hex: String| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };

        follow_busy.set(Some(author_hex.clone()));
        status.set(None);

        spawn(async move {
            let mut updated = following();
            let now_following = if updated.contains(&author_hex) {
                updated.remove(&author_hex);
                false
            } else {
                updated.insert(author_hex.clone());
                true
            };

            match publish_contact_list(&session.0, &updated).await {
                Ok(_) => {
                    following.set(updated);
                    status.set(Some(if now_following {
                        "Followed.".to_string()
                    } else {
                        "Unfollowed.".to_string()
                    }));
                }
                Err(e) => status.set(Some(e)),
            }
            follow_busy.set(None);
        });
    };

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
                        "Public Feed"
                    }
                    p { class: "text-xs text-gray-500 dark:text-gray-500 mt-0.5",
                        "Recent notes from everyone"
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
                if notes().is_empty() && !loading_feed() {
                    p { class: "text-sm text-gray-500 dark:text-gray-500",
                        "No public notes found yet."
                    }
                }
                for note in notes() {
                    div { key: "{note.id}",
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
                        if note.author_hex != my_pubkey_hex {
                            {
                                let is_following = following().contains(&note.author_hex);
                                let is_busy = follow_busy().as_deref() == Some(note.author_hex.as_str());
                                let author_hex = note.author_hex.clone();
                                rsx! {
                                    div { class: "flex justify-end -mt-2 mb-1",
                                        button {
                                            class: if is_following { "text-xs px-2.5 py-1 rounded-full border border-gray-300 dark:border-gray-700 text-gray-600 dark:text-gray-300 hover:border-red-300 hover:text-red-500 dark:hover:border-red-800 dark:hover:text-red-400 transition-colors disabled:opacity-50" } else { "text-xs px-2.5 py-1 rounded-full bg-purple-600 hover:bg-purple-500 text-white transition-colors disabled:opacity-50" },
                                            disabled: is_busy,
                                            onclick: move |_| toggle_follow(author_hex.clone()),
                                            if is_busy {
                                                "..."
                                            } else if is_following {
                                                "Following"
                                            } else {
                                                "Follow"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
