#![allow(non_snake_case)]

use dioxus::prelude::*;
use nostr_sdk::prelude::*;
use std::collections::HashSet;
use std::time::Duration;

use api::hooks::{
    ensure_profile, fetch_bookmarks, fetch_contact_list_for, fetch_follower_count, fetch_following,
    publish_bookmarks, publish_contact_list, publish_profile, use_encrypted_blob, use_profile_cache,
    use_session, ApproxCount, Session, SessionHandle,
};
use crate::components::NoteCard;

#[derive(Clone, PartialEq)]
struct NoteItem {
    id: String,
    author_hex: String,
    content: String,
    created_at: u64,
}

/// Shared Profile page — works on web, desktop, and mobile.
#[component]
pub fn Profile(npub: String) -> Element {
    let session_data = use_session();
    let encrypted_blob = use_encrypted_blob();

    let pubkey = PublicKey::from_bech32(&npub)
        .map(|pk| pk.to_hex())
        .unwrap_or_default();

    let nav = use_navigator();
    let cache = use_profile_cache();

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

    let mut notes: Signal<Vec<NoteItem>> = use_signal(Vec::new);
    let mut loading_feed = use_signal(|| false);
    let mut status = use_signal(|| Option::<String>::None);
    let mut following: Signal<HashSet<String>> = use_signal(HashSet::new);
    let mut follow_busy = use_signal(|| false);
    let mut bookmarks: Signal<HashSet<String>> = use_signal(HashSet::new);
    let mut editing = use_signal(|| false);
    let mut edit_name = use_signal(String::new);
    let mut edit_about = use_signal(String::new);
    let mut edit_picture = use_signal(String::new);
    let mut saving = use_signal(|| false);
    let mut follower_count = use_signal(|| ApproxCount::Exact(0));
    let mut following_count = use_signal(|| 0usize);

    let target_pubkey_hex = pubkey.clone();
    let is_own = target_pubkey_hex == my_pubkey_hex;

    let load = use_callback(move |target: String| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        loading_feed.set(true);
        status.set(None);

        spawn(async move {
            ensure_profile(&session.0, &target, cache).await;
            bookmarks.set(fetch_bookmarks(&session.0).await);
            following.set(fetch_following(&session.0).await);
            follower_count.set(fetch_follower_count(&session.0, &target).await);
            following_count.set(fetch_contact_list_for(&session.0, &target).await.len());

            let Ok(author) = PublicKey::from_hex(&target) else {
                status.set(Some("That doesn't look like a valid profile.".to_string()));
                loading_feed.set(false);
                return;
            };

            let filter = Filter::new().kind(Kind::TextNote).author(author).limit(40);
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
                Err(e) => status.set(Some(format!("Couldn't fetch notes: {e}"))),
            }
            loading_feed.set(false);
        });
    });

    let pubkey_for_effect = pubkey.clone();
    use_effect(move || {
        let pk = pubkey_for_effect.clone();
        notes.set(Vec::new());
        status.set(None);
        editing.set(false);
        load(pk);
    });

    let toggle_follow = move |_| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        let target = target_pubkey_hex.clone();
        let target_for_compare = target_pubkey_hex.clone();
        follow_busy.set(true);
        status.set(None);
        spawn(async move {
            let mut updated = following();
            let now_following = if updated.contains(&target) {
                updated.remove(&target);
                false
            } else {
                updated.insert(target.clone());
                true
            };
            match publish_contact_list(&session.0, &updated).await {
                Ok(_) => {
                    following.set(updated);
                    if target == target_for_compare {
                        if let ApproxCount::Exact(n) = follower_count() {
                            follower_count.set(ApproxCount::Exact(if now_following {
                                n + 1
                            } else {
                                n.saturating_sub(1)
                            }));
                        }
                    }
                    status.set(Some(if now_following {
                        "Followed.".to_string()
                    } else {
                        "Unfollowed.".to_string()
                    }));
                }
                Err(e) => status.set(Some(e)),
            }
            follow_busy.set(false);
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

    let delete_note = {
        let target = pubkey.clone();
        move |note_id: String| {
            let Some(session) = session.peek().clone().flatten() else {
                return;
            };
            let target = target.clone();
            spawn(async move {
                if let Ok(event_id) = EventId::from_hex(&note_id) {
                    let builder =
                        EventBuilder::new(Kind::EventDeletion, "Deleted").tag(Tag::event(event_id));
                    match builder.sign_with_keys(&session.0.keys) {
                        Ok(event) => {
                            let _ = session.0.client.send_event(&event).await;
                            load(target);
                        }
                        Err(e) => status.set(Some(format!("Couldn't sign deletion: {e}"))),
                    }
                } else {
                    status.set(Some("Invalid event ID".to_string()));
                }
            });
        }
    };

    let my_pubkey_hex_for_edit = my_pubkey_hex.clone();
    let start_editing = move |_| {
        let profile = cache.read().get(&my_pubkey_hex_for_edit).cloned();
        edit_name.set(profile.as_ref().map(|p| p.name.clone()).unwrap_or_default());
        edit_about.set(
            profile
                .as_ref()
                .and_then(|p| p.about.clone())
                .unwrap_or_default(),
        );
        edit_picture.set(
            profile
                .as_ref()
                .and_then(|p| p.picture.clone())
                .unwrap_or_default(),
        );
        status.set(None);
        editing.set(true);
    };

    let save_profile = move |_| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        saving.set(true);
        status.set(None);
        let name = edit_name();
        let about = edit_about();
        let picture = edit_picture();
        spawn(async move {
            match publish_profile(&session.0, &name, &about, &picture, cache).await {
                Ok(_) => {
                    status.set(Some("Profile updated.".to_string()));
                    editing.set(false);
                }
                Err(e) => status.set(Some(e)),
            }
            saving.set(false);
        });
    };

    let profile = cache.read().get(&pubkey).cloned();
    let display_name = profile
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| pubkey.clone());
    let profile_npub = profile.as_ref().map(|p| p.npub.clone()).unwrap_or_default();
    let picture = profile.as_ref().and_then(|p| p.picture.clone());
    let about = profile.as_ref().and_then(|p| p.about.clone());
    let initial = display_name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    let is_following = following().contains(&pubkey);

    let session_for_cards = session.peek().clone().flatten();
    let pubkey_for_refresh = pubkey.clone();
    let list_npub = npub.clone();

    rsx! {
        div { class: "max-w-2xl mx-auto px-4 py-8",

            div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-6 mb-6",
                div { class: "flex items-start gap-4",
                    if let Some(url) = picture.clone() {
                        img {
                            class: "w-16 h-16 rounded-full object-cover flex-shrink-0",
                            src: "{url}",
                        }
                    } else {
                        div { class: "w-16 h-16 rounded-full bg-purple-600 text-white flex items-center justify-center text-2xl font-semibold flex-shrink-0",
                            "{initial}"
                        }
                    }
                    div { class: "flex-1 min-w-0",
                        h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100 truncate",
                            "{display_name}"
                        }
                        p { class: "text-xs text-gray-500 dark:text-gray-500 font-mono break-all",
                            "{profile_npub}"
                        }
                        if let Some(bio) = about.clone() {
                            p { class: "text-sm text-gray-700 dark:text-gray-300 mt-2 whitespace-pre-wrap",
                                "{bio}"
                            }
                        }
                        div { class: "flex items-center gap-4 mt-3 text-sm",
                            Link {
                                to: format!("/profile/{list_npub}/following"),
                                class: "text-gray-700 dark:text-gray-300 hover:text-purple-600 dark:hover:text-purple-400",
                                span { class: "font-semibold text-gray-900 dark:text-gray-100",
                                    "{following_count()}"
                                }
                                " Following"
                            }
                            Link {
                                to: format!("/profile/{list_npub}/followers"),
                                class: "text-gray-700 dark:text-gray-300 hover:text-purple-600 dark:hover:text-purple-400",
                                span { class: "font-semibold text-gray-900 dark:text-gray-100",
                                    "{follower_count().display()}"
                                }
                                " Followers"
                            }
                        }
                    }
                    if is_own {
                        button {
                            class: "text-xs px-3 py-1.5 rounded-full border border-gray-300 dark:border-gray-700 text-gray-600 dark:text-gray-300 hover:border-purple-300 hover:text-purple-600 dark:hover:border-purple-800 dark:hover:text-purple-400 transition-colors flex-shrink-0",
                            onclick: start_editing,
                            "Edit Profile"
                        }
                    } else {
                        button {
                            class: if is_following { "text-xs px-3 py-1.5 rounded-full border border-gray-300 dark:border-gray-700 text-gray-600 dark:text-gray-300 hover:border-red-300 hover:text-red-500 dark:hover:border-red-800 dark:hover:text-red-400 transition-colors disabled:opacity-50 flex-shrink-0" } else { "text-xs px-3 py-1.5 rounded-full bg-purple-600 hover:bg-purple-500 text-white transition-colors disabled:opacity-50 flex-shrink-0" },
                            disabled: follow_busy(),
                            onclick: toggle_follow,
                            if follow_busy() {
                                "..."
                            } else if is_following {
                                "Following"
                            } else {
                                "Follow"
                            }
                        }
                    }
                }

                if editing() {
                    div { class: "mt-5 pt-5 border-t border-gray-100 dark:border-gray-800 space-y-3",
                        div {
                            label { class: "block text-xs text-gray-500 dark:text-gray-400 mb-1",
                                "Display name"
                            }
                            input {
                                class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                                r#type: "text",
                                value: "{edit_name}",
                                oninput: move |e| edit_name.set(e.value()),
                            }
                        }
                        div {
                            label { class: "block text-xs text-gray-500 dark:text-gray-400 mb-1",
                                "Bio"
                            }
                            textarea {
                                class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm resize-none focus:outline-none focus:ring-2 focus:ring-purple-600",
                                rows: "3",
                                value: "{edit_about}",
                                oninput: move |e| edit_about.set(e.value()),
                            }
                        }
                        div {
                            label { class: "block text-xs text-gray-500 dark:text-gray-400 mb-1",
                                "Avatar URL"
                            }
                            input {
                                class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                                r#type: "text",
                                placeholder: "https://...",
                                value: "{edit_picture}",
                                oninput: move |e| edit_picture.set(e.value()),
                            }
                        }
                        div { class: "flex justify-end gap-2",
                            button {
                                class: "text-xs text-gray-500 dark:text-gray-400 hover:text-gray-700 dark:hover:text-gray-200 px-3 py-1.5",
                                onclick: move |_| editing.set(false),
                                "Cancel"
                            }
                            button {
                                class: "bg-purple-600 hover:bg-purple-500 disabled:opacity-50 text-white rounded-lg px-4 py-1.5 text-sm font-medium transition-colors",
                                disabled: saving(),
                                onclick: save_profile,
                                if saving() {
                                    "Saving..."
                                } else {
                                    "Save"
                                }
                            }
                        }
                    }
                }
            }

            if let Some(msg) = status() {
                div { class: "mb-4 text-sm text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 border border-purple-200 dark:border-purple-900 rounded-lg p-3",
                    "{msg}"
                }
            }

            div { class: "flex items-center justify-between mb-3",
                h2 { class: "text-sm font-medium text-gray-500 dark:text-gray-400 uppercase tracking-wide",
                    "Notes"
                }
                button {
                    class: "text-xs text-purple-600 dark:text-purple-400 hover:text-purple-500 dark:hover:text-purple-300",
                    onclick: move |_| load(pubkey_for_refresh.clone()),
                    if loading_feed() {
                        "Refreshing..."
                    } else {
                        "Refresh"
                    }
                }
            }

            div { class: "space-y-3 pb-8",
                if notes().is_empty() && !loading_feed() {
                    p { class: "text-sm text-gray-500 dark:text-gray-500", "No notes yet." }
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
                        show_delete: is_own,
                        on_delete: {
                            let note_id = note.id.clone();
                            let mut delete_note = delete_note.clone();
                            move |_| delete_note(note_id.clone())
                        },
                    }
                }
            }
        }
    }
}
