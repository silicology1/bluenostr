use api::Storage;
use web_sys::{window, Storage as WebStorageKeyValue};

/// Web platform storage implementation using `localStorage`.
#[derive(Clone, Default)]
pub struct WebStorage;

impl WebStorage {
    pub fn new() -> Self {
        Self
    }
}

fn local_storage() -> Option<WebStorageKeyValue> {
    window()?.local_storage().ok()?
}

impl Storage for WebStorage {
    fn get(&self, key: &str) -> Option<String> {
        let storage = local_storage()?;
        storage.get_item(key).ok()?
    }

    fn set(&self, key: &str, value: &str) {
        if let Some(storage) = local_storage() {
            let _ = storage.set_item(key, value);
        }
    }

    fn remove(&self, key: &str) {
        if let Some(storage) = local_storage() {
            let _ = storage.remove_item(key);
        }
    }
}
