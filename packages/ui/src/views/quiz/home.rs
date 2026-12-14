#![allow(non_snake_case)]

use dioxus::prelude::*;
use nostr_sdk::prelude::*;

use api::hooks::use_session;
use api::quiz::{fetch_quizzes_by_author, QuizSummary};
use api::{Session, SessionHandle};

/// Parses user input into an `(npub, slug)` pair. Accepts a full
/// `/quiz/<npub>/<slug>` path pasted into either field, or the npub and
/// slug entered separately.
fn parse_quiz_ref(npub_input: &str, slug_input: &str) -> Option<(String, String)> {
    for candidate in [npub_input.trim(), slug_input.trim()] {
        let path = candidate.trim_start_matches('/');
        if let Some(rest) = path.strip_prefix("quiz/") {
            let mut parts = rest.split('/').filter(|p| !p.is_empty());
            if let (Some(n), Some(s)) = (parts.next(), parts.next()) {
                return Some((n.to_string(), s.to_string()));
            }
        }
    }
    let (npub, slug) = (npub_input.trim(), slug_input.trim());
    if npub.is_empty() || slug.is_empty() {
        None
    } else {
        Some((npub.to_string(), slug.to_string()))
    }
}

/// Rough "time ago" formatter, matching `NoteCard`'s style.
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
    } else if secs < 2592000 {
        format!("{}w ago", secs / 604800)
    } else {
        format!("{}mo ago", secs / 2592000)
    }
}

