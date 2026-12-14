#![allow(non_snake_case)]

use std::collections::HashSet;

use dioxus::prelude::*;
use nostr_sdk::prelude::*;

use api::hooks::{
    ensure_profile, fetch_curated_shards, publish_curated_list, use_encrypted_blob, use_profile_cache,
    use_session, Session, SessionHandle, SHARD_SIZE,
};

fn parse_npub(input: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    let pk = PublicKey::from_bech32(input)
        .or_else(|_| PublicKey::from_hex(input))
        .ok()?;
    pk.to_bech32().ok()
}

fn shorten(s: &str) -> String {
    if s.len() <= 16 {
        s.to_string()
    } else {
        format!("{}…{}", &s[..8], &s[s.len() - 6..])
    }
}

/// Shared MyListHome — works on web, desktop, and mobile.
#[component]
pub fn MyListHome() -> Element {
    let mut keyword = use_signal(String::new);
    let nav = use_navigator();

    let go = move |_| {
        let k = keyword().trim().to_lowercase();
        if !k.is_empty() {
            nav.push(format!("/lists/{k}"));
        }
    };

    rsx! {
        div { class: "max-w-md mx-auto px-4 py-12",
            h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100 mb-2",
                "Create or edit a list"
            }
            p { class: "text-sm text-gray-500 dark:text-gray-400 mb-4",
                "Enter a keyword, like \"mentalhealth\". This creates a list under your own account — "
                "anyone can then follow the curated #keyword feed for your list."
            }
            div { class: "flex gap-2",
                input {
                    class: "flex-1 bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                    r#type: "text",
                    placeholder: "e.g. mentalhealth",
                    value: "{keyword}",
                    oninput: move |e| keyword.set(e.value()),
                }
                button {
                    class: "bg-purple-600 hover:bg-purple-500 text-white rounded-lg px-4 py-2 text-sm font-medium transition-colors",
                    onclick: go,
                    "Open"
                }
            }
        }
    }
}

/// Shared MyListEditor — works on web, desktop, and mobile.
#[component]
pub fn MyListEditor(keyword: String) -> Element {
    let session_data = use_session();
    let encrypted_blob = use_encrypted_blob();
    let nav = use_navigator();
    let cache = use_profile_cache();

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

    let my_npub = session_data()
        .as_ref()
        .map(|s| s.npub.clone())
        .unwrap_or_default();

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

    let mut members: Signal<HashSet<String>> = use_signal(HashSet::new);
    let mut previous_shard_count = use_signal(|| 0usize);
    let mut loading = use_signal(|| false);
    let mut saving = use_signal(|| false);
    let mut new_member_input = use_signal(String::new);
    let mut status = use_signal(|| Option::<String>::None);

    let keyword_for_load = keyword.clone();
    let my_npub_for_load = my_npub.clone();
    use_effect(move || {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        let keyword = keyword_for_load.clone();
        let my_npub = my_npub_for_load.clone();
        loading.set(true);
        spawn(async move {
            let (fetched, shard_count) = fetch_curated_shards(&session.0, &my_npub, &keyword).await;
            members.set(fetched);
            previous_shard_count.set(shard_count);
            loading.set(false);
        });
    });

    use_effect(move || {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        for npub in members().into_iter() {
            let cache = cache;
            let session = session.clone();
            spawn(async move {
                if let Ok(pk) = PublicKey::from_bech32(&npub) {
                    ensure_profile(&session.0, &pk.to_hex(), cache).await;
                }
            });
        }
    });

    let add_member = move |_| match parse_npub(&new_member_input()) {
        Some(npub) => {
            let mut updated = members();
            updated.insert(npub);
            members.set(updated);
            new_member_input.set(String::new());
            status.set(None);
        }
        None => status.set(Some("Couldn't parse that as an npub".to_string())),
    };

    let keyword_for_save = keyword.clone();
    let save_list = move |_| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        let keyword = keyword_for_save.clone();
        let snapshot = members();
        let prev_count = previous_shard_count();
        saving.set(true);
        status.set(None);
        spawn(async move {
            match publish_curated_list(&session.0, &keyword, &snapshot, prev_count).await {
                Ok(_) => {
                    status.set(Some(format!("List saved — {} members.", snapshot.len())));
                    previous_shard_count.set((snapshot.len().div_ceil(SHARD_SIZE)).max(1));
                }
                Err(e) => status.set(Some(format!("Couldn't save list: {e}"))),
            }
            saving.set(false);
        });
    };

    let share_keyword = keyword.clone();

    rsx! {
        div { class: "max-w-2xl mx-auto px-4 py-8",
            h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100 mb-1",
                "Your list: #{keyword}"
            }
            p { class: "text-sm text-gray-500 dark:text-gray-400 mb-1",
                "Only accounts below appear on the public #{keyword} feed for your list. Changes take effect once you save."
            }
            Link {
                to: format!("/list/{my_npub}/{share_keyword}"),
                class: "text-sm text-purple-600 dark:text-purple-400 hover:underline",
                "View the public feed →"
            }

            if let Some(msg) = status() {
                div { class: "mt-4 mb-4 text-sm text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 border border-purple-200 dark:border-purple-900 rounded-lg p-3",
                    "{msg}"
                }
            }

            div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-4 mb-6 mt-6",
                div { class: "flex gap-2",
                    input {
                        class: "flex-1 bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                        r#type: "text",
                        placeholder: "npub1...",
                        value: "{new_member_input}",
                        oninput: move |e| new_member_input.set(e.value()),
                    }
                    button {
                        class: "bg-purple-600 hover:bg-purple-500 text-white rounded-lg px-4 py-2 text-sm font-medium transition-colors",
                        onclick: add_member,
                        "Add"
                    }
                }
            }

            div { class: "flex items-center justify-between mb-3",
                h2 { class: "text-sm font-medium text-gray-500 dark:text-gray-400 uppercase tracking-wide",
                    "{members().len()} members"
                }
                button {
                    class: "bg-purple-600 hover:bg-purple-500 disabled:opacity-50 text-white rounded-lg px-4 py-2 text-sm font-medium transition-colors",
                    disabled: saving(),
                    onclick: save_list,
                    if saving() {
                        "Saving..."
                    } else {
                        "Save list"
                    }
                }
            }

            if loading() {
                p { class: "text-sm text-gray-500 dark:text-gray-500 mb-3", "Loading current list..." }
            }

            div { class: "space-y-2 pb-8",
                for npub in members().into_iter().collect::<Vec<_>>() {
                    div {
                        key: "{npub}",
                        class: "flex items-center justify-between bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-lg px-3 py-2",
                        div { class: "min-w-0",
                            p { class: "text-sm text-gray-900 dark:text-gray-100 truncate",
                                {
                                    PublicKey::from_bech32(&npub)
                                        .ok()
                                        .and_then(|pk| cache.read().get(&pk.to_hex()).map(|p| p.name.clone()))
                                        .unwrap_or_else(|| shorten(&npub))
                                }
                            }
                            p { class: "text-xs text-gray-500 dark:text-gray-500 font-mono truncate",
                                "{shorten(&npub)}"
                            }
                        }
                        button {
                            class: "text-xs text-red-600 dark:text-red-400 hover:text-red-500 dark:hover:text-red-300 font-medium flex-shrink-0 ml-3",
                            onclick: move |_| {
                                let mut updated = members();
                                updated.remove(&npub);
                                members.set(updated);
                            },
                            "Remove"
                        }
                    }
                }
            }
        }
    }
}
