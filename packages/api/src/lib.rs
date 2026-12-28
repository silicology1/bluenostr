//! Shared Nostr API layer.
//!
//! This crate contains all the nostr-sdk–driven business logic that is
//! common to every platform (web, desktop, mobile). It depends only on
//! `nostr-sdk` and platform-agnostic crates — nothing browser-specific.
//!
//! Platform-specific concerns (Web Crypto, localStorage, Android Keystore
//! via JNI) live behind traits defined here and are implemented in each
//! platform crate.

/// Relay URLs shared by every client in the app.
pub const DEFAULT_RELAYS: &[&str] = &[
    "wss://relay.damus.io",
    "wss://offchain.pub",
    "wss://nos.lol",
    "wss://purplepag.es",
    "wss://relay.primal.net",
    "wss://relay.snort.social",
    "wss://nostr.bitcoiner.social",
    "wss://nostr.mom",
    "wss://relay.nostr.info",
    "wss://relay.nos.social",
    "wss://purplerelay.com",
];

pub mod crypto;
pub mod download;
pub mod hooks;
pub mod quiz;
pub mod quiz_typst;
#[cfg(not(target_arch = "wasm32"))]
mod quiz_pdf;
mod typst_engine;
pub mod storage;

pub use crypto::{provide_crypto, use_crypto, Crypto, EncryptedBlob};
pub use download::{provide_file_saver, use_file_saver, FileSaver};
pub use hooks::{
    bookmarks::*,
    curated_list::*,
    follows::*,
    notifications::*,
    profile::*,
    reactions::*,
    saved_feeds::*,
    session::*,
};
pub use storage::Storage;
