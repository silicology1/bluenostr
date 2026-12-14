#![allow(non_snake_case)]

use dioxus::prelude::*;
use nostr_sdk::prelude::*;
use std::collections::HashSet;

use api::hooks::{
    ensure_profile, fetch_contact_list_for, fetch_follower_count, fetch_followers_page,
    fetch_following, publish_contact_list, use_encrypted_blob, use_profile_cache, use_session,
    ApproxCount, Session, SessionHandle, LIST_PAGE_SIZE,
};

async fn next_followers_batch(
    session: &Session,
    target: &str,
    mut cursor: Option<Timestamp>,
    seen: &HashSet<String>,
    page_size: usize,
) -> (Vec<String>, Option<Timestamp>) {
    let mut new_authors = Vec::new();
    let mut added_this_call: HashSet<String> = HashSet::new();

    for _ in 0..5 {
        let page = fetch_followers_page(session, target, cursor, page_size).await;
        cursor = page.next_cursor;

        for author in page.authors {
            if seen.contains(&author) || !added_this_call.insert(author.clone()) {
                continue;
            }
            new_authors.push(author);
        }

        if !new_authors.is_empty() || cursor.is_none() {
            break;
        }
    }

    (new_authors, cursor)
}

#[derive(Clone, Copy, PartialEq)]
enum ListKind {
    Followers,
    Following,
}

/// Shared Followers page — works on web, desktop, and mobile.
#[component]
pub fn Followers(npub: String) -> Element {
    rsx! {
        UserListPage { npub, kind: ListKind::Followers }
    }
}

/// Shared FollowingUsers page — works on web, desktop, and mobile.
#[component]
pub fn FollowingUsers(npub: String) -> Element {
    rsx! {
        UserListPage { npub, kind: ListKind::Following }
    }
}

