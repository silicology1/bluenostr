#![allow(non_snake_case)]

use dioxus::prelude::*;

/// Open Graph data pulled from a linked page's `<head>`, used to build a
/// generic link-preview card (image + title) for URLs that aren't a
/// direct image/video and aren't from a platform we embed natively.
#[derive(Clone, PartialEq, Debug)]
pub struct LinkPreviewData {
    pub og_image: Option<String>,
    pub og_title: Option<String>,
}

/// Strips common trailing punctuation ("...check this out: https://x.com!")
/// and returns the URL if the token is one.
pub fn clean_url_token(word: &str) -> Option<String> {
    let trimmed = word.trim_matches(|c: char| {
        matches!(
            c,
            '.' | ',' | ')' | '(' | '!' | '?' | ';' | ':' | '"' | '\''
        )
    });
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Some(trimmed.to_string())
    } else {
        None
    }
}

/// First URL found anywhere in a note's content, used to decide whether to
/// show a preview card below the text.
pub fn extract_first_url(text: &str) -> Option<String> {
    text.split_whitespace().find_map(clean_url_token)
}

const IMAGE_EXTENSIONS: &[&str] = &[
    ".jpg", ".jpeg", ".png", ".gif", ".webp", ".svg", ".bmp", ".avif",
];
const VIDEO_EXTENSIONS: &[&str] = &[".mp4", ".webm", ".mov", ".m4v", ".ogv"];

pub fn is_image_url(url: &str) -> bool {
    let path = url.split('?').next().unwrap_or(url).to_lowercase();
    IMAGE_EXTENSIONS.iter().any(|ext| path.ends_with(ext))
}

/// True for direct video files *or* anything we know how to embed
/// (YouTube / Vimeo / Odysee watch pages).
pub fn is_video_url(url: &str) -> bool {
    let path = url.split('?').next().unwrap_or(url).to_lowercase();
    VIDEO_EXTENSIONS.iter().any(|ext| path.ends_with(ext))
        || youtube_embed_url(url).is_some()
        || vimeo_embed_url(url).is_some()
        || odysee_embed_url(url).is_some()
}

/// Converts a `youtube.com/watch?v=` or `youtu.be/` link into an embeddable
/// `youtube.com/embed/<id>` URL.
pub fn youtube_embed_url(url: &str) -> Option<String> {
    let id = youtube_video_id(url)?;
    Some(format!("https://www.youtube.com/embed/{id}"))
}

/// YouTube's video ID, when the URL is a YouTube link — used both for the
/// embed URL and to build a thumbnail URL so we have something to show
/// before the user clicks play.
pub fn youtube_video_id(url: &str) -> Option<String> {
    let lower = url.to_lowercase();
    if lower.contains("youtube.com/watch") {
        Some(url.split("v=").nth(1)?.split('&').next()?.to_string())
    } else if lower.contains("youtu.be/") {
        Some(
            url.split("youtu.be/")
                .nth(1)?
                .split(['?', '&'])
                .next()?
                .to_string(),
        )
    } else {
        None
    }
}

pub fn vimeo_embed_url(url: &str) -> Option<String> {
    let lower = url.to_lowercase();
    if lower.contains("vimeo.com/") {
        let id = url
            .split("vimeo.com/")
            .nth(1)?
            .split(['?', '&', '/'])
            .next()?;
        if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
            return Some(format!("https://player.vimeo.com/video/{id}"));
        }
    }
    None
}

/// Converts an odysee.com (or lbry.tv, same platform) watch URL into its
/// embeddable form. Odysee URLs look like
/// `odysee.com/@channel:2/claim-name:7` — everything after the domain is
/// the claim path, so we swap in `/$/embed/`.
///
/// Query params like `?view=shorts` are deliberately dropped: that mode
/// renders Odysee's vertical, swipe-driven shorts UI, which comes out
/// blank/audio-only when squeezed into a normal 16:9 embed box. Stripping
/// it forces the standard embed player instead.
pub fn odysee_embed_url(url: &str) -> Option<String> {
    let lower = url.to_lowercase();
    let marker = if lower.contains("odysee.com/") {
        "odysee.com/"
    } else if lower.contains("lbry.tv/") {
        "lbry.tv/"
    } else {
        return None;
    };
    let host = marker.trim_end_matches('/');
    let claim_path = url.split(marker).nth(1)?;
    let claim_path = claim_path.trim_start_matches('/');
    let claim_path = claim_path.split('?').next().unwrap_or(claim_path);
    if claim_path.is_empty() || claim_path.starts_with('$') {
        return None; // already an embed link, or nothing to embed
    }
    Some(format!("https://{host}/$/embed/{claim_path}"))
}

