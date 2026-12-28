#![allow(non_snake_case)]

use dioxus::prelude::*;

use api::hooks::{
    auth_redirect_with_target, use_encrypted_blob, use_redirect_target, use_session, AuthRedirect,
};
use api::quiz::{publish_quiz_toml, toml_coordinate, MAX_TOML_BYTES};
use api::quiz_typst::{parse_typst_quiz_toml, publish_nip23_typst_article};
use api::Session;

use crate::components::{ArticleBody, ContentEncoding};

/// Upload (and preview) a Typst quiz TOML article.
///
/// Same flow as the Markdown uploader, but validates
/// `[article].encoding_type = "typst"` and renders Typst markup through
/// `typst-html` 0.15.1. Publishing sends the raw TOML as a kind-30011 event
/// plus a NIP-23 compatibility article.
#[component]
pub fn TypstQuizUpload() -> Element {
    let session_data = use_session();
    let encrypted_blob = use_encrypted_blob();
    let redirect_target = use_redirect_target();
    let navigator = use_navigator();

    let mut toml_text = use_signal(String::new);
    let mut file_status = use_signal(|| Option::<String>::None);
    let mut publishing = use_signal(|| false);
    let mut status = use_signal(|| Option::<String>::None);
    let mut published_link = use_signal(|| Option::<String>::None);

    let parsed = use_memo(move || {
        let text = toml_text();
        if text.trim().is_empty() {
            None
        } else {
            Some(parse_typst_quiz_toml(&text))
        }
    });

    let can_publish = matches!(parsed(), Some(Ok(_)));
    let (publish_label, publish_disabled) = if !can_publish {
        ("Publish to Nostr", true)
    } else if session_data().is_none() {
        ("Log in to publish", false)
    } else if publishing() {
        ("Publishing…", true)
    } else {
        ("Publish to Nostr", false)
    };

    let on_publish = move |_| {
        let Some(Ok(article)) = parsed() else {
            return;
        };
        let Some(data) = session_data() else {
            match auth_redirect_with_target(
                session_data,
                encrypted_blob,
                redirect_target,
                "/typst-quiz/upload".to_string(),
            ) {
                AuthRedirect::Unlock => {
                    navigator.push("/unlock");
                }
                AuthRedirect::Login => {
                    navigator.push("/login");
                }
            }
            return;
        };

        if publishing() {
            return;
        }
        let raw = toml_text();
        let nsec = data.nsec.clone();
        let npub = data.npub.clone();
        publishing.set(true);
        status.set(None);
        published_link.set(None);
        spawn(async move {
            let result: Result<String, String> = async move {
                let session = Session::new(&nsec)
                    .await
                    .map_err(|e| format!("Couldn't start session: {e}"))?;
                let coord =
                    toml_coordinate(&session.keys.public_key().to_hex(), &article.article.slug);
                publish_quiz_toml(&session, &raw, &article).await?;
                publish_nip23_typst_article(&session, &article, &coord).await?;
                Ok(format!("/typst-quiz/{npub}/{}", article.article.slug))
            }
            .await;
            match result {
                Ok(link) => {
                    published_link.set(Some(link));
                    status.set(Some("Published to Nostr!".to_string()));
                }
                Err(e) => status.set(Some(e)),
            }
            publishing.set(false);
        });
    };

    rsx! {
        div { class: "max-w-3xl mx-auto px-4 py-8",
            h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100 mb-1",
                "Upload a Typst quiz article"
            }
            p { class: "text-sm text-gray-500 dark:text-gray-400 mb-6",
                "Choose or paste a quiz TOML file with encoding_type = \"typst\". It is published to Nostr as a kind-30011 TOML event plus a NIP-23 article that references it. Anyone can then open and play it — no account needed to play."
            }

            div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-4 mb-6",
                div { class: "flex items-center gap-3 mb-3",
                    label { class: "text-sm text-gray-500 dark:text-gray-400", "TOML file:" }
                    input {
                        r#type: "file",
                        accept: ".toml,text/plain",
                        class: "text-sm text-gray-700 dark:text-gray-300 file:mr-3 file:rounded-lg file:border-0 file:bg-purple-600 file:text-white file:px-3 file:py-1.5 file:text-sm file:font-medium hover:file:bg-purple-500",
                        onchange: move |e| {
                            let files = e.files();
                            spawn(async move {
                                file_status.set(None);
                                let Some(file) = files.into_iter().next() else {
                                    return;
                                };
                                if file.size() > MAX_TOML_BYTES as u64 {
                                    file_status
                                        .set(
                                            Some(
                                                format!(
                                                    "'{}' is {} bytes — over the 256 KB limit.",
                                                    file.name(),
                                                    file.size(),
                                                ),
                                            ),
                                        );
                                    return;
                                }
                                match file.read_string().await {
                                    Ok(text) => toml_text.set(text),
                                    Err(_) => {
                                        file_status.set(Some(format!("Couldn't read '{}'.", file.name())))
                                    }
                                }
                            });
                        },
                    }
                }
                if let Some(msg) = file_status() {
                    div { class: "mb-3 text-sm text-red-700 dark:text-red-300 bg-red-50 dark:bg-red-950 border border-red-200 dark:border-red-900 rounded-lg p-3",
                        "{msg}"
                    }
                }

                textarea {
                    class: "w-full h-72 font-mono text-xs bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 resize-y focus:outline-none focus:ring-2 focus:ring-purple-600",
                    placeholder: "…or paste Typst quiz TOML here\n\n[article]\ntitle = \"…\"\nslug = \"…\"\nencoding_type = \"typst\"\n…",
                    value: "{toml_text}",
                    oninput: move |e| toml_text.set(e.value()),
                }
                div { class: "flex items-center justify-between mt-3",
                    span { class: "text-xs text-gray-500 dark:text-gray-500",
                        "{toml_text().len()} bytes (max 256 KB)"
                    }
                    button {
                        class: "bg-purple-600 hover:bg-purple-500 disabled:opacity-50 disabled:cursor-not-allowed text-white rounded-lg px-4 py-2 text-sm font-medium transition-colors",
                        disabled: publish_disabled,
                        onclick: on_publish,
                        "{publish_label}"
                    }
                }
            }

            if let Some(msg) = status() {
                div { class: "mb-4 text-sm text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 border border-purple-200 dark:border-purple-900 rounded-lg p-3",
                    "{msg}"
                    if let Some(link) = published_link() {
                        " "
                        Link {
                            class: "underline font-medium",
                            to: format!("{link}"),
                            "Open the Typst quiz"
                        }
                    }
                }
            }

            match parsed() {
                None => rsx! {
                    p { class: "text-sm text-gray-500 dark:text-gray-500 text-center pb-8",
                        "No TOML yet — choose a file or paste one above to preview it here."
                    }
                },
                Some(Err(e)) => rsx! {
                    div { class: "mb-6 text-sm text-red-700 dark:text-red-300 bg-red-50 dark:bg-red-950 border border-red-200 dark:border-red-900 rounded-lg p-4",
                        p { class: "font-medium mb-2", "This TOML needs fixes:" }
                        ul { class: "list-disc ml-5 space-y-1",
                            for line in e.lines() {
                                li { "{line}" }
                            }
                        }
                    }
                },
                Some(Ok(article)) => rsx! {
                    div { class: "mb-4",
                        h2 { class: "text-sm font-medium text-gray-500 dark:text-gray-400 uppercase tracking-wide mb-3",
                            "Preview"
                        }
                        ArticleBody {
                            key: "{article.article.slug}-{article.question_count()}",
                            article: article.clone(),
                            encoding: ContentEncoding::Typst,
                        }
                    }
                },
            }
        }
    }
}
