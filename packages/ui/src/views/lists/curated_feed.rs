#![allow(non_snake_case)]

use std::collections::HashSet;

use dioxus::prelude::*;
use nostr_sdk::prelude::*;

use api::hooks::{
    add_saved_feed, fetch_bookmarks, fetch_curated_feed, fetch_saved_feeds, publish_bookmarks,
    publish_saved_feeds, use_encrypted_blob, use_session, CuratedNote, SavedFeed, Session,
    SessionHandle,
};
use crate::components::NoteCard;

const PAGE_SIZE: usize = 20;

/// Shared CuratedFeedPage — works on web, desktop, and mobile.
#[component]
pub fn CuratedFeedPage(creator_npub: String, keyword: String) -> Element {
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

    let session = use_resource(move || {
        let data = session_data();
        async move {
            match data {
                Some(session_data) => Session::new(&session_data.nsec)
                    .await
                    .ok()
                    .map(SessionHandle::from),
                None => None,
            }
        }
    });

    let my_pubkey_hex = session_data()
        .as_ref()
        .and_then(|s| PublicKey::from_bech32(&s.npub).ok())
        .map(|pk| pk.to_hex())
        .unwrap_or_default();

    let mut notes: Signal<Vec<CuratedNote>> = use_signal(Vec::new);
    let mut member_count = use_signal(|| 0usize);
    let mut loading = use_signal(|| false);
    let mut has_more = use_signal(|| true);
    let mut status = use_signal(|| Option::<String>::None);
    let mut bookmarks: Signal<HashSet<String>> = use_signal(HashSet::new);

    let mut already_saved = use_signal(|| false);
    let mut save_status = use_signal(|| Option::<String>::None);

    let creator = creator_npub.clone();
    let kw = keyword.clone();
    let mut load_page = move |reset: bool| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        let creator = creator.clone();
        let kw = kw.clone();
        let until = if reset {
            None
        } else {
            notes().last().map(|n| n.created_at.saturating_sub(1))
        };

        loading.set(true);
        status.set(None);
        spawn(async move {
            if reset {
                bookmarks.set(fetch_bookmarks(&session.0).await);
            }
            match fetch_curated_feed(&session.0, &creator, &kw, until, PAGE_SIZE).await {
                Ok((page, members)) => {
                    member_count.set(members.len());
                    has_more.set(page.len() >= PAGE_SIZE);
                    if reset {
                        notes.set(page);
                    } else {
                        let mut all = notes();
                        all.extend(page);
                        notes.set(all);
                    }
                }
                Err(e) => status.set(Some(e)),
            }
            loading.set(false);
        });
    };

    {
        let mut load_page = load_page.clone();
        use_effect(move || {
            load_page(true);
        });
    }

    {
        let creator_npub = creator_npub.clone();
        let keyword = keyword.clone();
        use_effect(move || {
            let Some(session) = session.peek().clone().flatten() else {
                return;
            };
            let creator_npub = creator_npub.clone();
            let keyword = keyword.clone();
            spawn(async move {
                let saved = fetch_saved_feeds(&session.0).await;
                already_saved.set(saved.iter().any(|f| {
                    f.creator_npub == creator_npub && f.keyword.eq_ignore_ascii_case(&keyword)
                }));
            });
        });
    }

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

    let save_feed = {
        let creator_npub = creator_npub.clone();
        let keyword = keyword.clone();
        move |_| {
            let Some(session) = session.peek().clone().flatten() else {
                return;
            };
            let feed = SavedFeed {
                creator_npub: creator_npub.clone(),
                keyword: keyword.clone(),
            };
            save_status.set(None);
            spawn(async move {
                let mut current = fetch_saved_feeds(&session.0).await;
                if add_saved_feed(&mut current, feed) {
                    match publish_saved_feeds(&session.0, &current).await {
                        Ok(_) => already_saved.set(true),
                        Err(e) => save_status.set(Some(format!("Couldn't save: {e}"))),
                    }
                } else {
                    already_saved.set(true);
                }
            });
        }
    };

    let session_for_cards = session.peek().clone().flatten();

    rsx! {
        div { class: "max-w-2xl mx-auto px-4 py-8",
            div { class: "mb-6 flex items-start justify-between gap-3",
                div {
                    h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100",
                        "#{keyword}"
                    }
                    p { class: "text-sm text-gray-500 dark:text-gray-400",
                        "Curated feed · {member_count()} approved accounts"
                    }
                }
                button {
                    class: if already_saved() { "text-sm text-purple-600 dark:text-purple-400 font-medium flex-shrink-0" } else { "text-sm text-purple-600 dark:text-purple-400 hover:underline flex-shrink-0" },
                    disabled: already_saved(),
                    onclick: save_feed,
                    if already_saved() {
                        "✓ Saved to My Feeds"
                    } else {
                        "+ Save this feed"
                    }
                }
            }

            if let Some(msg) = save_status() {
                div { class: "mb-4 text-sm text-red-700 dark:text-red-300 bg-red-50 dark:bg-red-950 border border-red-200 dark:border-red-900 rounded-lg p-3",
                    "{msg}"
                }
            }

            if let Some(msg) = status() {
                div { class: "mb-4 text-sm text-red-700 dark:text-red-300 bg-red-50 dark:bg-red-950 border border-red-200 dark:border-red-900 rounded-lg p-3",
                    "{msg}"
                }
            }

            div { class: "space-y-3 pb-4",
                if notes().is_empty() && !loading() {
                    p { class: "text-sm text-gray-500 dark:text-gray-500",
                        "No posts from this list's approved accounts yet."
                    }
                }
                for note in notes() {
                    NoteCard {
                        id: note.id.clone(),
                        author_hex: note.author_hex.clone(),
                        content: note.content.clone(),
                        created_at: note.created_at,
                        note_tags: note.tags.clone(),
                        session: session_for_cards.clone(),
                        bookmarked: bookmarks().contains(&note.id),
                        on_toggle_bookmark: {
                            let note_id = note.id.clone();
                            move |_| toggle_bookmark(note_id.clone())
                        },
                        show_delete: note.author_hex == my_pubkey_hex,
                    }
                }
            }

            if has_more() && !notes().is_empty() {
                div { class: "text-center pb-8",
                    button {
                        class: "text-sm text-purple-600 dark:text-purple-400 hover:text-purple-500 dark:hover:text-purple-300 disabled:opacity-50",
                        disabled: loading(),
                        onclick: move |_| load_page(false),
                        if loading() {
                            "Loading..."
                        } else {
                            "Load more"
                        }
                    }
                }
            } else if loading() && notes().is_empty() {
                p { class: "text-sm text-gray-500 dark:text-gray-500 text-center",
                    "Loading..."
                }
            }
        }
    }
}
