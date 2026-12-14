#![allow(non_snake_case)]

use dioxus::prelude::*;
use nostr_sdk::prelude::*;

use api::hooks::{ensure_profile, fetch_reactions, fetch_reply_count, publish_like, use_profile_cache};
use api::SessionHandle;

fn shorten(s: &str) -> String {
    if s.len() <= 16 {
        s.to_string()
    } else {
        format!("{}…{}", &s[..8], &s[s.len() - 6..])
    }
}

/// Rough "time ago" formatter — good enough for a feed card, matches the
/// "4w ago" style timestamps.
fn time_ago(created_at: u64) -> String {
    let now = web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(created_at);
    let secs = now.saturating_sub(created_at);
    if secs < 60 {
        "just now".to_string()
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86400 {
        format!("{}h ago", secs / 3600)
    } else if secs < 604800 {
        format!("{}d ago", secs / 86400)
    } else {
        format!("{}w ago", secs / 604800)
    }
}

/// A shared note card that works on every platform.
///
/// Navigation is done via path strings (e.g. `/note/{id}`, `/profile/{npub}`)
/// so the component doesn't depend on any platform-specific `Route` enum.
/// The platform's router handles the actual navigation.
/// Characters stripped from the end of a URL token when rendering it as a link.
const URL_TRAILING_PUNCT: &[char] = &['.', ',', ')', '(', '!', '?', ';', ':', '"'];

/// Strips common trailing punctuation and returns the URL if the token is one.
fn clean_url_token(word: &str) -> Option<String> {
    let trimmed = word.trim_end_matches(|c: char| URL_TRAILING_PUNCT.contains(&c));
    let trimmed = trimmed.trim_start_matches('"');
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Some(trimmed.to_string())
    } else {
        None
    }
}