#[component]
fn UserListPage(npub: String, kind: ListKind) -> Element {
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

    let my_pubkey_hex = session_data()
        .as_ref()
        .and_then(|s| PublicKey::from_bech32(&s.npub).ok())
        .map(|pk| pk.to_hex())
        .unwrap_or_default();

    let target_pubkey_hex = PublicKey::from_bech32(&npub)
        .map(|pk| pk.to_hex())
        .unwrap_or_default();

    let mut followers_shown: Signal<Vec<String>> = use_signal(Vec::new);
    let mut followers_cursor: Signal<Option<Timestamp>> = use_signal(|| None);
    let mut followers_more_available = use_signal(|| true);
    let mut followers_seen: Signal<HashSet<String>> = use_signal(HashSet::new);
    let mut following_all: Signal<Vec<String>> = use_signal(Vec::new);
    let mut following_visible_count = use_signal(|| LIST_PAGE_SIZE);

    let mut total_count: Signal<Option<ApproxCount>> = use_signal(|| None);
    let mut loading = use_signal(|| true);
    let mut loading_more = use_signal(|| false);
    let mut status = use_signal(|| Option::<String>::None);
    let mut my_following: Signal<HashSet<String>> = use_signal(HashSet::new);
    let mut busy_pubkey: Signal<Option<String>> = use_signal(|| None);
    let mut profile_requested: Signal<HashSet<String>> = use_signal(HashSet::new);

    let request_profiles = use_callback(move |pubkeys: Vec<String>| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        let to_fetch: Vec<String> = {
            let mut requested = profile_requested.write();
            pubkeys
                .into_iter()
                .filter(|pk| requested.insert(pk.clone()))
                .collect()
        };
        if to_fetch.is_empty() {
            return;
        }
        spawn(async move {
            for pk in to_fetch {
                ensure_profile(&session.0, &pk, cache).await;
            }
        });
    });

    let load_first_page = use_callback(move |target: String| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        loading.set(true);
        status.set(None);
        followers_shown.set(Vec::new());
        followers_cursor.set(None);
        followers_more_available.set(true);
        followers_seen.set(HashSet::new());
        following_all.set(Vec::new());
        following_visible_count.set(LIST_PAGE_SIZE);
        total_count.set(None);

        spawn(async move {
            my_following.set(fetch_following(&session.0).await);

            match kind {
                ListKind::Followers => {
                    total_count.set(Some(fetch_follower_count(&session.0, &target).await));
                    let seen = followers_seen();
                    let (new_authors, next_cursor) =
                        next_followers_batch(&session.0, &target, None, &seen, LIST_PAGE_SIZE)
                            .await;
                    request_profiles(new_authors.clone());
                    followers_more_available.set(next_cursor.is_some());
                    followers_cursor.set(next_cursor);
                    let mut seen = seen;
                    seen.extend(new_authors.iter().cloned());
                    followers_seen.set(seen);
                    followers_shown.set(new_authors);
                }
                ListKind::Following => {
                    let set = fetch_contact_list_for(&session.0, &target).await;
                    total_count.set(Some(ApproxCount::Exact(set.len())));
                    let mut list: Vec<String> = set.into_iter().collect();
                    list.sort();
                    let first_page: Vec<String> =
                        list.iter().take(LIST_PAGE_SIZE).cloned().collect();
                    request_profiles(first_page);
                    following_all.set(list);
                }
            }
            loading.set(false);
        });
    });

    let target_for_effect = target_pubkey_hex.clone();
    use_effect(move || {
        let target = target_for_effect.clone();
        if !target.is_empty() {
            load_first_page(target);
        }
    });

    let mut load_more_followers = move |_| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        let target = target_pubkey_hex.clone();
        let cursor = followers_cursor();
        loading_more.set(true);
        spawn(async move {
            let seen = followers_seen();
            let (new_authors, next_cursor) =
                next_followers_batch(&session.0, &target, cursor, &seen, LIST_PAGE_SIZE).await;
            request_profiles(new_authors.clone());
            followers_more_available.set(next_cursor.is_some());
            followers_cursor.set(next_cursor);

            let mut seen = seen;
            seen.extend(new_authors.iter().cloned());
            followers_seen.set(seen);

            let mut shown = followers_shown();
            shown.extend(new_authors);
            followers_shown.set(shown);
            loading_more.set(false);
        });
    };

    let mut load_more_following = move |_| {
        let next_count = (following_visible_count() + LIST_PAGE_SIZE).min(following_all().len());
        let newly_visible: Vec<String> = following_all()
            .iter()
            .skip(following_visible_count())
            .take(next_count - following_visible_count())
            .cloned()
            .collect();
        request_profiles(newly_visible);
        following_visible_count.set(next_count);
    };

    let toggle_follow = move |pubkey_hex: String| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        busy_pubkey.set(Some(pubkey_hex.clone()));
        status.set(None);
        spawn(async move {
            let mut updated = my_following();
            if updated.contains(&pubkey_hex) {
                updated.remove(&pubkey_hex);
            } else {
                updated.insert(pubkey_hex.clone());
            }
            match publish_contact_list(&session.0, &updated).await {
                Ok(_) => my_following.set(updated),
                Err(e) => status.set(Some(e)),
            }
            busy_pubkey.set(None);
        });
    };

    let title = match kind {
        ListKind::Followers => "Followers",
        ListKind::Following => "Following",
    };

    let (visible_users, has_more): (Vec<String>, bool) = match kind {
        ListKind::Followers => (followers_shown(), followers_more_available()),
        ListKind::Following => {
            let all = following_all();
            let visible: Vec<String> = all
                .iter()
                .take(following_visible_count())
                .cloned()
                .collect();
            (visible, following_visible_count() < all.len())
        }
    };

    rsx! {
        div { class: "max-w-2xl mx-auto px-4 py-8",
            Link {
                to: format!("/profile/{npub}"),
                class: "text-sm text-gray-500 dark:text-gray-400 hover:text-purple-600 dark:hover:text-purple-400",
                "← Back to profile"
            }
            div { class: "flex items-baseline gap-2 mt-3 mb-6",
                h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100",
                    "{title}"
                }
                if let Some(count) = total_count() {
                    span { class: "text-sm text-gray-500 dark:text-gray-500", "({count.display()})" }
                }
            }

            if let Some(msg) = status() {
                div { class: "mb-4 text-sm text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 border border-purple-200 dark:border-purple-900 rounded-lg p-3",
                    "{msg}"
                }
            }

            if loading() {
                p { class: "text-sm text-gray-500 dark:text-gray-500", "Loading..." }
            } else if visible_users.is_empty() {
                p { class: "text-sm text-gray-500 dark:text-gray-500",
                    if kind == ListKind::Followers {
                        "No followers yet."
                    } else {
                        "Not following anyone yet."
                    }
                }
            } else {
                div { class: "space-y-2 pb-4",
                    for pubkey_hex in visible_users {
                        UserRow {
                            key: "{pubkey_hex}",
                            pubkey_hex: pubkey_hex.clone(),
                            is_me: pubkey_hex == my_pubkey_hex,
                            is_following: my_following().contains(&pubkey_hex),
                            busy: busy_pubkey().as_deref() == Some(pubkey_hex.as_str()),
                            on_toggle_follow: {
                                let pubkey_hex = pubkey_hex.clone();
                                let mut toggle_follow = toggle_follow.clone();
                                move |_| toggle_follow(pubkey_hex.clone())
                            },
                        }
                    }
                }
                if has_more {
                    div { class: "flex justify-center pb-8",
                        button {
                            class: "text-sm px-4 py-2 rounded-lg border border-gray-300 dark:border-gray-700 text-gray-600 dark:text-gray-300 hover:border-purple-300 hover:text-purple-600 dark:hover:border-purple-800 dark:hover:text-purple-400 transition-colors disabled:opacity-50",
                            disabled: loading_more(),
                            onclick: move |evt| {
                                match kind {
                                    ListKind::Followers => load_more_followers(evt),
                                    ListKind::Following => load_more_following(evt),
                                }
                            },
                            if loading_more() {
                                "Loading..."
                            } else {
                                "Load more"
                            }
                        }
                    }
                } else {
                    div { class: "pb-8" }
                }
            }
        }
    }
}

