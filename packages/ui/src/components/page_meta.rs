#![allow(non_snake_case)]

use dioxus::prelude::*;

/// Overrides the document's OG/Twitter/description meta tags for the
/// current page. Renders duplicate `<meta>` tags into `<head>` with the
/// same `property`/`name` as the defaults in `index.html`; browsers
/// take the last one in document order, so whichever page is mounted
/// last "wins" over the static defaults.
///
/// Note: this only affects the live DOM after the Dioxus app has
/// loaded and run. Crawlers that don't execute JavaScript (most social
/// link-preview bots) will still see only the static tags baked into
/// `index.html` — see the SSR/prerender note where this is used.
#[component]
pub fn PageMeta(
    title: String,
    description: String,
    #[props(default)] image: Option<String>,
    #[props(default = "website".to_string())] og_type: String,
) -> Element {
    let image =
        image.unwrap_or_else(|| "https://symbiosky-nostr.vercel.app/og-image.jpg".to_string());

    rsx! {
        document::Title { "{title}" }
        document::Meta { name: "description", content: "{description}" }

        document::Meta { property: "og:type", content: "{og_type}" }
        document::Meta { property: "og:title", content: "{title}" }
        document::Meta { property: "og:description", content: "{description}" }
        document::Meta { property: "og:image", content: "{image}" }

        document::Meta { name: "twitter:card", content: "summary_large_image" }
        document::Meta { name: "twitter:title", content: "{title}" }
        document::Meta { name: "twitter:description", content: "{description}" }
        document::Meta { name: "twitter:image", content: "{image}" }
    }
}