/// Fetches a page and pulls `og:image` / `og:title` out of the HTML head
/// with plain string scanning (no HTML parser dependency needed).
///
/// NOTE: in a browser/WASM build this is subject to the *target site's*
/// CORS policy. Most sites (Odysee included) don't send CORS headers on
/// their HTML pages, so this will silently return `None` there and
/// callers fall back to a plain placeholder — it works reliably from a
/// native (desktop) build, or if routed through a CORS-enabling proxy you
/// control.
pub async fn fetch_link_preview(url: &str) -> Option<LinkPreviewData> {
    let resp = reqwest::get(url).await.ok()?;
    let body = resp.text().await.ok()?;
    // og: tags live in <head> — no need to scan the whole page.
    let head = &body[..body.len().min(100_000)];

    let og_image = extract_meta_content(head, "og:image");
    let og_title = extract_meta_content(head, "og:title");

    if og_image.is_none() && og_title.is_none() {
        None
    } else {
        Some(LinkPreviewData { og_image, og_title })
    }
}

fn extract_meta_content(html: &str, property: &str) -> Option<String> {
    let needle = format!("property=\"{property}\"");
    let alt_needle = format!("property='{property}'");
    let idx = html.find(&needle).or_else(|| html.find(&alt_needle))?;
    let tag_start = html[..idx].rfind('<')?;
    let tag_end = idx + html[idx..].find('>')?;
    let tag = &html[tag_start..tag_end];

    let content_idx = tag.find("content=\"").or_else(|| tag.find("content='"))?;
    let quote = tag.as_bytes()[content_idx + 8] as char;
    let rest = &tag[content_idx + 9..];
    let end = rest.find(quote)?;
    Some(html_unescape(&rest[..end]))
}

fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Which platform an embeddable-video URL belongs to — used to pick a
/// sensible placeholder icon/label when we have no thumbnail image.
#[derive(Clone, Copy, PartialEq)]
enum VideoPlatform {
    YouTube,
    Vimeo,
    Odysee,
    Direct,
}

