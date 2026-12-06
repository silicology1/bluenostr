//! Pluggable persistent storage.
//!
//! Each platform provides its own implementation:
//! - Web: `localStorage` via `web_sys` (`target_arch = "wasm32"`)
//! - Native (desktop/mobile): file-based storage (everything else)
//!
//! The trait is object-safe so a concrete implementation can be placed in
//! Dioxus context once (`provide_session`) and used by shared UI.

use std::sync::Arc;

/// A key-value string store persisted on the device.
pub trait Storage: Send + Sync + 'static {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str);
    fn remove(&self, key: &str);
}

impl Storage for Arc<dyn Storage> {
    fn get(&self, key: &str) -> Option<String> {
        (**self).get(key)
    }

    fn set(&self, key: &str, value: &str) {
        (**self).set(key, value)
    }

    fn remove(&self, key: &str) {
        (**self).remove(key)
    }
}
