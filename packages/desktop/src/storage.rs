//! Desktop persistent storage using a simple file-based approach.
//!
//! For now this is an in-memory stub. A real implementation would write
//! to a file in the platform's config/data directory.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use api::Storage;

/// In-memory storage for desktop (stub — replace with file-backed storage).
#[derive(Clone, Default)]
pub struct DesktopStorage {
    inner: Arc<RwLock<HashMap<String, String>>>,
}

impl DesktopStorage {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Storage for DesktopStorage {
    fn get(&self, key: &str) -> Option<String> {
        self.inner.read().ok()?.get(key).cloned()
    }

    fn set(&self, key: &str, value: &str) {
        if let Ok(mut map) = self.inner.write() {
            map.insert(key.to_string(), value.to_string());
        }
    }

    fn remove(&self, key: &str) {
        if let Ok(mut map) = self.inner.write() {
            map.remove(key);
        }
    }
}