#[component]
fn UserRow(
    pubkey_hex: String,
    is_me: bool,
    is_following: bool,
    busy: bool,
    on_toggle_follow: EventHandler<()>,
) -> Element {
    let cache = use_profile_cache();
    let profile = cache.read().get(&pubkey_hex).cloned();
    let display_name = profile
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| pubkey_hex.clone());
    let npub = profile.as_ref().map(|p| p.npub.clone()).unwrap_or_default();
    let picture = profile.as_ref().and_then(|p| p.picture.clone());
    let initial = display_name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();

    rsx! {
        div { class: "flex items-center gap-3 bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-xl p-3",
            Link {
                to: format!("/profile/{npub}"),
                class: "flex items-center gap-3 min-w-0 flex-1 hover:opacity-80 transition-opacity",
                if let Some(url) = picture {
                    img {
                        class: "w-10 h-10 rounded-full object-cover flex-shrink-0",
                        src: "{url}",
                    }
                } else {
                    div { class: "w-10 h-10 rounded-full bg-purple-600 text-white flex items-center justify-center text-sm font-semibold flex-shrink-0",
                        "{initial}"
                    }
                }
                div { class: "min-w-0",
                    p { class: "text-sm font-medium text-gray-900 dark:text-gray-100 truncate",
                        "{display_name}"
                    }
                    p { class: "text-xs text-gray-500 dark:text-gray-500 font-mono truncate",
                        "{npub}"
                    }
                }
            }
            if !is_me {
                button {
                    class: if is_following { "text-xs px-3 py-1.5 rounded-full border border-gray-300 dark:border-gray-700 text-gray-600 dark:text-gray-300 hover:border-red-300 hover:text-red-500 dark:hover:border-red-800 dark:hover:text-red-400 transition-colors disabled:opacity-50 flex-shrink-0" } else { "text-xs px-3 py-1.5 rounded-full bg-purple-600 hover:bg-purple-500 text-white transition-colors disabled:opacity-50 flex-shrink-0" },
                    disabled: busy,
                    onclick: move |_| on_toggle_follow.call(()),
                    if busy {
                        "..."
                    } else if is_following {
                        "Following"
                    } else {
                        "Follow"
                    }
                }
            }
        }
    }
}
