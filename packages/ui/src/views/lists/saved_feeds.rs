#![allow(non_snake_case)]

use dioxus::prelude::*;

use api::hooks::{
    add_saved_feed, fetch_saved_feeds, move_down, move_up, parse_feed_link, publish_saved_feeds,
    remove_saved_feed, use_encrypted_blob, use_session, SavedFeed, Session, SessionHandle,
};

fn shorten(s: &str) -> String {
    if s.len() <= 16 {
        s.to_string()
    } else {
        format!("{}…{}", &s[..8], &s[s.len() - 6..])
    }
}

/// Shared MyFeedsHome — works on web, desktop, and mobile.
#[component]
pub fn MyFeedsHome() -> Element {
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

    let mut feeds: Signal<Vec<SavedFeed>> = use_signal(Vec::new);
    let mut loading = use_signal(|| false);
    let mut link_input = use_signal(String::new);
    let mut status = use_signal(|| Option::<String>::None);

    use_effect(move || {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        loading.set(true);
        spawn(async move {
            feeds.set(fetch_saved_feeds(&session.0).await);
            loading.set(false);
        });
    });

    let persist = move |snapshot: Vec<SavedFeed>| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        spawn(async move {
            if let Err(e) = publish_saved_feeds(&session.0, &snapshot).await {
                status.set(Some(e));
            }
        });
    };

    let add_link = move |_| {
        let Some(parsed) = parse_feed_link(&link_input()) else {
            status.set(Some(
                "Couldn't parse that link — try pasting something like /list/npub1.../physics"
                    .to_string(),
            ));
            return;
        };
        let mut updated = feeds();
        if add_saved_feed(&mut updated, parsed) {
            status.set(None);
            link_input.set(String::new());
            feeds.set(updated.clone());
            persist(updated);
        } else {
            status.set(Some("You've already saved that feed.".to_string()));
        }
    };

    let mut remove = move |creator: String, keyword: String| {
        let mut updated = feeds();
        remove_saved_feed(&mut updated, &creator, &keyword);
        feeds.set(updated.clone());
        persist(updated);
    };

    let mut shift_up = move |index: usize| {
        let mut updated = feeds();
        move_up(&mut updated, index);
        feeds.set(updated.clone());
        persist(updated);
    };

    let mut shift_down = move |index: usize| {
        let mut updated = feeds();
        move_down(&mut updated, index);
        feeds.set(updated.clone());
        persist(updated);
    };

    rsx! {
        div { class: "max-w-2xl mx-auto px-4 py-8",
            div { class: "mb-6",
                h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100",
                    "My feeds"
                }
                p { class: "text-sm text-gray-500 dark:text-gray-400",
                    "Curated feeds you've saved. Reorder them, or paste a link someone shared to add theirs."
                }
            }

            div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-4 mb-6",
                div { class: "flex gap-2",
                    input {
                        class: "flex-1 bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                        r#type: "text",
                        placeholder: "Paste a feed link, e.g. /list/npub1.../physics",
                        value: "{link_input}",
                        oninput: move |e| link_input.set(e.value()),
                    }
                    button {
                        class: "bg-purple-600 hover:bg-purple-500 text-white rounded-lg px-4 py-2 text-sm font-medium transition-colors",
                        onclick: add_link,
                        "Add"
                    }
                }
            }

            if let Some(msg) = status() {
                div { class: "mb-4 text-sm text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 border border-purple-200 dark:border-purple-900 rounded-lg p-3",
                    "{msg}"
                }
            }

            if loading() {
                p { class: "text-sm text-gray-500 dark:text-gray-500", "Loading your feeds..." }
            } else if feeds().is_empty() {
                p { class: "text-sm text-gray-500 dark:text-gray-500",
                    "No saved feeds yet — open a curated feed and save it, or paste a link above."
                }
            }

            div { class: "space-y-2 pb-8",
                for (index, feed) in feeds().into_iter().enumerate() {
                    div {
                        key: "{feed.creator_npub}-{feed.keyword}",
                        class: "flex items-center gap-3 bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-lg px-3 py-2",
                        div { class: "flex flex-col text-xs leading-none",
                            button {
                                class: "text-gray-400 hover:text-purple-600 dark:hover:text-purple-400 disabled:opacity-30 py-0.5",
                                disabled: index == 0,
                                onclick: move |_| shift_up(index),
                                "▲"
                            }
                            button {
                                class: "text-gray-400 hover:text-purple-600 dark:hover:text-purple-400 disabled:opacity-30 py-0.5",
                                disabled: index + 1 == feeds().len(),
                                onclick: move |_| shift_down(index),
                                "▼"
                            }
                        }
                        Link {
                            to: format!("/list/{}/{}", feed.creator_npub, feed.keyword),
                            class: "flex-1 min-w-0 hover:opacity-80 transition-opacity",
                            p { class: "text-sm font-medium text-gray-900 dark:text-gray-100 truncate",
                                "#{feed.keyword}"
                            }
                            p { class: "text-xs text-gray-500 dark:text-gray-500 font-mono truncate",
                                "by {shorten(&feed.creator_npub)}"
                            }
                        }
                        button {
                            class: "text-xs text-red-600 dark:text-red-400 hover:text-red-500 dark:hover:text-red-300 font-medium flex-shrink-0",
                            onclick: {
                                let creator = feed.creator_npub.clone();
                                let keyword = feed.keyword.clone();
                                move |_| remove(creator.clone(), keyword.clone())
                            },
                            "Remove"
                        }
                    }
                }
            }
        }
    }
}
