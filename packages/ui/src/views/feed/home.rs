#![allow(non_snake_case)]

use dioxus::prelude::*;
use nostr_sdk::prelude::*;
use std::collections::HashSet;
use std::time::Duration;

use api::hooks::{
    fetch_bookmarks, publish_bookmarks, use_encrypted_blob, use_session, Session, SessionHandle,
};
use crate::components::NoteCard;

#[derive(Clone, PartialEq)]
struct NoteItem {
    id: String,
    author_hex: String,
    content: String,
    created_at: u64,
    tags: Vec<String>,
}

/// Shared Home feed — works on web, desktop, and mobile.
#[component]
pub fn Home() -> Element {
    let session_data = use_session();
    let encrypted_blob = use_encrypted_blob();

    let nav = use_navigator();

    use_effect(move || {
        if session_data().is_none() {
            // No route info available in shared component; navigate to login
            nav.push("/login");
        }
    });

    if session_data().is_none() {
        return rsx! {
            div { class: "text-gray-500 dark:text-gray-400 text-center py-8", "Redirecting..." }
        };
    }

    let mut notes = use_signal(Vec::new);
    let mut content = use_signal(String::new);
    let mut tags_input = use_signal(String::new);
    let mut posting = use_signal(|| false);
    let mut loading_feed = use_signal(|| false);
    let mut status = use_signal(|| Option::<String>::None);
    let mut filter_tag = use_signal(|| "academia".to_string());
    let mut bookmarks: Signal<HashSet<String>> = use_signal(HashSet::new);

    // Create session instance from stored data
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

        let tag = filter_tag();
        loading_feed.set(true);

        spawn(async move {
            bookmarks.set(fetch_bookmarks(&session.0).await);

            let pubkey = session.0.keys.public_key();
            let mut filter = Filter::new().kind(Kind::TextNote).author(pubkey).limit(40);

            if !tag.is_empty() {
                filter = filter.hashtags(vec![tag.clone()]);
            }

            match session
                .0
                .client
                .fetch_events(filter, Duration::from_secs(10))
                .await
            {
                Ok(events) => {
                    let mut items: Vec<NoteItem> = events
                        .into_iter()
                        .map(|e| {
                            let tag_values: Vec<String> = e
                                .tags
                                .iter()
                                .filter_map(|t| {
                                    let v = t.clone().to_vec();
                                    match v.as_slice() {
                                        [kind, value, ..] if kind == "t" => Some(value.clone()),
                                        _ => None,
                                    }
                                })
                                .collect();

                            NoteItem {
                                id: e.id.to_hex(),
                                author_hex: e.pubkey.to_hex(),
                                content: e.content.clone(),
                                created_at: e.created_at.as_secs(),
                                tags: tag_values,
                            }
                        })
                        .collect();
                    items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
                    notes.set(items);
                }
                Err(e) => status.set(Some(format!("Couldn't fetch notes: {e}"))),
            }
            loading_feed.set(false);
        });
    };

    use_effect(move || {
        fetch_notes();
    });

    let delete_note = move |note_id: String| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };

        spawn(async move {
            if let Ok(event_id) = EventId::from_hex(&note_id) {
                let builder =
                    EventBuilder::new(Kind::EventDeletion, "Deleted").tag(Tag::event(event_id));

                match builder.sign_with_keys(&session.0.keys) {
                    Ok(event) => {
                        let _ = session.0.client.send_event(&event).await;
                        fetch_notes();
                    }
                    Err(e) => {
                        status.set(Some(format!("Couldn't sign deletion: {e}")));
                    }
                }
            } else {
                status.set(Some("Invalid event ID".to_string()));
            }
        });
    };

    let post_note = move |_| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };

        let text = content().trim().to_string();
        if text.is_empty() {
            return;
        }

        let tags: Vec<String> = tags_input()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        posting.set(true);
        status.set(None);

        spawn(async move {
            let mut builder = EventBuilder::new(Kind::TextNote, text);

            for tag in tags {
                match Tag::parse(["t", &tag]) {
                    Ok(tag) => {
                        builder = builder.tag(tag);
                    }
                    Err(e) => {
                        status.set(Some(format!("Invalid tag '{}': {}", tag, e)));
                        posting.set(false);
                        return;
                    }
                }
            }

            let event = match builder.sign_with_keys(&session.0.keys) {
                Ok(event) => event,
                Err(e) => {
                    status.set(Some(format!("Couldn't sign note: {e}")));
                    posting.set(false);
                    return;
                }
            };

            match session.0.client.send_event(&event).await {
                Ok(_) => {
                    content.set(String::new());
                    tags_input.set(String::new());
                    status.set(Some("Note published with tags!".to_string()));
                    fetch_notes();
                }
                Err(e) => status.set(Some(format!("Couldn't publish note: {e}"))),
            }
            posting.set(false);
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

            // Header
            div { class: "flex items-center justify-between mb-6",
                div {
                    h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100",
                        "Academic Nostr"
                    }
                }
            }

            // Filter bar
            div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-4 mb-6",
                div { class: "flex items-center gap-3",
                    label { class: "text-sm text-gray-500 dark:text-gray-400", "Filter by tag:" }
                    input {
                        class: "flex-1 bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                        r#type: "text",
                        placeholder: "e.g., academia, physics, math",
                        value: "{filter_tag()}",
                        oninput: move |e| {
                            filter_tag.set(e.value());
                        },
                    }
                    if !filter_tag().is_empty() {
                        button {
                            class: "text-xs text-purple-600 dark:text-purple-400 hover:text-purple-500 dark:hover:text-purple-300",
                            onclick: move |_| {
                                filter_tag.set("".to_string());
                            },
                            "Clear"
                        }
                    }
                }
            }

            // Composer with tags
            div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-4 mb-6",
                textarea {
                    class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm resize-none focus:outline-none focus:ring-2 focus:ring-purple-600",
                    rows: "3",
                    placeholder: "Write your academic post...",
                    value: "{content}",
                    oninput: move |e| content.set(e.value()),
                }
                div { class: "mt-3",
                    input {
                        class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                        r#type: "text",
                        placeholder: "Tags (comma-separated, e.g., academia, physics, quantum)",
                        value: "{tags_input}",
                        oninput: move |e| tags_input.set(e.value()),
                    }
                }
                div { class: "flex items-center justify-between mt-3",
                    div { class: "flex items-center gap-3 text-xs text-gray-500 dark:text-gray-500",
                        span { "{content().len()} chars" }
                        if !tags_input().is_empty() {
                            span { "Tags: {tags_input()}" }
                        }
                    }
                    button {
                        class: "bg-purple-600 hover:bg-purple-500 disabled:opacity-50 disabled:cursor-not-allowed text-white rounded-lg px-4 py-2 text-sm font-medium transition-colors",
                        disabled: posting() || content().trim().is_empty(),
                        onclick: post_note,
                        if posting() {
                            "Publishing..."
                        } else {
                            "Post Academic Note"
                        }
                    }
                }
            }

            if let Some(msg) = status() {
                div { class: "mb-4 text-sm text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 border border-purple-200 dark:border-purple-900 rounded-lg p-3",
                    "{msg}"
                }
            }

            // Feed
            div { class: "flex items-center justify-between mb-3",
                h2 { class: "text-sm font-medium text-gray-500 dark:text-gray-400 uppercase tracking-wide",
                    if !filter_tag().is_empty() {
                        {format!("Posts tagged #{}", filter_tag())}
                    } else {
                        {"All Posts".to_string()}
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

            div { class: "space-y-3 pb-8",
                if notes().is_empty() && !loading_feed() {
                    p { class: "text-sm text-gray-500 dark:text-gray-500",
                        if !filter_tag().is_empty() {
                            {format!("No posts with tag #{} yet", filter_tag)}
                        } else {
                            {"No posts yet — be the first to post!".to_string()}
                        }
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
                        on_delete: {
                            let note_id = note.id.clone();
                            move |_| delete_note(note_id.clone())
                        },
                    }
                }
            }
        }
    }
}