/// Renders a preview for a URL found in a note:
/// - a direct image, shown inline
/// - a YouTube / Vimeo / Odysee (LBRY) video: shown as a thumbnail with a
///   play button, and only turned into a live embedded iframe once the
///   user clicks it — nothing here autoplays. While playing, a close (✕)
///   button lets the user stop it, since not every embedded player's own
///   controls are guaranteed to be visible/usable at our box size.
/// - a direct video file (.mp4 etc.): same click-to-play treatment, via a
///   plain `<video>` tag with native controls
/// - anything else: a generic link card using the page's OG image/title
///   once fetched, falling back to a plain link if that fetch fails
///   (e.g. blocked by the target site's CORS policy)
#[component]
pub fn LinkPreview(url: String) -> Element {
    let is_img = is_image_url(&url);
    let yt = youtube_embed_url(&url);
    let vm = vimeo_embed_url(&url);
    let od = odysee_embed_url(&url);
    let is_embeddable_video = yt.is_some() || vm.is_some() || od.is_some();
    let is_direct_video = !is_embeddable_video && is_video_url(&url);
    let needs_fetch = !is_img && !is_embeddable_video && !is_direct_video;

    let platform = if yt.is_some() {
        VideoPlatform::YouTube
    } else if vm.is_some() {
        VideoPlatform::Vimeo
    } else if od.is_some() {
        VideoPlatform::Odysee
    } else {
        VideoPlatform::Direct
    };

    // Only ever set to true by an explicit click — nothing here autoplays.
    // Setting it back to false unmounts the iframe/video, which is also
    // our "pause" — it stops playback outright rather than relying on the
    // embedded player's own (possibly hidden) controls.
    let mut playing = use_signal(|| false);

    let preview = use_resource({
        let url = url.clone();
        move || {
            let url = url.clone();
            async move {
                if needs_fetch || is_embeddable_video {
                    // For embeddable video we still fetch OG data, purely
                    // to get a thumbnail (Vimeo/Odysee og:image) to show
                    // pre-click. YouTube gets a thumbnail for free below
                    // without needing this fetch.
                    fetch_link_preview(&url).await
                } else {
                    None
                }
            }
        }
    });

    let thumbnail = yt
        .is_some()
        .then(|| youtube_video_id(&url))
        .flatten()
        .map(|id| format!("https://img.youtube.com/vi/{id}/hqdefault.jpg"))
        .or_else(|| preview.read().clone().flatten().and_then(|p| p.og_image));

    let embed_src = yt.clone().or_else(|| vm.clone()).or_else(|| od.clone());

    let platform_label = match platform {
        VideoPlatform::YouTube => "YouTube",
        VideoPlatform::Vimeo => "Vimeo",
        VideoPlatform::Odysee => "Odysee",
        VideoPlatform::Direct => "Video",
    };

    rsx! {
        div {
            class: "mb-3",
            // Previews live inside a clickable NoteCard — don't let taps
            // here also navigate to the note's thread.
            onclick: move |evt: MouseEvent| evt.stop_propagation(),

            if is_img {
                a {
                    href: "{url}",
                    target: "_blank",
                    rel: "noopener noreferrer",
                    class: "block rounded-lg overflow-hidden border border-gray-200 dark:border-gray-800",
                    img {
                        src: "{url}",
                        class: "w-full max-h-96 object-cover",
                        loading: "lazy",
                    }
                }
            } else if is_embeddable_video {
                if playing() {
                    div { class: "relative rounded-lg overflow-hidden border border-gray-200 dark:border-gray-800",
                        iframe {
                            src: "{embed_src.clone().unwrap_or_default()}",
                            class: "w-full aspect-video",
                            allow: "accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture",
                            allowfullscreen: true,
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
                        if let Some(thumb) = thumbnail.clone() {
                            img {
                                src: "{thumb}",
                                class: "w-full h-full object-cover",
                                loading: "lazy",
                            }
                        } else {
                            div { class: "w-full h-full flex flex-col items-center justify-center gap-2 text-gray-500",
                                span { class: "text-3xl", "🎬" }
                                span { class: "text-xs uppercase tracking-wide", "{platform_label}" }
                            }
                        }
                        div { class: "absolute inset-0 flex items-center justify-center bg-black/20 group-hover:bg-black/30 transition-colors",
                            div { class: "w-14 h-14 rounded-full bg-white/90 flex items-center justify-center shadow-lg",
                                span { class: "text-2xl text-purple-700 ml-1", "▶" }
                            }
                        }
                    }
                }
            } else if is_direct_video {
                if playing() {
                    div { class: "relative",
                        video {
                            src: "{url}",
                            controls: true,
                            autoplay: true,
                            class: "w-full max-h-96 rounded-lg border border-gray-200 dark:border-gray-800",
                        }
                        button {
                            r#type: "button",
                            title: "Close video",
                            class: "absolute top-2 right-2 w-8 h-8 rounded-full bg-black/70 hover:bg-black/90 text-white flex items-center justify-center text-sm transition-colors",
                            onclick: move |_| playing.set(false),
                            "✕"
                        }
                    }
                } else {
                    button {
                        r#type: "button",
                        class: "relative block w-full rounded-lg overflow-hidden border border-gray-200 dark:border-gray-800 group",
                        onclick: move |_| playing.set(true),
                        video {
                            src: "{url}",
                            class: "w-full max-h-96 object-cover pointer-events-none",
                            preload: "metadata",
                        }
                        div { class: "absolute inset-0 flex items-center justify-center bg-black/20 group-hover:bg-black/30 transition-colors",
                            div { class: "w-14 h-14 rounded-full bg-white/90 flex items-center justify-center shadow-lg",
                                span { class: "text-2xl text-purple-700 ml-1", "▶" }
                            }
                        }
                    }
                }
            } else {
                match &*preview.read() {
                    Some(Some(p)) => rsx! {
                        a {
                            href: "{url}",
                            target: "_blank",
                            rel: "noopener noreferrer",
                            class: "block rounded-lg overflow-hidden border border-gray-200 dark:border-gray-800 hover:border-purple-300 dark:hover:border-purple-800 transition-colors",
                            if let Some(img_url) = p.og_image.clone() {
                                img {
                                    src: "{img_url}",
                                    class: "w-full max-h-64 object-cover",
                                    loading: "lazy",
                                }
                            }
                            div { class: "p-2.5 bg-gray-50 dark:bg-gray-800/50",
                                if let Some(title) = p.og_title.clone() {
                                    p { class: "text-xs font-medium text-gray-700 dark:text-gray-300 truncate",
                                        "{title}"
                                    }
                                }
                                p { class: "text-xs text-gray-400 dark:text-gray-500 truncate", "{url}" }
                            }
                        }
                    },
                    _ => rsx! {
                        a {
                            href: "{url}",
                            target: "_blank",
                            rel: "noopener noreferrer",
                            class: "text-xs text-purple-600 dark:text-purple-400 hover:underline break-all",
                            "{url}"
                        }
                    },
                }
            }
        }
    }
}
