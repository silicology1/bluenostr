#![allow(non_snake_case)]

use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

/// Default feed shown at bare `/public-bsky-feed`.
const DEFAULT_HANDLE: &str = "silicology.bsky.social";
const DEFAULT_RKEY: &str = "aaaexs73cmku6";

const BSKY_APPVIEW: &str = "https://public.api.bsky.app";

/// Starter feeds seeded into the saved-feeds list the very first time it's
/// loaded.
const DEFAULT_FEEDS: &[(&str, &str, &str)] = &[
    ("aendra.com", "verified-news", "Headlines from verified news organisations"),
    ("markrubin.bsky.social", "aaak6p5s2f3cu", "Academic Sky"),
    (DEFAULT_HANDLE, DEFAULT_RKEY, "Mental Health"),
];

// ---------- AT Protocol response shapes (only the fields we use) ----------

#[derive(Deserialize, Clone, PartialEq)]
struct FeedResponse {
    feed: Vec<FeedItem>,
    cursor: Option<String>,
}

#[derive(Deserialize, Clone, PartialEq)]
struct FeedItem {
    post: PostView,
    #[serde(default)]
    reason: Option<serde_json::Value>,
}

#[derive(Deserialize, Clone, PartialEq)]
struct PostView {
    uri: String,
    author: AuthorView,
    record: PostRecord,
    #[serde(default)]
    embed: Option<serde_json::Value>,
    #[serde(rename = "replyCount", default)]
    reply_count: u32,
    #[serde(rename = "repostCount", default)]
    repost_count: u32,
    #[serde(rename = "likeCount", default)]
    like_count: u32,
    #[serde(rename = "indexedAt")]
    indexed_at: String,
}

#[derive(Deserialize, Clone, PartialEq)]
struct AuthorView {
    handle: String,
    #[serde(rename = "displayName", default)]
    display_name: Option<String>,
    #[serde(default)]
    avatar: Option<String>,
}

#[derive(Deserialize, Clone, PartialEq, Default)]
struct PostRecord {
    text: String,
    #[serde(default)]
    facets: Vec<Facet>,
}

#[derive(Deserialize, Clone, PartialEq)]
struct Facet {
    index: FacetIndex,
    #[serde(default)]
    features: Vec<serde_json::Value>,
}

#[derive(Deserialize, Clone, PartialEq)]
struct FacetIndex {
    #[serde(rename = "byteStart")]
    byte_start: usize,
    #[serde(rename = "byteEnd")]
    byte_end: usize,
}

/// One piece of a rich-text render: either a plain span or a hyperlink.
#[derive(Clone, PartialEq)]
enum TextSegment {
    Text(String),
    Link { url: String, display: String },
}

/// One entry in the saved-feeds list (`/public-bsky-feeds`).
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct SavedFeed {
    handle: String,
    rkey: String,
    #[serde(default)]
    label: Option<String>,
}

// ---------- helpers ----------

fn parse_text_with_links(text: &str, facets: &[Facet]) -> Vec<TextSegment> {
    if !facets.is_empty() {
        parse_facets(text, facets)
    } else {
        parse_text_links(text)
    }
}

fn parse_facets(text: &str, facets: &[Facet]) -> Vec<TextSegment> {
    let mut segments = Vec::new();
    let mut sorted: Vec<&Facet> = facets.iter().collect();
    sorted.sort_by_key(|f| f.index.byte_start);

    let mut cursor: usize = 0;

    for facet in sorted {
        let start = facet.index.byte_start;
        let end = facet.index.byte_end;

        if start < cursor || end > text.len() || start >= end {
            continue;
        }
        if !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            continue;
        }

        if start > cursor {
            segments.push(TextSegment::Text(text[cursor..start].to_string()));
        }

        let facet_text = text[start..end].to_string();
        let mut handled = false;

        for feature in &facet.features {
            let ftype = feature.get("$type").and_then(|t| t.as_str());
            match ftype {
                Some("app.bsky.richtext.facet#link") => {
                    if let Some(uri) = feature.get("uri").and_then(|u| u.as_str()) {
                        segments.push(TextSegment::Link {
                            url: uri.to_string(),
                            display: facet_text.clone(),
                        });
                        handled = true;
                        break;
                    }
                }
                Some("app.bsky.richtext.facet#mention") => {
                    if let Some(did) = feature.get("did").and_then(|d| d.as_str()) {
                        segments.push(TextSegment::Link {
                            url: format!("https://bsky.app/profile/{did}"),
                            display: facet_text.clone(),
                        });
                        handled = true;
                        break;
                    }
                }
                Some("app.bsky.richtext.facet#tag") => {
                    if let Some(tag) = feature.get("tag").and_then(|t| t.as_str()) {
                        segments.push(TextSegment::Link {
                            url: format!("https://bsky.app/search?q=%23{}", url_encode(tag)),
                            display: facet_text.clone(),
                        });
                        handled = true;
                        break;
                    }
                }
                _ => {}
            }
        }

        if !handled {
            segments.push(TextSegment::Text(facet_text));
        }
        cursor = end;
    }

    if cursor < text.len() {
        segments.push(TextSegment::Text(text[cursor..].to_string()));
    }

    segments
}

