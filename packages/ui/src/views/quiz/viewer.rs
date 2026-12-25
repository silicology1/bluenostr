#![allow(non_snake_case)]

use dioxus::prelude::*;
use dioxus_free_icons::{icons::hi_outline_icons::{HiChevronLeft, HiMenuAlt1, HiX}, Icon};
use nostr_sdk::prelude::*;

use api::hooks::use_session;
use api::quiz::{anonymous_client, fetch_quiz_toml};
use api::Session;

use crate::components::{ArticleBody, ChapterNav};

/// Anonymous quiz viewer: `/quiz/:npub/:slug`.
///
/// Works fully logged-out — when there's no session, an ephemeral-keys
/// client fetches the kind-30011 TOML event from the default relays.
/// The fetched TOML is re-validated and sanitized before rendering
/// (see `api::quiz`). When logged in, the session client is reused.
#[component]
pub fn QuizViewer(npub: String, slug: String) -> Element {
    let session_data = use_session();
    let mut refresh = use_signal(|| 0usize);
    let mut nav_open = use_signal(|| false);
    let nav_label = if nav_open() { "Hide navigation" } else { "Show navigation" };

    let npub_for_fetch = npub.clone();
    let slug_for_fetch = slug.clone();
    let nav_width = use_signal(|| 200.0);
    let article = use_resource(move || {
        let _ = refresh();
        let npub = npub_for_fetch.clone();
        let slug = slug_for_fetch.clone();
        async move {
            let author = match PublicKey::from_bech32(&npub) {
                Ok(pk) => pk,
                Err(_) => return Err(format!("'{npub}' is not a valid npub.")),
            };
            let client = match session_data() {
                Some(data) => match Session::new(&data.nsec).await {
                    Ok(s) => s.client,
                    Err(e) => return Err(format!("Couldn't connect to relays: {e}")),
                },
                None => match anonymous_client().await {
                    Ok(c) => c,
                    Err(e) => return Err(e),
                },
            };
            fetch_quiz_toml(&client, author, &slug).await
        }
    });

    // Refetch when the route params change (same component instance is
    // reused across param changes in Dioxus); guard the initial mount so
    // we don't fetch twice.
    let mut last_key = use_signal(|| format!("{npub}/{slug}"));
    {
        let npub = npub.clone();
        let slug = slug.clone();
        use_effect(use_reactive((&npub, &slug), move |(n, s)| {
            let key = format!("{n}/{s}");
            if last_key() != key {
                last_key.set(key);
                refresh.set(refresh() + 1);
            }
        }));
    }

    rsx! {
        div { class: "relative w-full min-h-screen",
            if nav_open() {
                if let Some(Ok(article)) = article() {
                    ChapterNav {
                        article,
                        open: nav_open(),
                        nav_width,
                        onclose: move |_| nav_open.set(!nav_open()),
                    }
                }
            }
            if !nav_open() {
                div { class: "fixed left-0 top-1/2 -translate-y-1/2 z-20 w-12 h-20 select-none rounded-r-lg shadow-lg z-[50]",
                    button {
                        class: "flex items-center justify-center w-full h-full text-sm text-gray-400 hover:text-gray-600 dark:text-gray-500 dark:hover:text-gray-300 bg-gray-50 dark:bg-gray-800 rounded-r-lg transition-colors",
                        onclick: move |_| nav_open.set(true),
                        Icon {
                            width: 24,
                            height: 24,
                            fill: "currentColor",
                            icon: HiMenuAlt1,
                            class: "w-6 h-6",
                        }
                    }
                }
            }
            div { class: "max-w-2xl px-4 py-8 min-h-screen lg:mx-auto",
                div { class: "flex justify-end mb-4",
                    button {
                        class: "text-sm text-gray-500 dark:text-gray-400 hover:text-gray-800 dark:hover:text-gray-200 transition-colors",
                        onclick: move |_| nav_open.set(!nav_open()),
                        if nav_open() {
                            Icon {
                                width: 20,
                                height: 20,
                                fill: "currentColor",
                                icon: HiChevronLeft,
                                class: "w-5 h-5 mr-1",
                            }
                        } else {
                            Icon {
                                width: 20,
                                height: 20,
                                fill: "currentColor",
                                icon: HiMenuAlt1,
                                class: "w-5 h-5 mr-1",
                            }
                        }
                    }
                }
                match article() {
                    None => rsx! {
                        p { class: "text-sm text-gray-500 dark:text-gray-500 text-center py-8", "Loading quiz…" }
                    },
                    Some(Err(e)) => rsx! {
                        div { class: "text-center py-8",
                            div { class: "mb-4 text-sm text-red-700 dark:text-red-300 bg-red-50 dark:bg-red-950 border border-red-200 dark:border-red-900 rounded-lg p-3",
                                "{e}"
                            }
                            button {
                                class: "text-sm text-purple-600 dark:text-purple-400 hover:underline",
                                onclick: move |_| refresh.set(refresh() + 1),
                                "Retry"
                            }
                        }
                    },
                    Some(Ok(article)) => {
                        let study_notes_href = article
                            .has_study_short_notes()
                            .then(|| format!("/quiz/{npub}/{slug}/study-notes"));
                        rsx! {
                            ArticleBody { key: "{npub}/{slug}", article, study_notes_href }
                        }
                    }
                }
            }
        }
    }
}
