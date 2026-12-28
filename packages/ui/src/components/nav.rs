//! Shared application navigation bar.
//!
//! This used to live in the web crate. It is now shared because it only
//! needs path strings (e.g. `/profile/npub1...`) rather than a platform
//! `Routable` enum, so the same markup and Tailwind classes work on web,
//! desktop, and mobile.

#![allow(non_snake_case)]

use dioxus::prelude::*;

use crate::components::NotificationBell;
use crate::constants::APP_NAME;
use api::{
    auth_redirect, logout as do_logout, use_encrypted_blob, use_session, use_storage, AuthRedirect,
    Session, SessionHandle,
};

#[component]
pub fn Nav() -> Element {
    let mut nav_open = use_signal(|| false);
    let theme = use_context::<Signal<String>>();
    let session = use_session();
    let encrypted_blob = use_encrypted_blob();
    let storage = use_storage();
    let nav = use_navigator();

    let my_npub = session().as_ref().map(|s| s.npub.clone());
    let storage_desktop = storage.clone();
    let storage_mobile = storage.clone();

    // A live session instance for the notification bell — same pattern
    // used on Home/Thread/Profile, kept local to Nav so the bell can
    // fetch/poll without every page needing to thread it through.
    let session_handle = use_resource(move || {
        let data = session();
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
    let session_for_bell = session_handle().flatten();

    rsx! {
        nav { class: "bg-white border-gray-200 dark:bg-gray-900 dark:border-gray-700 border-b",
            div { class: "max-w-screen-xl mx-auto flex items-center justify-between p-4",

                Link {
                    to: "/",
                    class: "text-xl font-semibold text-gray-900 dark:text-white",
                    {APP_NAME}
                }

                button {
                    class: "lg:hidden inline-flex items-center p-2 w-10 h-10 justify-center text-sm text-gray-500 rounded-lg hover:bg-gray-100 focus:outline-none focus:ring-2 focus:ring-gray-200 dark:text-gray-400 dark:hover:bg-gray-700 dark:focus:ring-gray-600",
                    onclick: move |_| nav_open.set(!nav_open()),
                    span { class: "sr-only", "Toggle Menu" }
                    svg {
                        class: "w-5 h-5",
                        xmlns: "http://www.w3.org/2000/svg",
                        fill: "none",
                        view_box: "0 0 17 14",
                        path {
                            stroke: "currentColor",
                            stroke_linecap: "round",
                            stroke_linejoin: "round",
                            stroke_width: "2",
                            d: "M1 1h15M1 7h15M1 13h15",
                        }
                    }
                }

                div { class: "hidden lg:flex items-center space-x-8",
                    NavbarItems { theme, session, encrypted_blob }
                    if session().is_some() {
                        NotificationBell { session: session_for_bell.clone() }
                    }
                    if let Some(my_npub) = my_npub.clone() {
                        Link {
                            to: format!("/profile/{my_npub}"),
                            class: "text-sm px-3 py-1.5 rounded-lg bg-gray-100 hover:bg-gray-200 text-gray-800 dark:bg-gray-800 dark:hover:bg-gray-700 dark:text-gray-100 transition-colors",
                            "Profile"
                        }
                    }
                    if session().is_some() {
                        button {
                            class: "text-sm px-3 py-1.5 rounded-lg bg-gray-100 hover:bg-gray-200 text-gray-800 dark:bg-gray-800 dark:hover:bg-gray-700 dark:text-gray-100 transition-colors",
                            onclick: move |_| {
                                do_logout(session, encrypted_blob, storage_desktop.clone());
                                nav.push("/login");
                            },
                            "Log out"
                        }
                    }
                }
            }

            div { class: if nav_open() { "block lg:hidden" } else { "hidden lg:hidden" },
                div { class: "px-4 py-3 space-y-2 text-xl border-t border-gray-200 dark:border-gray-700",
                    NavbarItems { theme, session, encrypted_blob }
                    if session().is_some() {
                        div { class: "py-2 px-4",
                            NotificationBell { session: session_for_bell.clone() }
                        }
                    }
                    if let Some(my_npub) = my_npub.clone() {
                        Link {
                            to: format!("/profile/{my_npub}"),
                            class: "block py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                            onclick: move |_| nav_open.set(false),
                            "Profile"
                        }
                    }
                    if session().is_some() {
                        button {
                            class: "w-full text-left py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                            onclick: move |_| {
                                do_logout(session, encrypted_blob, storage_mobile.clone());
                                nav.push("/login");
                                nav_open.set(false);
                            },
                            "Log out"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn NavbarItems(
    theme: Signal<String>,
    session: Signal<Option<api::SessionData>>,
    encrypted_blob: Signal<Option<api::EncryptedBlob>>,
) -> Element {
    let mut toggle_dark_mode = move |_| {
        let next = if theme() == "dark" { "light" } else { "dark" };
        theme.set(next.to_string());
        let js = format!(
            "document.documentElement.classList.toggle('dark', {});",
            if next == "dark" { "true" } else { "false" },
        );
        document::eval(&js);
    };

    // Only relevant when signed out — once `session` is `Some`, Nav
    // already shows Profile/Log out instead, so this link never needs
    // to appear alongside them.
    let auth_path = match auth_redirect(session, encrypted_blob) {
        AuthRedirect::Unlock => "/unlock",
        AuthRedirect::Login => "/login",
    };
    let auth_label = match auth_redirect(session, encrypted_blob) {
        AuthRedirect::Unlock => "Unlock",
        AuthRedirect::Login => "Login",
    };

    rsx! {
        Link {
            to: "/",
            class: "block py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
            "Home"
        }
        Link {
            to: "/public",
            class: "block py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
            "Public"
        }
        Link {
            to: "/following",
            class: "block py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
            "Following"
        }
        Link {
            to: "/post",
            class: "block py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
            "Post"
        }
        Link {
            to: "/quizzes",
            class: "block py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
            "Quizzes"
        }
        Link {
            to: "/quiz/upload",
            class: "block py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
            "Upload quiz"
        }
        Link {
            to: "/typst-quizzes",
            class: "block py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
            "Typst quizzes"
        }
        Link {
            to: "/typst-quiz/upload",
            class: "block py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
            "Upload Typst quiz"
        }

        ListsDropdown {}

        if session().is_none() {
            Link {
                to: auth_path,
                class: "block py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                "{auth_label}"
            }
        }

        button {
            class: "p-2 rounded-full bg-gray-200 dark:bg-gray-600 text-gray-800 dark:text-white hover:bg-gray-300 dark:hover:bg-gray-500 transition-colors",
            onclick: move |evt| toggle_dark_mode(evt),
            title: if theme() == "dark" { "Switch to light mode" } else { "Switch to dark mode" },
            aria_label: if theme() == "dark" { "Switch to light mode" } else { "Switch to dark mode" },
            if theme() == "dark" {
                svg {
                    class: "w-5 h-5",
                    xmlns: "http://www.w3.org/2000/svg",
                    fill: "none",
                    view_box: "0 0 24 24",
                    stroke: "currentColor",
                    stroke_width: "2",
                    stroke_linecap: "round",
                    stroke_linejoin: "round",
                    circle { cx: "12", cy: "12", r: "4" }
                    path { d: "M12 2v2 M12 20v2 M4.93 4.93l1.41 1.41 M17.66 17.66l1.41 1.41 M2 12h2 M20 12h2 M6.34 17.66l-1.41 1.41 M19.07 4.93l-1.41 1.41" }
                }
            } else {
                svg {
                    class: "w-5 h-5",
                    xmlns: "http://www.w3.org/2000/svg",
                    fill: "none",
                    view_box: "0 0 24 24",
                    stroke: "currentColor",
                    stroke_width: "2",
                    stroke_linecap: "round",
                    stroke_linejoin: "round",
                    path { d: "M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z" }
                }
            }
        }
    }
}

/// "Lists" dropdown grouping the list-related routes (curating a list,
/// the saved-feeds page for browsing lists you've collected, and the
/// collaboration commitment pages).
#[component]
fn ListsDropdown() -> Element {
    let mut open = use_signal(|| false);

    rsx! {
        // Desktop: click-to-open dropdown
        div { class: "hidden lg:block relative",
            button {
                class: "flex items-center gap-1 py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                onclick: move |evt| {
                    evt.stop_propagation();
                    open.set(!open());
                },
                "Lists"
                svg {
                    class: if open() { "w-3 h-3 rotate-180 transition-transform" } else { "w-3 h-3 transition-transform" },
                    xmlns: "http://www.w3.org/2000/svg",
                    fill: "none",
                    view_box: "0 0 10 6",
                    path {
                        stroke: "currentColor",
                        stroke_linecap: "round",
                        stroke_linejoin: "round",
                        stroke_width: "1.5",
                        d: "M1 1l4 4 4-4",
                    }
                }
            }
            if open() {
                div {
                    class: "fixed inset-0 z-10",
                    onclick: move |_| open.set(false),
                }
                div { class: "absolute left-0 mt-1 w-52 z-20 bg-white dark:bg-gray-800 border border-gray-200 dark:border-gray-700 rounded-lg shadow-lg py-1",
                    Link {
                        to: "/lists",
                        class: "block py-2 px-4 text-sm text-gray-700 hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                        onclick: move |_| open.set(false),
                        "My List"
                    }
                    Link {
                        to: "/feeds",
                        class: "block py-2 px-4 text-sm text-gray-700 hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                        onclick: move |_| open.set(false),
                        "My Feeds"
                    }
                    div { class: "my-1 border-t border-gray-100 dark:border-gray-700" }
                    Link {
                        to: "/collaboration-commitments",
                        class: "block py-2 px-4 text-sm text-gray-700 hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                        onclick: move |_| open.set(false),
                        "Submit Commitment"
                    }
                    Link {
                        to: "/collaboration-agreements",
                        class: "block py-2 px-4 text-sm text-gray-700 hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                        onclick: move |_| open.set(false),
                        "Collaboration Agreements"
                    }
                    div { class: "my-1 border-t border-gray-100 dark:border-gray-700" }

                    Link {
                        to: "/public-bsky-feeds",
                        class: "block py-2 px-4 text-sm text-gray-700 hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                        onclick: move |_| open.set(false),
                        "BlueSky Feeds"
                    }
                }
            }
        }

        // Mobile: inline expandable section instead of an absolute
        // dropdown, since the stacked mobile menu has no room for a
        // floating panel.
        div { class: "block lg:hidden",
            button {
                class: "w-full flex items-center justify-between py-2 px-4 text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                onclick: move |_| open.set(!open()),
                "Lists"
                svg {
                    class: if open() { "w-3 h-3 rotate-180 transition-transform" } else { "w-3 h-3 transition-transform" },
                    xmlns: "http://www.w3.org/2000/svg",
                    fill: "none",
                    view_box: "0 0 10 6",
                    path {
                        stroke: "currentColor",
                        stroke_linecap: "round",
                        stroke_linejoin: "round",
                        stroke_width: "1.5",
                        d: "M1 1l4 4 4-4",
                    }
                }
            }
            if open() {
                div { class: "pl-4 space-y-1",
                    Link {
                        to: "/lists",
                        class: "block py-2 px-4 text-base text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                        onclick: move |_| open.set(false),
                        "My List"
                    }
                    Link {
                        to: "/feeds",
                        class: "block py-2 px-4 text-base text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                        onclick: move |_| open.set(false),
                        "My Feeds"
                    }
                    Link {
                        to: "/collaboration-commitments",
                        class: "block py-2 px-4 text-base text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                        onclick: move |_| open.set(false),
                        "Submit Commitment"
                    }
                    Link {
                        to: "/collaboration-agreements",
                        class: "block py-2 px-4 text-base text-gray-700 rounded hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                        onclick: move |_| open.set(false),
                        "Collaboration Agreements"
                    }
                    div { class: "my-1 border-t border-gray-100 dark:border-gray-700" }

                    Link {
                        to: "/public-bsky-feeds",
                        class: "block py-2 px-4 text-sm text-gray-700 hover:bg-gray-100 dark:text-white dark:hover:bg-gray-700",
                        onclick: move |_| open.set(false),
                        "BlueSky Feeds"
                    }
                }
            }
        }
    }
}