fn parse_text_links(text: &str) -> Vec<TextSegment> {
    let mut segments = Vec::new();
    let mut start = 0;

    while start < text.len() {
        let rest = &text[start..];
        if let Some(offset) = find_url_offset(rest) {
            let abs_url_start = start + offset;
            if abs_url_start > start {
                segments.push(TextSegment::Text(text[start..abs_url_start].to_string()));
            }
            let url_rest = &text[abs_url_start..];
            let url_len = find_url_len(url_rest);
            let url = text[abs_url_start..abs_url_start + url_len].to_string();
            segments.push(TextSegment::Link {
                url: url.clone(),
                display: url,
            });
            start = abs_url_start + url_len;
        } else {
            segments.push(TextSegment::Text(text[start..].to_string()));
            break;
        }
    }

    if segments.is_empty() && !text.is_empty() {
        segments.push(TextSegment::Text(text.to_string()));
    }
    segments
}

fn find_url_offset(text: &str) -> Option<usize> {
    let mut best: Option<usize> = None;
    for prefix in &["https://", "http://"] {
        if let Some(pos) = text.find(prefix) {
            best = Some(match best {
                Some(b) => b.min(pos),
                None => pos,
            });
        }
    }
    best
}

fn find_url_len(text: &str) -> usize {
    let mut end = 0;
    for (i, c) in text.char_indices() {
        if c.is_whitespace() {
            break;
        }
        end = i + c.len_utf8();
    }
    let url = &text[..end];
    let trimmed = url.trim_end_matches(|c: char| matches!(c, '.' | ',' | ')' | ']' | '!' | '?' | ';' | ':'));
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.len()
    } else {
        end
    }
}

/// `https://bsky.app/profile/<handle>/feed/<rkey>` -> (handle, rkey)
fn parse_bsky_feed_url(url: &str) -> Option<(String, String)> {
    let after_profile = url.split("/profile/").nth(1)?;
    let mut parts = after_profile.splitn(3, '/');
    let handle = parts.next()?.to_string();
    let marker = parts.next()?;
    if marker != "feed" {
        return None;
    }
    let rkey = parts.next()?.trim_end_matches('/').to_string();
    if handle.is_empty() || rkey.is_empty() {
        return None;
    }
    Some((handle, rkey))
}

/// Minimal percent-encoder.
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn format_time(iso: &str) -> String {
    // Simple fallback formatting without js_sys::Date
    if iso.len() >= 16 {
        format!("{} {}", &iso[0..10], &iso[11..16])
    } else {
        iso.to_string()
    }
}

fn bsky_permalink(handle: &str, post_uri: &str) -> String {
    let rkey = post_uri.rsplit('/').next().unwrap_or("");
    format!("https://bsky.app/profile/{handle}/post/{rkey}")
}

#[derive(Clone, PartialEq)]
struct ImageEmbed {
    thumb: String,
    fullsize: String,
    alt: Option<String>,
}

