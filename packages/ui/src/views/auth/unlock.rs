#![allow(non_snake_case)]

use api::hooks::{use_encrypted_blob, use_session};
use dioxus::prelude::*;

/// Shared Unlock page — works on web, desktop, and mobile.
///
/// The platform provides `on_unlock_passphrase` which handles the actual
/// decryption using its own `Crypto` implementation (Web Crypto on web,
/// Android Keystore via JNI on mobile, etc.).
#[component]
pub fn Unlock(
    /// Called with the passphrase when the user submits. The platform
    /// should call `api::hooks::unlock_session` with its `Crypto` impl.
    on_unlock_passphrase: EventHandler<String>,
) -> Element {
    let session = use_session();
    let encrypted_blob = use_encrypted_blob();
    let nav = use_navigator();
    let mut passphrase = use_signal(String::new);
    let mut error_msg = use_signal(|| Option::<String>::None);
    let mut unlocking = use_signal(|| false);

    use_effect(move || {
        if session().is_some() {
            nav.push("/");
        } else if encrypted_blob().is_none() {
            nav.push("/login");
        }
    });

    rsx! {
        div { class: "flex items-center justify-center min-h-screen px-4",
            div { class: "w-full max-w-md bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl shadow-xl p-8",
                h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100 mb-1",
                    "Welcome back"
                }
                p { class: "text-sm text-gray-500 dark:text-gray-400 mb-6",
                    "Enter your passphrase to unlock your session."
                }
                if let Some(msg) = error_msg() {
                    div { class: "mb-4 text-sm text-red-600 dark:text-red-400 bg-red-50 dark:bg-red-950 border border-red-200 dark:border-red-900 rounded-lg p-3",
                        "{msg}"
                    }
                }
                input {
                    class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm mb-3 focus:outline-none focus:ring-2 focus:ring-purple-600",
                    r#type: "password",
                    placeholder: "Passphrase",
                    value: "{passphrase}",
                    oninput: move |e| passphrase.set(e.value()),
                    onkeydown: move |e| {
                        if e.key() == Key::Enter {
                            let pass = passphrase();
                            if !pass.is_empty() {
                                let mut on_unlock = on_unlock_passphrase.clone();
                                unlocking.set(true);
                                error_msg.set(None);
                                on_unlock.call(pass);
                                unlocking.set(false);
                            }
                        }
                    },
                }
                button {
                    class: "w-full bg-purple-600 hover:bg-purple-500 disabled:opacity-50 text-white rounded-lg py-2.5 font-medium transition-colors",
                    disabled: unlocking() || passphrase().is_empty(),
                    onclick: move |_| {
                        let pass = passphrase();
                        if !pass.is_empty() {
                            let mut on_unlock = on_unlock_passphrase.clone();
                            unlocking.set(true);
                            error_msg.set(None);
                            on_unlock.call(pass);
                            unlocking.set(false);
                        }
                    },
                    if unlocking() {
                        "Unlocking..."
                    } else {
                        "Unlock"
                    }
                }
                button {
                    class: "block w-full text-center text-xs text-gray-400 dark:text-gray-500 hover:text-gray-600 dark:hover:text-gray-300 mt-4",
                    onclick: move |_| {
                        nav.push("/login");
                    },
                    "Not your account? Log in with a different key"
                }
            }
        }
    }
}
