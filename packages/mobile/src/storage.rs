//! Mobile persistent storage (stub — in-memory for now).
//!
//! On Android this could be backed by SharedPreferences or a file in the
//! app's internal storage directory.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use api::Storage;

#[derive(Clone, Default)]
pub struct MobileStorage {
    inner: Arc<RwLock<HashMap<String, String>>>,
}

impl MobileStorage {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Storage for MobileStorage {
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