fn embed_images(embed: &Option<serde_json::Value>) -> Vec<ImageEmbed> {
    let Some(embed) = embed else {
        return Vec::new();
    };
    if embed.get("$type").and_then(|t| t.as_str()) != Some("app.bsky.embed.images#view") {
        return Vec::new();
    }
    embed
        .get("images")
        .and_then(|i| i.as_array())
        .map(|imgs| {
            imgs.iter()
                .filter_map(|img| {
                    let thumb = img.get("thumb")?.as_str()?;
                    let fullsize = img
                        .get("fullsize")
                        .and_then(|f| f.as_str())
                        .unwrap_or(thumb);
                    let alt = img
                        .get("alt")
                        .and_then(|a| a.as_str())
                        .filter(|a| !a.is_empty())
                        .map(str::to_string);
                    Some(ImageEmbed {
                        thumb: thumb.to_string(),
                        fullsize: fullsize.to_string(),
                        alt,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Clone, PartialEq)]
struct VideoEmbed {
    playlist: String,
    thumbnail: Option<String>,
    alt: Option<String>,
}

fn embed_video(embed: &Option<serde_json::Value>) -> Option<VideoEmbed> {
    let embed = embed.as_ref()?;
    if embed.get("$type").and_then(|t| t.as_str()) != Some("app.bsky.embed.video#view") {
        return None;
    }
    let playlist = embed.get("playlist")?.as_str()?.to_string();
    let thumbnail = embed
        .get("thumbnail")
        .and_then(|t| t.as_str())
        .map(str::to_string);
    let alt = embed
        .get("alt")
        .and_then(|a| a.as_str())
        .filter(|a| !a.is_empty())
        .map(str::to_string);
    Some(VideoEmbed {
        playlist,
        thumbnail,
        alt,
    })
}

#[derive(Clone, PartialEq)]
struct ExternalEmbed {
    uri: String,
    title: String,
    description: String,
    thumb: Option<String>,
}

fn embed_external(embed: &Option<serde_json::Value>) -> Option<ExternalEmbed> {
    let embed = embed.as_ref()?;
    if embed.get("$type").and_then(|t| t.as_str()) != Some("app.bsky.embed.external#view") {
        return None;
    }
    let external = embed.get("external")?;
    let uri = external.get("uri")?.as_str()?.to_string();
    let title = external
        .get("title")
        .and_then(|t| t.as_str())
        .unwrap_or_default()
        .to_string();
    let description = external
        .get("description")
        .and_then(|d| d.as_str())
        .unwrap_or_default()
        .to_string();
    let thumb = external
        .get("thumb")
        .and_then(|t| t.as_str())
        .map(str::to_string);
    Some(ExternalEmbed {
        uri,
        title,
        description,
        thumb,
    })
}

fn repost_by(reason: &Option<serde_json::Value>) -> Option<String> {
    let reason = reason.as_ref()?;
    if reason.get("$type").and_then(|t| t.as_str()) != Some("app.bsky.feed.defs#reasonRepost") {
        return None;
    }
    let by = reason.get("by")?;
    let handle = by.get("handle").and_then(|h| h.as_str())?;
    let name = by
        .get("displayName")
        .and_then(|n| n.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or(handle);
    Some(name.to_string())
}

fn js_string_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

// ---------- network calls ----------

async fn resolve_handle(handle: &str) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Resolved {
        did: String,
    }
    let url = format!(
        "{BSKY_APPVIEW}/xrpc/com.atproto.identity.resolveHandle?handle={}",
        url_encode(handle)
    );
    let resp = reqwest::get(&url)
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!(
            "Couldn't resolve @{handle} (status {})",
            resp.status()
        ));
    }
    resp.json::<Resolved>()
        .await
        .map_err(|e| e.to_string())
        .map(|r| r.did)
}

async fn fetch_feed(feed_uri: &str, cursor: Option<String>) -> Result<FeedResponse, String> {
    let mut url = format!(
        "{BSKY_APPVIEW}/xrpc/app.bsky.feed.getFeed?feed={}&limit=30",
        url_encode(feed_uri)
    );
    if let Some(c) = cursor {
        url.push_str(&format!("&cursor={}", url_encode(&c)));
    }
    let resp = reqwest::get(&url)
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Couldn't load feed (status {})", resp.status()));
    }
    resp.json::<FeedResponse>().await.map_err(|e| e.to_string())
}

// ---------- components ----------

/// `/public-bsky-feed` — no params, just sends you to the default feed's
/// own URL so it's linkable/bookmarkable/shareable like any other feed.
#[component]
pub fn PublicBsky() -> Element {
    let nav = use_navigator();
    use_effect(move || {
        nav.replace(format!("/public-bsky-feed/{DEFAULT_HANDLE}/{DEFAULT_RKEY}"));
    });
    rsx! {
        div { class: "text-gray-500 dark:text-gray-400 text-center py-8", "Loading..." }
    }
}

/// A read-only view of a public Bluesky custom feed, addressed by the
/// creator's handle and the feed's rkey — fetched entirely from the
/// client against the public AT Protocol AppView, no login required.
#[component]
pub fn PublicBskyFeed(handle: String, rkey: String) -> Element {
    let mut feed_input = use_signal(|| format!("https://bsky.app/profile/{handle}/feed/{rkey}"));
    let mut posts: Signal<Vec<FeedItem>> = use_signal(Vec::new);
    let mut cursor = use_signal(|| Option::<String>::None);
    let mut current_feed_uri = use_signal(|| Option::<String>::None);
    let mut loading = use_signal(|| false);
    let mut loading_more = use_signal(|| false);
    let mut error = use_signal(|| Option::<String>::None);
    let mut is_saved = use_signal(|| false);
    let nav = use_navigator();

    let load_feed = use_callback(move |(handle, rkey): (String, String)| {
        loading.set(true);
        error.set(None);
        posts.set(Vec::new());
        cursor.set(None);
        spawn(async move {
            match resolve_handle(&handle).await {
                Ok(did) => {
                    let feed_uri = format!("at://{did}/app.bsky.feed.generator/{rkey}");
                    current_feed_uri.set(Some(feed_uri.clone()));
                    match fetch_feed(&feed_uri, None).await {
                        Ok(resp) => {
                            posts.set(resp.feed);
                            cursor.set(resp.cursor);
                        }
                        Err(e) => error.set(Some(e)),
                    }
                }
                Err(e) => error.set(Some(e)),
            }
            loading.set(false);
        });
    });

    use_effect(use_reactive((&handle, &rkey), move |(handle, rkey)| {
        feed_input.set(format!("https://bsky.app/profile/{handle}/feed/{rkey}"));
        load_feed((handle.clone(), rkey.clone()));
    }));

    use_effect(use_reactive((&handle, &rkey), move |(handle, rkey)| {
        spawn(async move {
            // is_saved would need to come from a storage callback
            // For now, default to false
            is_saved.set(false);
        });
    }));

    let toggle_saved = {
        let handle = handle.clone();
        let rkey = rkey.clone();
        move |_| {
            let handle = handle.clone();
            let rkey = rkey.clone();
            spawn(async move {
                is_saved.set(!is_saved());
            });
        }
    };

    let load_more = move |_| {
        let (Some(feed_uri), Some(cur)) = (current_feed_uri(), cursor()) else {
            return;
        };
        loading_more.set(true);
        spawn(async move {
            match fetch_feed(&feed_uri, Some(cur)).await {
                Ok(resp) => {
                    posts.write().extend(resp.feed);
                    cursor.set(resp.cursor);
                }
                Err(e) => error.set(Some(e)),
            }
            loading_more.set(false);
        });
    };

    let go_to_pasted_url = move |_| {
        let Some((h, r)) = parse_bsky_feed_url(&feed_input()) else {
            error.set(Some(
                "That doesn't look like a bsky.app feed link. Expected something like https://bsky.app/profile/<handle>/feed/<id>".to_string(),
            ));
            return;
        };
        nav.push(format!("/public-bsky-feed/{h}/{r}"));
    };

    rsx! {
        div { class: "max-w-2xl mx-auto px-4 py-8",
            div { class: "flex items-center justify-between mb-4 gap-3",
                h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100",
                    "Public Feed"
                }
                div { class: "flex items-center gap-3 flex-shrink-0",
                    Link {
                        to: "/public-bsky-feeds",
                        class: "text-xs text-purple-600 dark:text-purple-400 hover:underline whitespace-nowrap",
                        "Saved feeds"
                    }
                    button {
                        r#type: "button",
                        class: "text-xs px-3 py-1.5 rounded-lg border border-gray-300 dark:border-gray-700 text-gray-700 dark:text-gray-300 hover:border-purple-400 dark:hover:border-purple-600 transition-colors whitespace-nowrap",
                        onclick: toggle_saved,
                        if is_saved() {
                            "★ Saved"
                        } else {
                            "☆ Save feed"
                        }
                    }
                }
            }

            div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-4 mb-6",
                div { class: "flex gap-2",
                    input {
                        class: "flex-1 bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                        r#type: "text",
                        value: "{feed_input}",
                        oninput: move |e| feed_input.set(e.value()),
                    }
                    button {
                        class: "bg-purple-600 hover:bg-purple-500 disabled:opacity-50 text-white rounded-lg px-4 py-2 text-sm font-medium transition-colors flex-shrink-0",
                        disabled: loading(),
                        onclick: go_to_pasted_url,
                        if loading() {
                            "Loading..."
                        } else {
                            "Load feed"
                        }
                    }
                }
                p { class: "text-xs text-gray-500 dark:text-gray-500 mt-2",
                    "Paste any bsky.app feed link, e.g. https://bsky.app/profile/<handle>/feed/<id>"
                }
            }

            if let Some(err) = error() {
                div { class: "mb-4 text-sm text-red-700 dark:text-red-300 bg-red-50 dark:bg-red-950 border border-red-200 dark:border-red-900 rounded-lg p-3",
                    "{err}"
                }
            }

            if loading() && posts().is_empty() {
                p { class: "text-sm text-gray-500 dark:text-gray-500", "Loading feed..." }
            }

            div { class: "space-y-3 pb-4",
                for item in posts() {
                    BskyPostCard { key: "{item.post.uri}", item: item.clone() }
                }
            }

            if !posts().is_empty() && cursor().is_some() {
                div { class: "flex justify-center pb-8",
                    button {
                        class: "text-sm text-purple-600 dark:text-purple-400 hover:text-purple-500 disabled:opacity-50",
                        disabled: loading_more(),
                        onclick: load_more,
                        if loading_more() {
                            "Loading..."
                        } else {
                            "Load more"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn TextSegmentView(segment: TextSegment) -> Element {
    match segment {
        TextSegment::Text(t) => rsx! {
            span { "{t}" }
        },
        TextSegment::Link { url, display } => rsx! {
            a {
                href: "{url}",
                target: "_blank",
                rel: "noopener noreferrer",
                class: "text-purple-600 dark:text-purple-400 hover:underline",
                "{display}"
            }
        },
    }
}

/// `/public-bsky-feeds` — a directory of saved feed links.
#[component]
pub fn PublicBskyFeedList() -> Element {
    let mut feeds: Signal<Vec<SavedFeed>> = use_signal(Vec::new);
    let mut loaded = use_signal(|| false);
    let mut new_url = use_signal(String::new);
    let mut new_label = use_signal(String::new);
    let mut error = use_signal(|| Option::<String>::None);

    use_effect(move || {
        // Load from storage callback would go here
        feeds.set(default_feeds());
        loaded.set(true);
    });

    let add_feed = move |_| {
        let Some((handle, rkey)) = parse_bsky_feed_url(&new_url()) else {
            error.set(Some(
                "That doesn't look like a bsky.app feed link. Expected something like https://bsky.app/profile/<handle>/feed/<id>".to_string(),
            ));
            return;
        };
        error.set(None);
        let label = {
            let l = new_label().trim().to_string();
            (!l.is_empty()).then_some(l)
        };
        let mut next = feeds();
        next.retain(|f| !(f.handle == handle && f.rkey == rkey));
        next.push(SavedFeed {
            handle,
            rkey,
            label,
        });
        feeds.set(next.clone());
        new_url.set(String::new());
        new_label.set(String::new());
    };

    let restore_defaults = move |_| {
        let mut next = feeds();
        for d in default_feeds() {
            if !next
                .iter()
                .any(|f| f.handle == d.handle && f.rkey == d.rkey)
            {
                next.push(d);
            }
        }
        feeds.set(next.clone());
    };

    let feed_list = feeds();
    let total = feed_list.len();
    let missing_defaults = default_feeds().iter().any(|d| {
        !feed_list
            .iter()
            .any(|f| f.handle == d.handle && f.rkey == d.rkey)
    });

    rsx! {
        div { class: "max-w-2xl mx-auto px-4 py-8",
            div { class: "flex items-center justify-between mb-4 gap-3",
                h1 { class: "text-xl font-semibold text-gray-900 dark:text-gray-100",
                    "Saved Bluesky Feeds"
                }
                if missing_defaults {
                    button {
                        r#type: "button",
                        class: "text-xs px-3 py-1.5 rounded-lg border border-gray-300 dark:border-gray-700 text-gray-700 dark:text-gray-300 hover:border-purple-400 dark:hover:border-purple-600 transition-colors flex-shrink-0 whitespace-nowrap",
                        onclick: restore_defaults,
                        "↺ Load default feeds"
                    }
                }
            }
            p { class: "text-sm text-gray-500 dark:text-gray-500 mb-6",
                "Bookmark bsky.app feed links here so you can jump back into them without hunting for the URL again. Use ▲/▼ to reorder, or remove anything — including the starter feeds — with ✕."
            }

            div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-4 mb-6",
                div { class: "flex flex-col sm:flex-row gap-2",
                    input {
                        class: "flex-1 bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                        r#type: "text",
                        placeholder: "https://bsky.app/profile/<handle>/feed/<id>",
                        value: "{new_url}",
                        oninput: move |e| new_url.set(e.value()),
                    }
                    input {
                        class: "sm:w-40 bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                        r#type: "text",
                        placeholder: "Label (optional)",
                        value: "{new_label}",
                        oninput: move |e| new_label.set(e.value()),
                    }
                    button {
                        class: "bg-purple-600 hover:bg-purple-500 text-white rounded-lg px-4 py-2 text-sm font-medium transition-colors flex-shrink-0",
                        onclick: add_feed,
                        "Add feed"
                    }
                }
                if let Some(err) = error() {
                    p { class: "text-xs text-red-600 dark:text-red-400 mt-2", "{err}" }
                }
            }

            if loaded() && feed_list.is_empty() {
                div { class: "text-center py-8",
                    p { class: "text-sm text-gray-500 dark:text-gray-500 mb-3", "No feeds saved yet." }
                    button {
                        r#type: "button",
                        class: "text-sm px-4 py-2 rounded-lg border border-gray-300 dark:border-gray-700 text-gray-700 dark:text-gray-300 hover:border-purple-400 dark:hover:border-purple-600 transition-colors",
                        onclick: restore_defaults,
                        "↺ Load default feeds"
                    }
                }
            }

            div { class: "space-y-2",
                for (idx, feed) in feed_list.into_iter().enumerate() {
                    FeedListRow {
                        key: "{feed.handle}-{feed.rkey}",
                        feed: feed.clone(),
                        is_first: idx == 0,
                        is_last: idx + 1 == total,
                        on_move_up: move |_| {
                            let mut next = feeds();
                            if idx == 0 || idx >= next.len() {
                                return;
                            }
                            next.swap(idx, idx - 1);
                            feeds.set(next.clone());
                        },
                        on_move_down: move |_| {
                            let mut next = feeds();
                            if idx + 1 >= next.len() {
                                return;
                            }
                            next.swap(idx, idx + 1);
                            feeds.set(next.clone());
                        },
                        on_remove: {
                            let handle = feed.handle.clone();
                            let rkey = feed.rkey.clone();
                            move |_| {
                                let mut next = feeds();
                                next.retain(|f| !(f.handle == handle && f.rkey == rkey));
                                feeds.set(next.clone());
                            }
                        },
                        on_relabel: {
                            let handle = feed.handle.clone();
                            let rkey = feed.rkey.clone();
                            move |new_label: String| {
                                let trimmed = new_label.trim().to_string();
                                let mut next = feeds();
                                if let Some(f) = next
                                    .iter_mut()
                                    .find(|f| f.handle == handle && f.rkey == rkey)
                                {
                                    f.label = (!trimmed.is_empty()).then_some(trimmed);
                                }
                                feeds.set(next.clone());
                            }
                        },
                    }
                }
            }
        }
    }
}

#[component]
fn FeedListRow(
    feed: SavedFeed,
    is_first: bool,
    is_last: bool,
    on_move_up: EventHandler<()>,
    on_move_down: EventHandler<()>,
    on_remove: EventHandler<()>,
    on_relabel: EventHandler<String>,
) -> Element {
    let title = feed
        .label
        .clone()
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| format!("@{}", feed.handle));

    let mut editing = use_signal(|| false);
    let mut draft = use_signal(|| feed.label.clone().unwrap_or_default());

    let start_edit = move |_| {
        draft.set(feed.label.clone().unwrap_or_default());
        editing.set(true);
    };

    rsx! {
        div { class: "flex items-center gap-2 bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-xl px-3 py-3",
            div { class: "flex flex-col gap-0.5 flex-shrink-0",
                button {
                    r#type: "button",
                    title: "Move up",
                    disabled: is_first,
                    class: "text-gray-400 dark:text-gray-500 hover:text-purple-600 dark:hover:text-purple-400 disabled:opacity-30 disabled:hover:text-gray-400 text-xs leading-none px-1 py-0.5",
                    onclick: move |_| on_move_up.call(()),
                    "▲"
                }
                button {
                    r#type: "button",
                    title: "Move down",
                    disabled: is_last,
                    class: "text-gray-400 dark:text-gray-500 hover:text-purple-600 dark:hover:text-purple-400 disabled:opacity-30 disabled:hover:text-gray-400 text-xs leading-none px-1 py-0.5",
                    onclick: move |_| on_move_down.call(()),
                    "▼"
                }
            }

            if editing() {
                div { class: "flex-1 min-w-0 flex items-center gap-2",
                    input {
                        class: "flex-1 min-w-0 bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-2 py-1.5 text-sm focus:outline-none focus:ring-2 focus:ring-purple-600",
                        r#type: "text",
                        placeholder: "@{feed.handle}",
                        value: "{draft}",
                        autofocus: true,
                        oninput: move |e| draft.set(e.value()),
                        onkeydown: move |e| {
                            match e.key() {
                                Key::Enter => {
                                    on_relabel.call(draft());
                                    editing.set(false);
                                }
                                Key::Escape => editing.set(false),
                                _ => {}
                            }
                        },
                    }
                    button {
                        r#type: "button",
                        title: "Save name",
                        class: "text-xs px-2 py-1.5 rounded-lg bg-purple-600 hover:bg-purple-500 text-white flex-shrink-0",
                        onclick: move |_| {
                            on_relabel.call(draft());
                            editing.set(false);
                        },
                        "Save"
                    }
                    button {
                        r#type: "button",
                        title: "Cancel",
                        class: "text-xs px-2 py-1.5 rounded-lg border border-gray-300 dark:border-gray-700 text-gray-600 dark:text-gray-400 flex-shrink-0",
                        onclick: move |_| editing.set(false),
                        "Cancel"
                    }
                }
            } else {
                Link {
                    to: format!("/public-bsky-feed/{}/{}", feed.handle, feed.rkey),
                    class: "flex-1 min-w-0",
                    p { class: "text-sm font-medium text-gray-900 dark:text-gray-100 truncate",
                        "{title}"
                    }
                    p { class: "text-xs text-gray-500 dark:text-gray-500 truncate",
                        "@{feed.handle} · {feed.rkey}"
                    }
                }
                button {
                    r#type: "button",
                    title: "Rename",
                    class: "text-gray-400 dark:text-gray-500 hover:text-purple-600 dark:hover:text-purple-400 flex-shrink-0 text-sm px-1",
                    onclick: start_edit,
                    "✎"
                }
                button {
                    r#type: "button",
                    title: "Remove",
                    class: "text-gray-400 dark:text-gray-500 hover:text-red-600 dark:hover:text-red-400 flex-shrink-0 text-sm px-1",
                    onclick: move |_| on_remove.call(()),
                    "✕"
                }
            }
        }
    }
}

#[component]
fn BskyPostCard(item: FeedItem) -> Element {
    let post = &item.post;
    let display_name = post
        .author
        .display_name
        .clone()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| post.author.handle.clone());
    let initial = display_name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    let images = embed_images(&post.embed);
    let video = embed_video(&post.embed);
    let external = embed_external(&post.embed);
    let reposted_by = repost_by(&item.reason);
    let permalink = bsky_permalink(&post.author.handle, &post.uri);

    let mut playing = use_signal(|| false);
    let mut full_image: Signal<Option<String>> = use_signal(|| None);

    let video_id: Option<String> = video.as_ref().map(|_| {
        let raw: String = post
            .uri
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect();
        format!("bsky-video-{raw}")
    });

    rsx! {
        div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-xl p-4",

            if let Some(name) = reposted_by {
                p { class: "text-xs text-gray-500 dark:text-gray-500 mb-2", "🔁 Reposted by {name}" }
            }

            div { class: "flex items-center gap-3 mb-2",
                a {
                    href: "https://bsky.app/profile/{post.author.handle}",
                    target: "_blank",
                    rel: "noopener noreferrer",
                    class: "flex items-center gap-3 min-w-0 hover:opacity-80 transition-opacity",
                    if let Some(url) = post.author.avatar.clone() {
                        img {
                            class: "w-9 h-9 rounded-full object-cover flex-shrink-0",
                            src: "{url}",
                        }
                    } else {
                        div { class: "w-9 h-9 rounded-full bg-purple-600 text-white flex items-center justify-center text-sm font-semibold flex-shrink-0",
                            "{initial}"
                        }
                    }
                    div { class: "min-w-0",
                        p { class: "text-sm font-medium text-gray-900 dark:text-gray-100 truncate",
                            "{display_name}"
                        }
                        p { class: "text-xs text-gray-500 dark:text-gray-500 truncate",
                            "@{post.author.handle}"
                        }
                    }
                }
                a {
                    href: "{permalink}",
                    target: "_blank",
                    rel: "noopener noreferrer",
                    class: "ml-auto text-xs text-gray-400 dark:text-gray-500 hover:text-purple-600 dark:hover:text-purple-400 hover:underline flex-shrink-0 whitespace-nowrap",
                    "{format_time(&post.indexed_at)}"
                }
            }

            div { class: "text-sm text-gray-900 dark:text-gray-100 whitespace-pre-wrap break-words mb-3",
                for (idx, seg) in parse_text_with_links(&post.record.text, &post.record.facets)
                    .into_iter()
                    .enumerate()
                {
                    TextSegmentView { key: "{idx}", segment: seg }
                }
            }

            if !images.is_empty() {
                div { class: if images.len() == 1 { "mb-3" } else { "grid grid-cols-2 gap-1.5 mb-3" },
                    for img in images.iter() {
                        button {
                            r#type: "button",
                            class: "block w-full focus:outline-none",
                            onclick: {
                                let fullsize = img.fullsize.clone();
                                move |_| full_image.set(Some(fullsize.clone()))
                            },
                            img {
                                class: "rounded-lg w-full object-cover max-h-96 cursor-pointer hover:opacity-90 transition-opacity",
                                src: "{img.thumb}",
                                alt: img.alt.clone().unwrap_or_default(),
                            }
                        }
                    }
                }
            }

            if let Some(url) = full_image() {
                div {
                    class: "fixed inset-0 z-50 bg-black/80 flex items-center justify-center p-4",
                    onclick: move |_| full_image.set(None),

                    img {
                        class: "max-w-[90vw] max-h-[90vh] object-contain rounded-lg shadow-2xl",
                        src: "{url}",
                        onclick: move |e| e.stop_propagation(),
                    }

                    button {
                        r#type: "button",
                        class: "absolute top-4 right-4 w-10 h-10 rounded-full bg-black/60 hover:bg-black/90 text-white text-lg flex items-center justify-center transition-colors z-10",
                        onclick: move |e| {
                            e.stop_propagation();
                            full_image.set(None);
                        },
                        "✕"
                    }
                }
            }

            if let Some(v) = video.clone() {
                div { class: "mb-3",
                    if playing() {
                        div { class: "relative rounded-lg overflow-hidden border border-gray-200 dark:border-gray-800 bg-black",
                            video {
                                id: "{video_id.clone().unwrap_or_default()}",
                                src: "{v.playlist}",
                                controls: true,
                                autoplay: true,
                                playsinline: true,
                                "aria-label": v.alt.clone().unwrap_or_default(),
                                class: "w-full max-h-[32rem]",
                            }
                            button {
                                r#type: "button",
                                title: "Stop video",
                                class: "absolute top-2 right-2 w-8 h-8 rounded-full bg-black/70 hover:bg-black/90 text-white flex items-center justify-center text-sm transition-colors",
                                onclick: move |_| playing.set(false),
                                "✕"
                            }
                        }
                    } else {
                        button {
                            r#type: "button",
                            class: "relative block w-full aspect-video rounded-lg overflow-hidden border border-gray-200 dark:border-gray-800 group bg-gray-900",
                            onclick: move |_| playing.set(true),
                            if let Some(thumb) = v.thumbnail.clone() {
                                img {
                                    src: "{thumb}",
                                    class: "w-full h-full object-cover",
                                    loading: "lazy",
                                }
                            } else {
                                div { class: "w-full h-full flex items-center justify-center text-gray-500 text-3xl",
                                    "🎬"
                                }
                            }
                        }
                    }
                }
            }

            if let Some(ext) = external.clone() {
                a {
                    href: "{ext.uri}",
                    target: "_blank",
                    rel: "noopener noreferrer",
                    class: "block rounded-lg overflow-hidden border border-gray-200 dark:border-gray-800 hover:border-purple-300 dark:hover:border-purple-800 transition-colors mb-3",
                    if let Some(thumb) = ext.thumb.clone() {
                        img {
                            src: "{thumb}",
                            class: "w-full max-h-64 object-cover",
                            loading: "lazy",
                        }
                    }
                    div { class: "p-2.5 bg-gray-50 dark:bg-gray-800/50",
                        if !ext.title.is_empty() {
                            p { class: "text-xs font-medium text-gray-700 dark:text-gray-300",
                                "{ext.title}"
                            }
                        }
                        if !ext.description.is_empty() {
                            p { class: "text-xs text-gray-500 dark:text-gray-500 line-clamp-2 mt-0.5",
                                "{ext.description}"
                            }
                        }
                        p { class: "text-xs text-gray-400 dark:text-gray-500 break-all mt-1",
                            "{ext.uri}"
                        }
                    }
                }
            }

            div { class: "flex items-center gap-5 text-gray-500 dark:text-gray-500 border-t border-gray-100 dark:border-gray-800 pt-2.5 text-xs",
                span { "💬 {post.reply_count}" }
                span { "🔁 {post.repost_count}" }
                span { "🤍 {post.like_count}" }
            }
        }
    }
}

fn default_feeds() -> Vec<SavedFeed> {
    DEFAULT_FEEDS
        .iter()
        .map(|(handle, rkey, label)| SavedFeed {
            handle: handle.to_string(),
            rkey: rkey.to_string(),
            label: Some(label.to_string()),
        })
        .collect()
}
