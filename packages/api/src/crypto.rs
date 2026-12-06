//! Pluggable encryption for Nostr private keys.
//!
//! Each platform provides its own implementation:
//! - Web: Web Crypto API (PBKDF2 + AES-GCM) via `web-sys` (`target_arch = "wasm32"`)
//! - Android: hardware-backed Keystore via JNI (`target_os = "android"`)
//! - Desktop / other native: to be implemented (`cfg(not(...))`)
//!
//! The trait is object-safe (via `async_trait`) so the concrete
//! implementation can be placed in Dioxus context once at app startup and
//! used by shared UI in the `ui` crate.

use std::sync::Arc;

use async_trait::async_trait;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

/// What gets written to persistent storage. No secret material here —
/// ciphertext, salt, and iv are all safe to expose; the passphrase never
/// touches storage.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EncryptedBlob {
    pub npub: String,
    pub ciphertext_b64: String,
    pub salt_b64: String,
    pub iv_b64: String,
    pub iterations: u32,
}

/// Encrypt / decrypt a Nostr private key under a passphrase-derived key.
#[async_trait(?Send)]
pub trait Crypto: 'static {
    async fn encrypt_nsec(
        &self,
        nsec: &str,
        npub: &str,
        passphrase: &str,
    ) -> Result<EncryptedBlob, String>;

    async fn decrypt_nsec(
        &self,
        blob: &EncryptedBlob,
        passphrase: &str,
    ) -> Result<String, String>;
}

/// Register the platform's `Crypto` implementation for shared UI.
///
/// Call once at the app root, before rendering any view that needs it.
pub fn provide_crypto(crypto: Arc<dyn Crypto>) {
    use_context_provider(|| crypto);
}

/// Access the platform `Crypto` implementation from shared UI.
pub fn use_crypto() -> Arc<dyn Crypto> {
    use_context::<Arc<dyn Crypto>>()
}
