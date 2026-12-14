#![allow(non_snake_case)]

use api::hooks::{ensure_profile, use_profile_cache};
use api::{fetch_notifications, use_notifications, Notification, NotificationKind, SessionHandle};
use dioxus::prelude::*;
use nostr_sdk::prelude::*;

fn shorten(s: &str) -> String {
    if s.len() <= 16 {
        s.to_string()
    } else {
        format!("{}…{}", &s[..8], &s[s.len() - 6..])
    }
}

/// Bell icon + unread badge + dropdown, meant to sit in the nav bar next
/// to Profile/Log out.
///
/// Shared across platforms: navigation is done by path string (e.g.
/// `/note/{id}`) so this component doesn't depend on any platform's
/// `Routable` enum.
#[component]
pub fn NotificationBell(session: Option<SessionHandle>) -> Element {
    let mut open = use_signal(|| false);
    let mut notif = use_notifications();
    let unread = notif.unread_count();

    // Fetch notifications whenever the session changes. `use_reactive!`
    // makes the non-reactive `session` prop act as a hook dependency.
    use_resource(use_reactive!(|session| {
        let session = session.clone();
        let mut notif = notif;
        async move {
            if let Some(session) = session {
                notif.loading.set(true);
                let items = fetch_notifications(&session.0).await;
                notif.unread.set(items.len());
                notif.items.set(items);
                notif.loading.set(false);
            }
        }
    }));

    rsx! {
        div { class: "relative",
            button {
                class: "relative p-2 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 text-gray-700 dark:text-gray-200",
                onclick: move |evt| {
                    evt.stop_propagation();
                    let was_open = open();
                    open.set(!was_open);
                    if !was_open {
                        notif.mark_all_read();
                    }
                },
                "🔔"
                if unread > 0 {
                    span { class: "absolute -top-1 -right-1 bg-red-500 text-white text-[10px] leading-none rounded-full min-w-[16px] h-4 px-1 flex items-center justify-center",
                        if unread > 9 {
                            "9+"
                        } else {
                            "{unread}"
                        }
                    }
                }
            }
            if open() {
                div {
                    class: "fixed inset-0 z-10",
                    onclick: move |_| open.set(false),
                }
                div { class: "absolute right-0 mt-2 w-80 max-h-96 overflow-y-auto z-20 bg-white dark:bg-gray-800 border border-gray-200 dark:border-gray-700 rounded-lg shadow-lg py-1",
                    NotificationList { session: session.clone() }
                }
            }
        }
    }
}

#[component]
fn NotificationList(session: Option<SessionHandle>) -> Element {
    let notif = use_notifications();
    let items = (notif.items)();

    if (notif.loading)() && items.is_empty() {
        return rsx! {
            p { class: "text-sm text-gray-500 dark:text-gray-500 px-4 py-6 text-center",
                "Loading..."
            }
        };
    }
    if items.is_empty() {
        return rsx! {
            p { class: "text-sm text-gray-500 dark:text-gray-500 px-4 py-6 text-center",
                "No notifications yet."
            }
        };
    }

    rsx! {
        for item in items {
            NotificationRow {
                key: "{item.id}",
                item: item.clone(),
                session: session.clone(),
            }
        }
    }
}

#[component]
fn NotificationRow(item: Notification, session: Option<SessionHandle>) -> Element {
    let cache = use_profile_cache();
    let nav = use_navigator();

    {
        let from_hex = item.from_hex.clone();
        let session = session.clone();
        use_effect(move || {
            let Some(session) = session.clone() else {
                return;
            };
            let from_hex = from_hex.clone();
            spawn(async move {
                ensure_profile(&session.0, &from_hex, cache).await;
            });
        });
    }

    let profile = cache.read().get(&item.from_hex).cloned();
    let display_name = profile
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| shorten(&item.from_hex));
    let profile_npub = profile
        .as_ref()
        .map(|p| p.npub.clone())
        .or_else(|| {
            PublicKey::from_hex(&item.from_hex)
                .ok()
                .and_then(|pk| pk.to_bech32().ok())
        })
        .unwrap_or_else(|| item.from_hex.clone());

    let (icon, text): (&str, String) = match &item.kind {
        NotificationKind::Follow => ("👤", format!("{display_name} started following you")),
        NotificationKind::Reply { preview, .. } => {
            ("💬", format!("{display_name} replied: {preview}"))
        }
        NotificationKind::Dm { preview } => ("✉️", format!("{display_name}: {preview}")),
    };

    let note_id = match &item.kind {
        NotificationKind::Reply { note_id, .. } => Some(note_id.clone()),
        _ => None,
    };

    rsx! {
        div {
            class: "flex items-start gap-2 px-4 py-2.5 text-sm hover:bg-gray-50 dark:hover:bg-gray-700 cursor-pointer border-b border-gray-100 dark:border-gray-700 last:border-b-0",
            onclick: move |_| {
                if let Some(note_id) = note_id.clone() {
                    nav.push(format!("/note/{note_id}"));
                } else {
                    nav.push(format!("/profile/{profile_npub}"));
                }
            },
            span { class: "flex-shrink-0", "{icon}" }
            span { class: "text-gray-800 dark:text-gray-100 line-clamp-2", "{text}" }
        }
    }
}
