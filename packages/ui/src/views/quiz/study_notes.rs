#![allow(non_snake_case)]

use dioxus::prelude::*;
use nostr_sdk::prelude::*;

use api::hooks::use_session;
use api::quiz::{anonymous_client, fetch_quiz_toml, QuizArticle, STUDY_NOTES_PDF_SUPPORTED};
use api::{use_file_saver, Session};

use crate::components::Markdown;

/// Separate study-notes page: `/quiz/:npub/:slug/study-notes`.
///
/// Shows only each section's optional `study_short_notes` (Markdown +
/// LaTeX), never the section body or quiz questions. A PDF copy of the
/// combined study notes is generated with `mdxport` and offered as a
/// download link.
#[component]
pub fn QuizStudyNotes(npub: String, slug: String) -> Element {
    let session_data = use_session();
    let mut refresh = use_signal(|| 0usize);

    let npub_for_fetch = npub.clone();
    let slug_for_fetch = slug.clone();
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
    // reused across param changes in Dioxus); guard the initial mount.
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
        div { class: "max-w-2xl px-4 py-8 min-h-screen lg:mx-auto",
            match article() {
                None => rsx! {
                    p { class: "text-sm text-gray-500 dark:text-gray-500 text-center py-8",
                        "Loading study notes…"
                    }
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
                Some(Ok(article)) => rsx! {
                    StudyNotesContent {
                        key: "{npub}/{slug}",
                        article,
                        quiz_href: format!("/quiz/{npub}/{slug}"),
                    }
                },
            }
        }
    }
}

#[component]
fn StudyNotesContent(article: QuizArticle, quiz_href: String) -> Element {
    let meta = article.article.clone();
    let has_notes = article.has_study_short_notes();
    let study_sections: Vec<(usize, String, String)> = article
        .sections
        .iter()
        .enumerate()
        .filter_map(|(idx, section)| {
            section
                .study_notes()
                .map(|notes| (idx, section.title.trim().to_string(), notes.to_string()))
        })
        .collect();
    let pdf_article = article.clone();
    let pdf = use_resource(move || {
        let article = pdf_article.clone();
        async move { article.study_short_notes_pdf() }
    });
    let saver = use_file_saver();
    let mut download_error = use_signal(|| Option::<String>::None);
    let download_name = format!("{}-study-notes.pdf", meta.slug);
    let pdf_state = pdf();
    let (pdf_bytes, pdf_error) = match pdf_state {
        None => (None, None),
        Some(Ok(bytes)) => (Some(bytes), None),
        Some(Err(e)) => (None, Some(e)),
    };
    let download_pdf = {
        let saver = saver.clone();
        let download_name = download_name.clone();
        let bytes_for_click = pdf_bytes.clone();
        move |_| {
            let Some(bytes) = bytes_for_click.clone() else {
                return;
            };
            match saver.save(&download_name, "application/pdf", &bytes) {
                Ok(()) => download_error.set(None),
                Err(e) => download_error.set(Some(e)),
            }
        }
    };

    rsx! {
        div { class: "mb-8",
            div { class: "flex items-start justify-between gap-3 mb-2",
                div {
                    h1 { class: "text-2xl font-bold text-gray-900 dark:text-gray-100",
                        "{meta.title}"
                    }
                    p { class: "text-sm text-gray-500 dark:text-gray-400 mt-1",
                        "Study notes"
                    }
                }
                div { class: "flex items-center gap-2 shrink-0",
                    Link {
                        class: "text-xs font-medium px-2.5 py-1.5 rounded-lg border border-gray-200 dark:border-gray-700 text-gray-700 dark:text-gray-300 bg-gray-50 dark:bg-gray-800 hover:bg-gray-100 dark:hover:bg-gray-700 transition-colors",
                        to: quiz_href,
                        "Back to quiz"
                    }
                    if STUDY_NOTES_PDF_SUPPORTED {
                        if pdf_bytes.is_some() {
                            button {
                                class: "text-xs font-medium px-2.5 py-1.5 rounded-lg border border-purple-200 dark:border-purple-900 text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 hover:bg-purple-100 dark:hover:bg-purple-900 transition-colors",
                                onclick: download_pdf,
                                "Download PDF"
                            }
                        } else if let Some(err) = pdf_error {
                            span {
                                class: "text-xs text-red-600 dark:text-red-400",
                                title: "{err}",
                                "PDF unavailable"
                            }
                        } else if has_notes {
                            span { class: "text-xs text-gray-500 dark:text-gray-400",
                                "Preparing PDF…"
                            }
                        }
                    }
                }
            }
            if let Some(err) = download_error() {
                p { class: "text-sm text-red-700 dark:text-red-300 bg-red-50 dark:bg-red-950 border border-red-200 dark:border-red-900 rounded-lg p-3 mb-4",
                    "{err}"
                }
            }
        }

        if !has_notes {
            p { class: "text-sm text-gray-500 dark:text-gray-500 text-center py-8",
                "No study notes available for this article."
            }
        } else {
            for (idx, title, notes) in study_sections {
                div {
                    key: "study-{idx}",
                    class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-5 mb-6",
                    if !title.is_empty() {
                        h2 { class: "text-base font-semibold text-gray-900 dark:text-gray-100 mb-2",
                            "{title}"
                        }
                    }
                    Markdown { source: notes }
                }
            }
        }
    }
}
