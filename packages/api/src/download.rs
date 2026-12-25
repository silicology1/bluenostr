//! Pluggable file saving for downloads.
//!
//! Each platform provides its own implementation:
//! - Web: creates a Blob and clicks a temporary download link.
//! - Desktop: native "Save as" dialog (`rfd`) and writes the file.
//! - Android: saves to the public Downloads folder via MediaStore.
//!
//! The trait is object-safe so the concrete implementation can be placed in
//! Dioxus context once at app startup and used by shared UI.

use std::sync::Arc;

use dioxus::prelude::*;

/// Saves file bytes to local storage on the current platform.
pub trait FileSaver: 'static + Send + Sync {
    /// Save `bytes` as `filename`. `mime` is a hint such as
    /// `application/pdf` or `text/plain`.
    ///
    /// Returns `Ok(())` when the file was saved (or the user cancelled a
    /// save dialog), and `Err(message)` when saving failed.
    fn save(&self, filename: &str, mime: &str, bytes: &[u8]) -> Result<(), String>;
}

/// Register the platform's `FileSaver` implementation for shared UI.
pub fn provide_file_saver(saver: Arc<dyn FileSaver>) {
    use_context_provider(|| saver);
}

/// Access the platform `FileSaver` implementation from shared UI.
pub fn use_file_saver() -> Arc<dyn FileSaver> {
    use_context::<Arc<dyn FileSaver>>()
}
