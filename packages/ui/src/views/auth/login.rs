#![allow(non_snake_case)]

use api::hooks::{create_encrypted_session, has_locked_session, use_encrypted_blob, use_session};
use api::use_crypto;
use dioxus::prelude::*;
use dioxus_logger::tracing::{debug, error};
use nostr_sdk::prelude::*;

use crate::constants::APP_NAME;

/// Shared login / account-creation page.
///
/// The UI and Tailwind markup are identical on every platform. The only
/// platform-specific part is the `Crypto` implementation, which is read
/// from context (`api::use_crypto()`) and registered by each platform's
/// `login.rs` at startup.
#[component]
pub fn Login() -> Element {
    let mut mode = use_signal(|| "login".to_string());
    let mut key_input = use_signal(String::new);
    let mut passphrase = use_signal(String::new);
    let mut passphrase_confirm = use_signal(String::new);
    let mut error_msg = use_signal(|| Option::<String>::None);
    let mut loading = use_signal(|| false);
    let mut new_keys_preview = use_signal(|| Option::<Keys>::None);
    let copied_pub = use_signal(|| false);
    let copied_priv = use_signal(|| false);
    let nav = use_navigator();

    let session = use_session();
    let encrypted_blob = use_encrypted_blob();
    let crypto = use_crypto();

    use_effect(move || {
        if session().is_some() {
            nav.push("/");
        } else if has_locked_session(session, encrypted_blob) {
            nav.push("/unlock");
        }
    });
    if session().is_some() || has_locked_session(session, encrypted_blob) {
        return rsx! {
            div { class: "text-gray-500 dark:text-gray-400 text-center py-8", "Redirecting..." }
        };
    }
    let handle_connect = use_callback(move |keys: Keys| {
        let pass = passphrase();
        let confirm = passphrase_confirm();
        let crypto = crypto.clone();

        if pass.len() < 4 {
            error_msg.set(Some("Passphrase must be at least 4 characters.".into()));
            return;
        }
        if pass != confirm {
            error_msg.set(Some("Passphrases don't match.".into()));
            return;
        }

        loading.set(true);
        error_msg.set(None);
        let nav_clone = nav.clone();

        spawn(async move {
            let nsec = keys.secret_key().to_bech32().unwrap_or_default();
            let npub = keys.public_key().to_bech32().unwrap_or_default();

            match create_encrypted_session(session, encrypted_blob, crypto, nsec, npub, &pass).await {
                Ok(_) => {
                    debug!("session encrypted and stored, navigating");
                    nav_clone.push("/");
                }
                Err(e) => {
                    error!("encryption failed: {e}");
                    error_msg.set(Some(format!("Couldn't secure your session: {e}")));
                }
            }
            loading.set(false);
        });
    });

    // Copies the given text to the clipboard via the webview Clipboard API,
    // then flips the given `flag` signal to true for feedback.
    let copy_to_clipboard = move |text: String, mut flag: Signal<bool>| {
        let mut eval = document::eval(
            r#"
            let text = await dioxus.recv();
            try {
                await navigator.clipboard.writeText(text);
                dioxus.send(true);
            } catch (e) {
                dioxus.send(false);
            }
            "#,
        );
        spawn(async move {
            if eval.send(text).is_err() {
                return;
            }
            if let Ok(true) = eval.recv::<bool>().await {
                flag.set(true);
            }
        });
    };

    rsx! {
        div { class: "flex items-center justify-center min-h-screen px-4",
            div { class: "w-full max-w-md bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl shadow-xl p-8",

                div { class: "flex flex-col items-center mb-6",
                    div { class: "w-14 h-14 rounded-full bg-purple-600 flex items-center justify-center text-2xl font-bold mb-3 text-white",
                        "N"
                    }
                    h1 { class: "text-2xl font-semibold text-gray-900 dark:text-gray-100",
                        {APP_NAME}
                    }
                    p { class: "text-gray-500 dark:text-gray-400 text-sm mt-1",
                        "Health and Wellness Nostr Client"
                    }
                }

                div { class: "flex mb-6 bg-gray-100 dark:bg-gray-800 rounded-lg p-1",
                    button {
                        class: format!(
                            "flex-1 py-2 rounded-md text-sm font-medium transition-colors {}",
                            if mode() == "login" {
                                "bg-purple-600 text-white"
                            } else {
                                "text-gray-500 dark:text-gray-400 hover:text-gray-700 dark:hover:text-gray-200"
                            },
                        ),
                        onclick: move |_| {
                            mode.set("login".to_string());
                            error_msg.set(None);
                        },
                        "Log In"
                    }
                    button {
                        class: format!(
                            "flex-1 py-2 rounded-md text-sm font-medium transition-colors {}",
                            if mode() == "create" {
                                "bg-purple-600 text-white"
                            } else {
                                "text-gray-500 dark:text-gray-400 hover:text-gray-700 dark:hover:text-gray-200"
                            },
                        ),
                        onclick: move |_| {
                            mode.set("create".to_string());
                            error_msg.set(None);
                            new_keys_preview.set(None);
                        },
                        "Create Account"
                    }
                }

                if let Some(msg) = error_msg() {
                    div { class: "mb-4 text-sm text-red-600 dark:text-red-400 bg-red-50 dark:bg-red-950 border border-red-200 dark:border-red-900 rounded-lg p-3",
                        "{msg}"
                    }
                }

                if mode() == "login" {
                    div { class: "space-y-4",
                        div {
                            label { class: "block text-sm text-gray-500 dark:text-gray-400 mb-1",
                                "Private key"
                            }
                            input {
                                class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                                r#type: "password",
                                placeholder: "nsec1... or hex secret key",
                                value: "{key_input}",
                                oninput: move |e| key_input.set(e.value()),
                            }
                        }
                        div {
                            label { class: "block text-sm text-gray-500 dark:text-gray-400 mb-1",
                                "Choose a passphrase"
                            }
                            input {
                                class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                                r#type: "password",
                                placeholder: "At least 4 characters",
                                value: "{passphrase}",
                                oninput: move |e| passphrase.set(e.value()),
                            }
                        }
                        div {
                            label { class: "block text-sm text-gray-500 dark:text-gray-400 mb-1",
                                "Confirm passphrase"
                            }
                            input {
                                class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                                r#type: "password",
                                value: "{passphrase_confirm}",
                                oninput: move |e| passphrase_confirm.set(e.value()),
                            }
                        }
                        button {
                            class: "w-full bg-purple-600 hover:bg-purple-500 disabled:opacity-50 disabled:cursor-not-allowed text-white rounded-lg py-2.5 font-medium transition-colors",
                            disabled: loading(),
                            onclick: move |_| {
                                let input = key_input().trim().to_string();
                                if input.is_empty() {
                                    error_msg.set(Some("Enter your private key first.".into()));
                                    return;
                                }
                                match Keys::parse(&input) {
                                    Ok(keys) => handle_connect(keys),
                                    Err(e) => {
                                        error_msg.set(Some(format!("That doesn't look like a valid key: {e}")))
                                    }
                                }
                            },
                            if loading() {
                                "Securing session..."
                            } else {
                                "Log In"
                            }
                        }
                        p { class: "text-xs text-gray-400 dark:text-gray-500 text-center",
                            "Your key is encrypted with this passphrase before it's ever stored. Forget the passphrase and there's no recovery — same as losing the key itself."
                        }
                    }
                } else {
                    div { class: "space-y-4",
                        if let Some(keys) = new_keys_preview() {
                            div { class: "space-y-3",
                                div { class: "bg-gray-50 dark:bg-gray-800 rounded-lg p-3",
                                    p { class: "text-xs text-gray-500 dark:text-gray-400 mb-1",
                                        "Public key (npub) — share this"
                                    }
                                    p { class: "text-xs break-all text-green-600 dark:text-green-400 font-mono mb-2",
                                        "{keys.public_key().to_bech32().unwrap_or_default()}"
                                    }
                                    button {
                                        class: "w-full bg-green-100 hover:bg-green-200 dark:bg-green-900 dark:hover:bg-green-800 text-green-800 dark:text-green-200 rounded-lg py-1.5 text-xs font-medium transition-colors",
                                        onclick: {
                                            let npub = keys.public_key().to_bech32().unwrap_or_default();
                                            move |_| copy_to_clipboard(npub.clone(), copied_pub)
                                        },
                                        if copied_pub() {
                                            "Copied!"
                                        } else {
                                            "Copy public key"
                                        }
                                    }
                                }
                                div { class: "bg-gray-50 dark:bg-gray-800 rounded-lg p-3 border border-yellow-300 dark:border-yellow-800",
                                    p { class: "text-xs text-gray-500 dark:text-gray-400 mb-1",
                                        "Private key (nsec) — keep this secret and save it now"
                                    }
                                    p { class: "text-xs break-all text-yellow-600 dark:text-yellow-400 font-mono mb-2",
                                        "{keys.secret_key().to_bech32().unwrap_or_default()}"
                                    }
                                    button {
                                        class: "w-full bg-yellow-100 hover:bg-yellow-200 dark:bg-yellow-900 dark:hover:bg-yellow-800 text-yellow-800 dark:text-yellow-200 rounded-lg py-1.5 text-xs font-medium transition-colors",
                                        onclick: {
                                            let nsec = keys.secret_key().to_bech32().unwrap_or_default();
                                            move |_| copy_to_clipboard(nsec.clone(), copied_priv)
                                        },
                                        if copied_priv() {
                                            "Copied!"
                                        } else {
                                            "Copy private key"
                                        }
                                    }
                                }
                                div {
                                    label { class: "block text-sm text-gray-500 dark:text-gray-400 mb-1",
                                        "Choose a passphrase"
                                    }
                                    input {
                                        class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                                        r#type: "password",
                                        placeholder: "At least 4 characters",
                                        value: "{passphrase}",
                                        oninput: move |e| passphrase.set(e.value()),
                                    }
                                }
                                div {
                                    label { class: "block text-sm text-gray-500 dark:text-gray-400 mb-1",
                                        "Confirm passphrase"
                                    }
                                    input {
                                        class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                                        r#type: "password",
                                        value: "{passphrase_confirm}",
                                        oninput: move |e| passphrase_confirm.set(e.value()),
                                    }
                                }
                                button {
                                    class: "w-full bg-purple-600 hover:bg-purple-500 disabled:opacity-50 text-white rounded-lg py-2.5 font-medium transition-colors",
                                    disabled: loading(),
                                    onclick: move |_| {
                                        let keys_clone = keys.clone();
                                        handle_connect(keys_clone)
                                    },
                                    if loading() {
                                        "Connecting..."
                                    } else {
                                        "I've saved it — Continue"
                                    }
                                }
                                p { class: "text-xs text-gray-400 dark:text-gray-500 text-center",
                                    "This passphrase encrypts your key before it's stored on this device. Forget it and there's no recovery — same as losing the key itself."
                                }
                            }
                        } else {
                            div { class: "space-y-4",
                                p { class: "text-sm text-gray-500 dark:text-gray-400",
                                    "This generates a brand-new Nostr identity (a keypair) on your device. Nobody can recover your private key if you lose it, so save it somewhere safe on the next screen."
                                }
                                button {
                                    class: "w-full bg-purple-600 hover:bg-purple-500 text-white rounded-lg py-2.5 font-medium transition-colors",
                                    onclick: move |_| new_keys_preview.set(Some(Keys::generate())),
                                    "Generate New Keys"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
