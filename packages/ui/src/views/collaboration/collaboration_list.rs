#![allow(non_snake_case)]

use dioxus::prelude::*;
use nostr_sdk::prelude::*;
use std::time::Duration;

use api::hooks::{ensure_profile, use_profile_cache, use_session, Session, SessionHandle};
use crate::components::NoteCard;

const COMMITMENT_TAG: &str = "collaboration-commitment";
const APP_TAG: &str = "smartpushti";

#[derive(Clone, PartialEq, Default)]
struct Agreement {
    id: String,
    author_hex: String,
    created_at: u64,
    content: String,
}

/// Shared CollaborationAgreements — works on web, desktop, and mobile.
#[component]
pub fn CollaborationAgreements() -> Element {
    let session_data = use_session();
    let cache = use_profile_cache();
    let mut agreements = use_signal(Vec::<Agreement>::new);
    let mut loading = use_signal(|| true);
    let mut status = use_signal(|| Option::<String>::None);
    let mut refresh = use_signal(|| 0u32);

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

    let mut fetch_agreements = move || {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        loading.set(true);
        spawn(async move {
            let filter = Filter::new()
                .kind(Kind::TextNote)
                .hashtags(vec![COMMITMENT_TAG, APP_TAG])
                .limit(200);

            match session
                .0
                .client
                .fetch_events(filter, Duration::from_secs(10))
                .await
            {
                Ok(events) => {
                    let mut items: Vec<Agreement> = Vec::new();
                    for e in events.into_iter() {
                        ensure_profile(&session.0, &e.pubkey.to_hex(), cache).await;
                        items.push(Agreement {
                            id: e.id.to_hex(),
                            author_hex: e.pubkey.to_hex(),
                            created_at: e.created_at.as_secs(),
                            content: e.content.clone(),
                        });
                    }
                    items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
                    agreements.set(items);
                }
                Err(e) => status.set(Some(format!("Couldn't fetch agreements: {e}"))),
            }
            loading.set(false);
        });
    };

    use_effect(move || {
        refresh();
        fetch_agreements();
    });

    let my_pubkey_hex = session_data()
        .as_ref()
        .and_then(|s| PublicKey::from_bech32(&s.npub).ok())
        .map(|pk| pk.to_hex())
        .unwrap_or_default();

    let delete_agreement = move |event_id: String| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        spawn(async move {
            if let Ok(id) = EventId::from_hex(&event_id) {
                let builder = EventBuilder::new(Kind::EventDeletion, "Deleted").tag(Tag::event(id));
                match builder.sign_with_keys(&session.0.keys) {
                    Ok(event) => {
                        let _ = session.0.client.send_event(&event).await;
                        refresh.set(refresh() + 1);
                    }
                    Err(e) => status.set(Some(format!("Couldn't sign deletion: {e}"))),
                }
            }
        });
    };

    rsx! {
        div { class: "max-w-3xl mx-auto px-4 py-8",
            div { class: "flex items-center justify-between mb-6",
                h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100",
                    "Collaboration Agreements"
                }
                Link {
                    to: "/collaboration-commitments",
                    class: "text-sm text-purple-600 dark:text-purple-400 hover:text-purple-500 dark:hover:text-purple-300",
                    "+ Add your commitment"
                }
            }

            if let Some(msg) = status() {
                div { class: "mb-4 text-sm text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 border border-purple-200 dark:border-purple-900 rounded-lg p-3",
                    "{msg}"
                }
            }

            if loading() && agreements().is_empty() {
                p { class: "text-sm text-gray-500 dark:text-gray-500", "Loading agreements…" }
            } else if agreements().is_empty() {
                p { class: "text-sm text-gray-500 dark:text-gray-500",
                    "No agreements yet — be the first to commit."
                }
            }

            div { class: "space-y-4",
                for agreement in agreements() {
                    {
                        let agreement_id = agreement.id.clone();
                        let show_delete = agreement.author_hex == my_pubkey_hex;
                        rsx! {
                            AgreementCard {
                                agreement: agreement.clone(),
                                show_delete,
                                on_delete: move |_| delete_agreement(agreement_id.clone()),
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Same fetch/tag as `CollaborationAgreements`, but scoped to a single
/// contributor's pubkey — reached via `/commitments/:npub`.
#[component]
pub fn CommitmentsByNpub(npub: String) -> Element {
    let session_data = use_session();
    let cache = use_profile_cache();
    let mut agreements = use_signal(Vec::<Agreement>::new);
    let mut loading = use_signal(|| true);
    let mut status = use_signal(|| Option::<String>::None);
    let mut refresh = use_signal(|| 0u32);

    let author_hex = PublicKey::from_bech32(&npub).ok().map(|pk| pk.to_hex());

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

    let mut fetch_commitments = {
        let author_hex = author_hex.clone();
        move || {
            let Some(session) = session.peek().clone().flatten() else {
                return;
            };
            let Some(author_hex) = author_hex.clone() else {
                status.set(Some("That doesn't look like a valid npub.".into()));
                loading.set(false);
                return;
            };

            loading.set(true);
            spawn(async move {
                ensure_profile(&session.0, &author_hex, cache).await;

                let Ok(pubkey) = PublicKey::from_hex(&author_hex) else {
                    status.set(Some("That doesn't look like a valid npub.".into()));
                    loading.set(false);
                    return;
                };

                let filter = Filter::new()
                    .kind(Kind::TextNote)
                    .author(pubkey)
                    .hashtags(vec![COMMITMENT_TAG, APP_TAG])
                    .limit(200);

                match session
                    .0
                    .client
                    .fetch_events(filter, Duration::from_secs(10))
                    .await
                {
                    Ok(events) => {
                        let mut items: Vec<Agreement> = events
                            .into_iter()
                            .map(|e| Agreement {
                                id: e.id.to_hex(),
                                author_hex: e.pubkey.to_hex(),
                                created_at: e.created_at.as_secs(),
                                content: e.content.clone(),
                            })
                            .collect();
                        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
                        agreements.set(items);
                    }
                    Err(e) => status.set(Some(format!("Couldn't fetch commitments: {e}"))),
                }
                loading.set(false);
            });
        }
    };

    use_effect(move || {
        refresh();
        fetch_commitments();
    });

    let my_pubkey_hex = session_data()
        .as_ref()
        .and_then(|s| PublicKey::from_bech32(&s.npub).ok())
        .map(|pk| pk.to_hex())
        .unwrap_or_default();

    let delete_agreement = move |event_id: String| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        spawn(async move {
            if let Ok(id) = EventId::from_hex(&event_id) {
                let builder = EventBuilder::new(Kind::EventDeletion, "Deleted").tag(Tag::event(id));
                match builder.sign_with_keys(&session.0.keys) {
                    Ok(event) => {
                        let _ = session.0.client.send_event(&event).await;
                        refresh.set(refresh() + 1);
                    }
                    Err(e) => status.set(Some(format!("Couldn't sign deletion: {e}"))),
                }
            }
        });
    };

    let profile_cache = use_profile_cache();
    let display_name = author_hex
        .as_ref()
        .and_then(|hex| profile_cache.read().get(hex).cloned())
        .map(|p| p.name)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| npub.clone());

    rsx! {
        div { class: "max-w-3xl mx-auto px-4 py-8",
            div { class: "flex items-center justify-between mb-6",
                div {
                    h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100",
                        "Commitments by {display_name}"
                    }
                    p { class: "text-xs text-gray-500 dark:text-gray-500 font-mono truncate",
                        "{npub}"
                    }
                }
                Link {
                    to: "/collaboration-agreements",
                    class: "text-sm text-purple-600 dark:text-purple-400 hover:text-purple-500 dark:hover:text-purple-300 flex-shrink-0",
                    "All agreements →"
                }
            }

            if let Some(msg) = status() {
                div { class: "mb-4 text-sm text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 border border-purple-200 dark:border-purple-900 rounded-lg p-3",
                    "{msg}"
                }
            }

            if loading() && agreements().is_empty() {
                p { class: "text-sm text-gray-500 dark:text-gray-500", "Loading commitments…" }
            } else if agreements().is_empty() && status().is_none() {
                p { class: "text-sm text-gray-500 dark:text-gray-500",
                    "No commitments from this contributor yet."
                }
            }

            div { class: "space-y-4",
                for agreement in agreements() {
                    AgreementCard {
                        agreement: agreement.clone(),
                        show_delete: agreement.author_hex == my_pubkey_hex,
                        on_delete: {
                            let id = agreement.id.clone();
                            move |_| delete_agreement(id.clone())
                        },
                    }
                }
            }
        }
    }
}

#[component]
fn AgreementCard(
    agreement: Agreement,
    #[props(default)] show_delete: bool,
    #[props(default)] on_delete: Option<EventHandler<()>>,
) -> Element {
    let profile_cache = use_profile_cache();
    let profile = profile_cache.read().get(&agreement.author_hex).cloned();

    let npub = PublicKey::from_hex(&agreement.author_hex)
        .ok()
        .and_then(|pk| pk.to_bech32().ok())
        .unwrap_or_else(|| agreement.author_hex.clone());

    let display_name = profile
        .as_ref()
        .map(|p| p.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| npub.clone());

    rsx! {
        div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-xl p-4",
            div { class: "flex items-center justify-between mb-2",
                Link {
                    to: format!("/commitments/{npub}"),
                    class: "text-xs text-gray-500 dark:text-gray-500 hover:text-purple-600 dark:hover:text-purple-400 hover:underline",
                    "{display_name}"
                }
                if show_delete {
                    button {
                        class: "text-xs text-red-600 dark:text-red-400 hover:text-red-500 dark:hover:text-red-300 font-medium",
                        onclick: move |_| {
                            if let Some(handler) = &on_delete {
                                handler.call(());
                            }
                        },
                        "Delete"
                    }
                }
            }
            p { class: "text-sm text-gray-900 dark:text-gray-100 whitespace-pre-wrap break-words",
                "{agreement.content}"
            }
        }
    }
}