#[component]
pub fn NoteCard(
    id: String,
    author_hex: String,
    content: String,
    created_at: u64,
    /// A live, connected session, cloned down from the page that fetched
    /// it. `None` while the session is still being established.
    session: Option<SessionHandle>,
    #[props(default)] note_tags: Vec<String>,
    /// Whether tapping the card should open the thread view. Set to
    /// `false` when the card is already being shown *inside* the thread
    /// view.
    #[props(default = true)]
    clickable: bool,
    /// Whether the current user bookmarked this note.
    #[props(default)]
    bookmarked: bool,
    #[props(default)] on_toggle_bookmark: Option<EventHandler<()>>,
    /// Shown only for the current user's own notes.
    #[props(default)]
    show_delete: bool,
    #[props(default)] on_delete: Option<EventHandler<()>>,
    /// When set, tapping the reply/comment count calls this instead of
    /// navigating to the note's thread page.
    #[props(default)]
    on_reply: Option<EventHandler<()>>,
) -> Element {
    let cache = use_profile_cache();
    let mut like_count = use_signal(|| 0usize);
    let mut liked = use_signal(|| false);
    let mut reply_count = use_signal(|| 0usize);
    let mut busy = use_signal(|| false);
    let nav = use_navigator();

    {
        let author_hex = author_hex.clone();
        let id = id.clone();
        let session = session.clone();
        use_effect(move || {
            let Some(session) = session.clone() else {
                return;
            };
            let author_hex = author_hex.clone();
            let id = id.clone();
            spawn(async move {
                ensure_profile(&session.0, &author_hex, cache).await;
                let (count, is_liked) = fetch_reactions(&session.0, &id).await;
                like_count.set(count);
                liked.set(is_liked);
                reply_count.set(fetch_reply_count(&session.0, &id).await);
            });
        });
    }

    let profile = cache.read().get(&author_hex).cloned();
    let display_name = profile
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| shorten(&author_hex));
    let npub = profile.as_ref().map(|p| p.npub.clone()).unwrap_or_default();
    let picture = profile.as_ref().and_then(|p| p.picture.clone());
    let initial = display_name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();

    let profile_npub = nostr_sdk::prelude::PublicKey::from_hex(&author_hex)
        .ok()
        .and_then(|pk| pk.to_bech32().ok())
        .unwrap_or_else(|| author_hex.clone());

    let note_id_for_nav = id.clone();
    let go_to_thread = {
        let nav = nav.clone();
        move |_| {
            if clickable {
                nav.push(format!("/note/{note_id_for_nav}"));
            }
        }
    };
    let like_id = id.clone();
    let like_author = author_hex.clone();
    let session_for_like = session.clone();
    let do_like = move |evt: MouseEvent| {
        evt.stop_propagation();
        if liked() || busy() {
            return;
        }
        let Some(session) = session_for_like.clone() else {
            return;
        };
        let note_id = like_id.clone();
        let author_hex = like_author.clone();
        busy.set(true);
        liked.set(true);
        like_count.set(like_count() + 1);
        spawn(async move {
            if let Err(e) = publish_like(&session.0, &note_id, &author_hex).await {
                dioxus_logger::tracing::error!("like failed: {e}");
            }
            busy.set(false);
        });
    };

    rsx! {
        div {
            class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-xl p-4 cursor-pointer hover:border-purple-300 dark:hover:border-purple-800 transition-colors",
            onclick: go_to_thread.clone(),

            div { class: "flex items-center gap-3 mb-2",
                Link {
                    to: format!("/profile/{profile_npub}"),
                    class: "flex items-center gap-3 min-w-0 hover:opacity-80 transition-opacity",
                    onclick: move |evt: MouseEvent| evt.stop_propagation(),
                    if let Some(url) = picture {
                        img {
                            class: "w-9 h-9 rounded-full object-cover flex-shrink-0",
                            src: "{url}",
                        }
                    } else {
                        div { class: "w-9 h-9 rounded-full bg-purple-600 text-white flex items-center justify-center text-sm font-semibold flex-shrink-0",
                            "{initial}"
                        }
                    }
                    div { class: "min-w-0",
                        p { class: "text-sm font-medium text-gray-900 dark:text-gray-100 truncate",
                            "{display_name}"
                        }
                        p { class: "text-xs text-gray-500 dark:text-gray-500 font-mono truncate",
                            "{shorten(&npub)}"
                        }
                    }
                }
                Link {
                    to: format!("/note/{id}"),
                    class: "ml-auto text-xs text-gray-400 dark:text-gray-500 hover:text-purple-600 dark:hover:text-purple-400 hover:underline flex-shrink-0 whitespace-nowrap",
                    onclick: move |evt: MouseEvent| evt.stop_propagation(),
                    "{time_ago(created_at)}"
                }
            }

            p { class: "text-sm text-gray-900 dark:text-gray-100 whitespace-pre-wrap break-words mb-3",
                for (i, word) in content.split(' ').enumerate() {
                    if i > 0 {
                        " "
                    }
                    if let Some(url) = clean_url_token(word) {
                        a {
                            href: "{url}",
                            target: "_blank",
                            rel: "noopener noreferrer",
                            onclick: move |evt: MouseEvent| evt.stop_propagation(),
                            class: "text-purple-600 dark:text-purple-400 hover:underline break-all",
                            "{word}"
                        }
                    } else {
                        "{word}"
                    }
                }
            }

            if !note_tags.is_empty() {
                div { class: "flex gap-1.5 flex-wrap mb-3",
                    for tag in note_tags.iter() {
                        span { class: "text-xs px-2 py-0.5 bg-purple-100 dark:bg-purple-900/30 text-purple-700 dark:text-purple-300 rounded-full",
                            "#{tag}"
                        }
                    }
                }
            }

            div { class: "flex items-center gap-5 text-gray-500 dark:text-gray-500 border-t border-gray-100 dark:border-gray-800 pt-2.5",
                button {
                    class: "flex items-center gap-1.5 text-xs hover:text-purple-600 dark:hover:text-purple-400 transition-colors",
                    onclick: {
                        let go_to_thread = go_to_thread.clone();
                        move |evt: MouseEvent| {
                            evt.stop_propagation();
                            if let Some(handler) = &on_reply {
                                handler.call(());
                            } else {
                                go_to_thread(evt);
                            }
                        }
                    },
                    "💬 {reply_count()}"
                }
                button {
                    class: if liked() { "flex items-center gap-1.5 text-xs text-red-500" } else { "flex items-center gap-1.5 text-xs hover:text-red-500 transition-colors" },
                    disabled: busy(),
                    onclick: do_like,
                    if liked() {
                        "❤️ {like_count()}"
                    } else {
                        "🤍 {like_count()}"
                    }
                }
                button {
                    class: if bookmarked { "flex items-center gap-1.5 text-xs text-purple-600 dark:text-purple-400" } else { "flex items-center gap-1.5 text-xs hover:text-purple-600 dark:hover:text-purple-400 transition-colors" },
                    onclick: move |evt| {
                        evt.stop_propagation();
                        if let Some(handler) = &on_toggle_bookmark {
                            handler.call(());
                        }
                    },
                    if bookmarked {
                        "🔖 Saved"
                    } else {
                        "🔖 Save"
                    }
                }
                if show_delete {
                    button {
                        class: "ml-auto text-xs text-red-600 dark:text-red-400 hover:text-red-500 dark:hover:text-red-300 font-medium",
                        onclick: move |evt| {
                            evt.stop_propagation();
                            if let Some(handler) = &on_delete {
                                handler.call(());
                            }
                        },
                        "Delete"
                    }
                }
            }
        }
    }
}