/// Quiz library page (`/quizzes`): the in-app way to reach quizzes on
/// platforms without a URL bar (desktop/mobile).
///
/// - **Open a quiz**: paste a `/quiz/<npub>/<slug>` link or enter npub +
///   slug — works logged-out, since playing quizzes needs no account.
/// - **My quizzes**: when logged in, lists the signed-in author's
///   published kind-30011 articles fetched from relays.
#[component]
pub fn QuizHome() -> Element {
    let session_data = use_session();
    let nav = use_navigator();

    let mut npub_input = use_signal(String::new);
    let mut slug_input = use_signal(String::new);
    let mut quizzes: Signal<Vec<QuizSummary>> = use_signal(Vec::new);
    let mut loading = use_signal(|| false);
    let mut fetched = use_signal(|| false);
    let mut error = use_signal(|| Option::<String>::None);
    let mut refresh = use_signal(|| 0usize);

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

    use_effect(move || {
        let _ = refresh();
        let Some(Some(handle)) = session() else {
            return;
        };
        loading.set(true);
        spawn(async move {
            match fetch_quizzes_by_author(&handle.0.client, handle.0.keys.public_key()).await {
                Ok(list) => {
                    quizzes.set(list);
                    error.set(None);
                }
                Err(e) => error.set(Some(e)),
            }
            fetched.set(true);
            loading.set(false);
        });
    });

    let my_npub = session_data().map(|s| s.npub.clone());
    let open_target = parse_quiz_ref(&npub_input(), &slug_input());
    let open_valid = open_target
        .as_ref()
        .map(|(n, _)| PublicKey::from_bech32(n).is_ok())
        .unwrap_or(false);

    rsx! {
        div { class: "max-w-2xl mx-auto px-4 py-8",
            div { class: "mb-6",
                h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100 mb-1",
                    "Quizzes"
                }
                p { class: "text-sm text-gray-500 dark:text-gray-400",
                    "Open any quiz by link, or pick from the ones you have published. Playing a quiz never requires an account."
                }
            }

            div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-4 mb-6",
                h2 { class: "text-sm font-medium text-gray-900 dark:text-gray-100 mb-2",
                    "Open a quiz"
                }
                p { class: "text-xs text-gray-500 dark:text-gray-400 mb-3",
                    "Paste a link like /quiz/npub1…/newtons-laws, or enter the author's npub and the quiz slug."
                }
                div { class: "space-y-2",
                    input {
                        class: "w-full text-sm bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 font-mono focus:outline-none focus:ring-2 focus:ring-purple-600",
                        placeholder: "npub1… (author)",
                        value: "{npub_input}",
                        oninput: move |e| npub_input.set(e.value()),
                    }
                    input {
                        class: "w-full text-sm bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 font-mono focus:outline-none focus:ring-2 focus:ring-purple-600",
                        placeholder: "slug (e.g. newtons-laws)",
                        value: "{slug_input}",
                        oninput: move |e| slug_input.set(e.value()),
                    }
                }
                if !npub_input().trim().is_empty() && !slug_input().trim().is_empty()
                    && parse_quiz_ref(&npub_input(), &slug_input()).is_some() && !open_valid
                {
                    p { class: "mt-2 text-xs text-red-600 dark:text-red-400",
                        "That npub doesn't look valid — it should start with npub1."
                    }
                }
                div { class: "mt-3",
                    button {
                        class: "bg-purple-600 hover:bg-purple-500 disabled:opacity-50 disabled:cursor-not-allowed text-white rounded-lg px-4 py-2 text-sm font-medium transition-colors",
                        disabled: !open_valid,
                        onclick: move |_| {
                            if let Some((n, s)) = open_target.clone() {
                                nav.push(format!("/quiz/{n}/{s}"));
                            }
                        },
                        "Open quiz"
                    }
                }
            }

            if let Some(npub) = my_npub {
                div {
                    h2 { class: "text-sm font-medium text-gray-900 dark:text-gray-100 mb-3",
                        "My quizzes"
                    }
                    if let Some(msg) = error() {
                        div { class: "mb-4 text-sm text-red-700 dark:text-red-300 bg-red-50 dark:bg-red-950 border border-red-200 dark:border-red-900 rounded-lg p-3",
                            "{msg} "
                            button {
                                class: "underline hover:text-red-500",
                                onclick: move |_| refresh.set(refresh() + 1),
                                "Retry"
                            }
                        }
                    }
                    match (loading(), fetched(), quizzes().is_empty()) {
                        (true, _, _) => rsx! {
                            p { class: "text-sm text-gray-500 dark:text-gray-500", "Loading your quizzes…" }
                        },
                        (_, false, _) => rsx! {
                            p { class: "text-sm text-gray-500 dark:text-gray-500", "Loading your quizzes…" }
                        },
                        (_, true, true) => rsx! {
                            p { class: "text-sm text-gray-500 dark:text-gray-500 pb-4",
                                "You haven't published any quizzes yet. "
                                Link {
                                    to: "/quiz/upload",
                                    class: "text-purple-600 dark:text-purple-400 hover:underline",
                                    "Upload your first quiz"
                                }
                            }
                        },
                        _ => rsx! {
                            div { class: "space-y-3 pb-4",
                                for quiz in quizzes() {
                                    Link {
                                        to: format!("/quiz/{npub}/{}", quiz.slug),
                                        class: "block bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-xl p-4 hover:border-purple-300 dark:hover:border-purple-800 transition-colors",
                                        div { class: "flex items-center justify-between gap-3",
                                            div { class: "min-w-0",
                                                p { class: "text-sm font-medium text-gray-900 dark:text-gray-100 truncate",
                                                    "{quiz.title}"
                                                }
                                                p { class: "text-xs text-gray-500 dark:text-gray-500 font-mono truncate",
                                                    "{quiz.slug}"
                                                }
                                            }
                                            span { class: "ml-auto text-xs text-gray-400 dark:text-gray-500 flex-shrink-0 whitespace-nowrap",
                                                "{time_ago(quiz.created_at)}"
                                            }
                                        }
                                        div { class: "flex gap-1.5 flex-wrap mt-2 text-xs",
                                            span { class: "px-2 py-0.5 bg-purple-100 dark:bg-purple-900/30 text-purple-700 dark:text-purple-300 rounded-full",
                                                "{quiz.subject}"
                                            }
                                            span { class: "px-2 py-0.5 bg-purple-100 dark:bg-purple-900/30 text-purple-700 dark:text-purple-300 rounded-full",
                                                "{quiz.level}"
                                            }
                                        }
                                    }
                                }
                            }
                        },
                    }
                }
            } else {
                p { class: "text-sm text-gray-500 dark:text-gray-500",
                    "Log in to see quizzes you have published here. Anyone can open a quiz above — no account needed to play."
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_quiz_ref;

    #[test]
    fn parses_separate_fields() {
        assert_eq!(
            parse_quiz_ref("npub1abc", "newtons-laws"),
            Some(("npub1abc".to_string(), "newtons-laws".to_string()))
        );
    }

    #[test]
    fn parses_full_path_in_either_field() {
        assert_eq!(
            parse_quiz_ref("/quiz/npub1abc/newtons-laws", ""),
            Some(("npub1abc".to_string(), "newtons-laws".to_string()))
        );
        assert_eq!(
            parse_quiz_ref("", "quiz/npub1abc/newtons-laws"),
            Some(("npub1abc".to_string(), "newtons-laws".to_string()))
        );
    }

    #[test]
    fn rejects_incomplete_input() {
        assert_eq!(parse_quiz_ref("", ""), None);
        assert_eq!(parse_quiz_ref("npub1abc", ""), None);
        assert_eq!(parse_quiz_ref("", "newtons-laws"), None);
    }
}
