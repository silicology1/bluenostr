use api::FileSaver;

/// Desktop saver: opens a native "Save as" dialog and writes the file.
#[derive(Clone, Default)]
pub struct DesktopFileSaver;

impl DesktopFileSaver {
    pub fn new() -> Self {
        Self
    }
}

impl FileSaver for DesktopFileSaver {
    fn save(&self, filename: &str, _mime: &str, bytes: &[u8]) -> Result<(), String> {
        let ext = filename.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
        let mut dialog = rfd::FileDialog::new().set_file_name(filename);
        if !ext.is_empty() {
            dialog = dialog.add_filter(ext.to_uppercase(), &[ext]);
        }
        let Some(path) = dialog.save_file() else {
            // User cancelled the dialog.
            return Ok(());
        };
        std::fs::write(&path, bytes).map_err(|e| format!("Couldn't save {}: {e}", path.display()))
    }
}
