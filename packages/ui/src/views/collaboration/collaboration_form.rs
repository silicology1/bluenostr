#![allow(non_snake_case)]

use dioxus::prelude::*;
use nostr_sdk::prelude::*;

use api::hooks::{use_encrypted_blob, use_session, Session, SessionHandle};

const COMMITMENT_TAG: &str = "collaboration-commitment";
const APP_TAG: &str = "smartpushti";

const PLACEHOLDER: &str = "Contributor: Alice
Mission:
Help people make evidence-based nutrition decisions.
Commitments:
- Review 20 nutrition articles every month.
- Respond to review requests within 72 hours.
- Declare all conflicts of interest.
- Provide at least two scientific references for every rejection.
- Mentor one new reviewer each quarter.
Collaborators:
Editorial team, fellow reviewers, readers.
Metrics:
Articles reviewed per month, response time.
Review Date:
Quarterly, e.g. 2026-11-01
Evidence:
https://...";

/// Shared CollaborationCommitmentForm — works on web, desktop, and mobile.
#[component]
pub fn CollaborationCommitmentForm() -> Element {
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

    let mut content = use_signal(String::new);
    let mut posting = use_signal(|| false);
    let mut status = use_signal(|| Option::<String>::None);

    let submit = move |_| {
        let Some(session) = session.peek().clone().flatten() else {
            status.set(Some("Still connecting — try again in a moment.".into()));
            return;
        };

        let text = content().trim().to_string();
        if text.is_empty() {
            status.set(Some("Write your mission and commitments first.".into()));
            return;
        }

        posting.set(true);
        status.set(None);

        spawn(async move {
            let mut builder = EventBuilder::new(Kind::TextNote, text);

            for tag_value in [COMMITMENT_TAG, APP_TAG] {
                builder = match Tag::parse(["t", tag_value]) {
                    Ok(tag) => builder.tag(tag),
                    Err(e) => {
                        status.set(Some(format!("Couldn't tag commitment: {e}")));
                        posting.set(false);
                        return;
                    }
                };
            }

            let event = match builder.sign_with_keys(&session.0.keys) {
                Ok(event) => event,
                Err(e) => {
                    status.set(Some(format!("Couldn't sign commitment: {e}")));
                    posting.set(false);
                    return;
                }
            };

            match session.0.client.send_event(&event).await {
                Ok(_) => {
                    content.set(String::new());
                    status.set(Some("Commitment published.".into()));
                }
                Err(e) => status.set(Some(format!("Couldn't publish commitment: {e}"))),
            }
            posting.set(false);
        });
    };

    rsx! {
        div { class: "max-w-2xl mx-auto px-4 py-8",
            div { class: "flex items-center justify-between mb-6",
                h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100",
                    "Collaboration Commitments"
                }
                Link {
                    to: "/collaboration-agreements",
                    class: "text-sm text-purple-600 dark:text-purple-400 hover:text-purple-500 dark:hover:text-purple-300",
                    "View all agreements →"
                }
            }

            div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-4 mb-6 space-y-4",
                p { class: "text-xs text-gray-500 dark:text-gray-400",
                    "Include: Mission — why you contribute. Commitments — what you promise to do. Collaborators — who depends on these commitments. Metrics — how success is measured. Review Date — when commitments are revisited. Evidence — links to completed work."
                }

                textarea {
                    class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm font-mono resize-y focus:outline-none focus:ring-2 focus:ring-purple-600",
                    rows: "16",
                    placeholder: "{PLACEHOLDER}",
                    value: "{content}",
                    oninput: move |e| content.set(e.value()),
                }

                if let Some(msg) = status() {
                    div { class: "text-sm text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 border border-purple-200 dark:border-purple-900 rounded-lg p-3",
                        "{msg}"
                    }
                }

                div { class: "flex items-center justify-between",
                    span { class: "text-xs text-gray-500 dark:text-gray-500", "{content().len()} chars" }
                    button {
                        class: "bg-purple-600 hover:bg-purple-500 disabled:opacity-50 disabled:cursor-not-allowed text-white rounded-lg px-4 py-2 text-sm font-medium transition-colors",
                        disabled: posting() || content().trim().is_empty(),
                        onclick: submit,
                        if posting() {
                            "Publishing..."
                        } else {
                            "Submit Commitment"
                        }
                    }
                }
            }
        }
    }
}
