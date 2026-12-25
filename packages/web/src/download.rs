use api::FileSaver;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use dioxus::prelude::*;

/// Web saver: builds a Blob and clicks a temporary download link.
#[derive(Clone, Default)]
pub struct WebFileSaver;

impl WebFileSaver {
    pub fn new() -> Self {
        Self
    }
}

impl FileSaver for WebFileSaver {
    fn save(&self, filename: &str, mime: &str, bytes: &[u8]) -> Result<(), String> {
        let b64 = STANDARD.encode(bytes);
        let filename = filename.replace('\\', "\\\\").replace('"', "\\\"");
        let mime = mime.replace('"', "");
        let js = format!(
            r#"(function() {{
                var bin = atob("{b64}");
                var arr = new Uint8Array(bin.length);
                for (var i = 0; i < bin.length; i++) {{ arr[i] = bin.charCodeAt(i); }}
                var blob = new Blob([arr], {{ type: "{mime}" }});
                var url = URL.createObjectURL(blob);
                var a = document.createElement("a");
                a.href = url;
                a.download = "{filename}";
                document.body.appendChild(a);
                a.click();
                a.remove();
                setTimeout(function() {{ URL.revokeObjectURL(url); }}, 1000);
            }})();"#
        );
        document::eval(&js);
        Ok(())
    }
}
