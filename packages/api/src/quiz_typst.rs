//! Typst-encoded quiz articles.
//!
//! Same TOML schema as [`crate::quiz`], but with
//! `[article].encoding_type = "typst"` and Typst markup instead of Markdown
//! in `short_notes`, `content` (section body), `study_short_notes`,
//! questions, options, introductions, explanations and expected answers.
//!
//! Rendering uses [`typst`] 0.15.1 and [`typst_html`] 0.15.1: each authored
//! fragment is compiled as Typst and exported to HTML, then sanitized before
//! it reaches the page. Typst math is exported as MathML.

use std::time::Duration;

use nostr_sdk::prelude::*;

use crate::quiz::{
    dedupe_latest_by_slug, parse_quiz_toml_with_encoding, QuizArticle, QuizSummary,
    ARTICLE_KIND, QUIZ_TOML_KIND,
};
use crate::typst_engine::compile_typst_to_html;
use crate::Session;

/// The value of `[article].encoding_type` required by this module.
pub const TYPST_ENCODING: &str = "typst";

/// Whether study-notes PDF export is available on this platform.
pub const STUDY_NOTES_PDF_SUPPORTED: bool = cfg!(not(target_arch = "wasm32"));

/// Parses and strictly validates a Typst quiz TOML document.
pub fn parse_typst_quiz_toml(text: &str) -> Result<QuizArticle, String> {
    parse_quiz_toml_with_encoding(text, Some(TYPST_ENCODING))
}

/// Renders a Typst fragment to sanitized HTML.
///
/// The compile result is a full HTML document; only its `<body>` content is
/// kept so it can be embedded in a page. The output is passed through
/// `ammonia` (with MathML tags allowed) before reaching
/// `dangerously_set_inner_html`. Compile errors become a visible, escaped
/// message instead of raw HTML.
pub fn render_typst(source: &str) -> String {
    let escaped = || format!("<p class=\"typst-error\">{}</p>", escape_html(source));
    let html = match compile_typst_to_html(source) {
        Ok(html) => extract_body(&html),
        Err(_) => return sanitize_html(&escaped()),
    };
    sanitize_html(&html)
}

/// Extracts the inner HTML of the `<body>` element from a full document.
fn extract_body(html: &str) -> String {
    let Some(body_start) = html.find("<body") else {
        return html.to_string();
    };
    let Some(tag_end) = html[body_start..].find('>').map(|i| body_start + i + 1) else {
        return html.to_string();
    };
    let Some(body_end) = html.rfind("</body>") else {
        return html[tag_end..].to_string();
    };
    if tag_end >= body_end {
        return String::new();
    }
    html[tag_end..body_end].to_string()
}

/// Sanitizes HTML, preserving Typst's tags and MathML math output.
fn sanitize_html(html: &str) -> String {
    let mut cleaner = ammonia::Builder::new();
    cleaner
        .add_generic_attribute_prefixes(&["data-", "aria-"])
        .add_tags(&[
            "math", "mrow", "mi", "mn", "mo", "mfrac", "msup", "msub", "msubsup",
            "msqrt", "mroot", "mtable", "mtr", "mtd", "mtext", "mspace", "mpadded",
            "mstyle", "mover", "munder", "munderover", "semantics", "annotation",
            "annotation-xml", "svg", "g", "path", "rect", "line", "polyline",
            "polygon", "circle", "ellipse", "use", "defs", "symbol", "text",
        ])
        .add_tag_attributes("annotation", &["encoding"])
        .add_tag_attributes("math", &["display", "xmlns"])
        .add_tag_attributes("svg", &["viewbox", "width", "height", "xmlns"])
        .add_tag_attributes("path", &["d", "fill", "stroke", "stroke-width", "transform"])
        .add_tag_attributes("use", &["href", "xlink:href"])
        .add_tag_attributes("g", &["transform", "fill", "stroke", "stroke-width"])
        .add_tag_attributes("rect", &["x", "y", "width", "height", "fill", "rx", "ry"])
        .add_tag_attributes("text", &["x", "y", "font-size", "text-anchor", "fill"])
        .add_tag_attributes("line", &["x1", "y1", "x2", "y2", "stroke", "stroke-width"])
        .add_tag_attributes("polyline", &["points", "fill", "stroke"])
        .add_tag_attributes("symbol", &["viewbox", "id", "overflow"])
        .add_tag_attributes("defs", &["none"]);
    cleaner.clean(html).to_string()
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Combined Typst source for the study-notes page/PDF: each section's study
/// notes (`study_short_notes`, or the body when `study_short_notes_copy =
/// true`) under a Typst heading with the section title.
pub fn study_short_notes_typst(article: &QuizArticle) -> String {
    let mut out = String::new();
    for section in &article.sections {
        let Some(notes) = section.study_notes() else {
            continue;
        };
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        let title = section.title.trim();
        if !title.is_empty() {
            out.push_str("= ");
            out.push_str(title);
            out.push_str("\n\n");
        }
        out.push_str(notes);
    }
    out
}

impl QuizArticle {
    /// Render the study short notes to PDF bytes directly from Typst.
    pub fn study_short_notes_typst_pdf(&self) -> Result<Vec<u8>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = self;
            return Err("PDF export is not available on web.".into());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let notes = study_short_notes_typst(self);
            if notes.trim().is_empty() {
                return Err("This article has no study notes to export.".into());
            }
            let title = typst_string(&self.article.title);
            let author = typst_string(&self.article.author);
            let lang = typst_string(&self.article.language);
            let source = format!(
                "#set document(title: {title}, author: {author})\n#set text(lang: {lang}, size: 11pt)\n#set page(margin: 2cm)\n\n{notes}\n"
            );
            crate::typst_engine::compile_typst_to_pdf(&source)
        }
    }
}

fn typst_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Downloads and validates the kind-30011 TOML event for `author` + `slug`
/// as a Typst quiz.
pub async fn fetch_typst_quiz_toml(
    client: &Client,
    author: PublicKey,
    slug: &str,
) -> Result<QuizArticle, String> {
    let filter = Filter::new()
        .kind(QUIZ_TOML_KIND)
        .author(author)
        .custom_tag(SingleLetterTag::lowercase(Alphabet::D), slug.to_string())
        .limit(10);

    let events = client
        .fetch_events(filter, Duration::from_secs(10))
        .await
        .map_err(|e| format!("Couldn't fetch quiz from relays: {e}"))?;

    let newest = events
        .into_iter()
        .max_by_key(|e| e.created_at.as_secs())
        .ok_or_else(|| format!("No Typst quiz TOML found for slug '{slug}'."))?;

    parse_typst_quiz_toml(&newest.content)
}

/// Lists an author's published Typst quiz articles (newest first).
pub async fn fetch_typst_quizzes_by_author(
    client: &Client,
    author: PublicKey,
) -> Result<Vec<QuizSummary>, String> {
    let filter = Filter::new().kind(QUIZ_TOML_KIND).author(author).limit(100);
    let events = client
        .fetch_events(filter, Duration::from_secs(10))
        .await
        .map_err(|e| format!("Couldn't fetch your quizzes from relays: {e}"))?;

    let mut summaries: Vec<QuizSummary> = Vec::new();
    for event in dedupe_latest_by_slug(events.into_iter().collect()) {
        let created_at = event.created_at.as_secs();
        if let Ok(article) = parse_typst_quiz_toml(&event.content) {
            summaries.push(QuizSummary {
                slug: article.article.slug,
                title: article.article.title,
                subject: article.article.subject,
                level: article.article.level,
                author: article.article.author,
                created_at,
            });
        }
    }
    summaries.sort_by_key(|s| std::cmp::Reverse(s.created_at));
    Ok(summaries)
}

/// Publishes the NIP-23 (kind 2318) compatibility article for a Typst quiz,
/// referencing the TOML event at `toml_ref`. Returns the event id.
pub async fn publish_nip23_typst_article(
    session: &Session,
    article: &QuizArticle,
    toml_ref: &str,
) -> Result<EventId, String> {
    let mut content_parts: Vec<String> = Vec::new();
    for section in &article.sections {
        let rendered = render_typst(&section.markdown);
        let text = html_to_text(&rendered);
        content_parts.push(format!("# {}\n\n{}", section.title, text.trim()));
    }
    content_parts.push(format!(
        "---\n\n*Interactive Typst version: this article has quiz questions. Open the source TOML event `{toml_ref}` in BlueNostr to play them.*"
    ));
    let content = content_parts.join("\n\n");

    let summary: String = article
        .sections
        .first()
        .map(|s| {
            html_to_text(&render_typst(&s.markdown))
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(160)
                .collect()
        })
        .unwrap_or_default();

    let published_at = Timestamp::now().as_secs().to_string();
    let mut builder = EventBuilder::new(ARTICLE_KIND, content);
    for tag in [
        Tag::parse(["d", &article.article.slug]),
        Tag::parse(["title", &article.article.title]),
        Tag::parse(["published_at", &published_at]),
        Tag::parse(["summary", &summary]),
        Tag::parse(["t", &article.article.subject]),
        Tag::parse(["t", &article.article.level]),
        Tag::parse(["a", toml_ref]),
    ] {
        let tag = tag.map_err(|e| format!("Couldn't build tag: {e}"))?;
        builder = builder.tag(tag);
    }
    let event = builder
        .sign_with_keys(&session.keys)
        .map_err(|e| format!("Couldn't sign article: {e}"))?;
    let event_id = event.id;
    session
        .client
        .send_event(&event)
        .await
        .map_err(|e| format!("Couldn't publish article: {e}"))?;
    Ok(event_id)
}

/// Minimal HTML-to-text conversion for the NIP-23 fallback content.
fn html_to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_TYPST: &str = r#"
[article]
title = "Understanding Newton's Laws"
slug = "newtons-laws"
author = "Amiya"
subject = "Physics"
level = "Class 9"
language = "en"
encoding_type = "typst"
version = 1

[[sections]]
id = "introduction"
title = "Introduction"
short_notes = '''
- A force is a push or a pull.
'''
content = '''
= Newton's Laws of Motion

A *force* can start, stop or turn an object: $ arrow(F)_"net" = 5 thin "N" $
'''

[[quizzes]]
id = "intro-single"
title = "Net Force"
type = "single_choice"

[[quizzes.questions]]
id = "intro-q1"
question = '''Forces of $8 thin "N"$ to the right and $3 thin "N"$ to the left act on a box. What is the net force?'''
options = [
    '''$11 thin "N"$ to the right''',
    '''$5 thin "N"$ to the right''',
]
answer = 1
introduction = '''Treat opposite directions as opposite signs.'''
explanation = '''$F_"net" = 8 - 3 = 5 thin "N"$.'''
"#;

    #[test]
    fn parses_typst_sample() {
        let article = parse_typst_quiz_toml(SAMPLE_TYPST).expect("typst sample should parse");
        assert_eq!(article.article.encoding_type.as_deref(), Some("typst"));
        assert_eq!(article.article.slug, "newtons-laws");
        assert_eq!(article.sections.len(), 1);
        assert_eq!(article.quizzes.len(), 1);
    }

    #[test]
    fn markdown_module_rejects_typst_encoding() {
        let err = crate::quiz::parse_quiz_toml(SAMPLE_TYPST).expect_err("must reject");
        assert!(err.contains("encoding_type"), "got: {err}");
    }

    #[test]
    fn typst_module_requires_encoding() {
        let missing = SAMPLE_TYPST.replace("encoding_type = \"typst\"\n", "");
        let err = parse_typst_quiz_toml(&missing).expect_err("must reject");
        assert!(err.contains("encoding_type"), "got: {err}");
    }

    #[test]
    fn typst_module_requires_content_not_markdown() {
        let bad = SAMPLE_TYPST.replace("content = '''", "markdown = '''");
        let err = parse_typst_quiz_toml(&bad).expect_err("must reject");
        assert!(err.contains("content"), "got: {err}");
        let article = parse_typst_quiz_toml(SAMPLE_TYPST).unwrap();
        assert!(article.sections[0].markdown.contains("Newton's Laws"));
    }

    #[test]
    fn study_short_notes_copy_uses_typst_content() {
        let copied = SAMPLE_TYPST.replace("content = '''", "study_short_notes_copy = true\ncontent = '''");
        let article = parse_typst_quiz_toml(&copied).unwrap();
        assert!(article.has_study_short_notes());
        assert!(article
            .sections[0]
            .study_notes()
            .unwrap()
            .contains("Newton's Laws"));
    }

    #[test]
    fn renders_typst_to_sanitized_html() {
        let html = render_typst("= Heading\n\nA *force* is $F = m a$.");
        assert!(html.contains("Heading"), "heading missing: {html}");
        assert!(!html.contains("<script"), "script leaked: {html}");
        assert!(!html.contains("<!DOCTYPE"), "full document leaked: {html}");
        assert!(html.contains("<math>"), "math missing: {html}");
    }

    #[test]
    fn renders_typst_notes_table_and_options() {
        let notes = r#"= Formula Sheet

#table(
  columns: 2,
  table.header([*Idea*], [*Formula*]),
  [Net force], [$arrow(F)_"net" = sum_(i=1)^n arrow(F)_i$],
  [Second law], [$arrow(F)_"net" = display((Delta arrow(p))/(Delta t)) = m arrow(a)$ (constant mass)],
  [Third law], [$arrow(F)_(A B) = -arrow(F)_(B A)$],
)"#;
        let html = render_typst(notes);
        assert!(!html.contains("typst-error"), "compile failed: {html}");
        assert!(html.contains("<table"), "table missing: {html}");
        assert!(html.contains("<math>"), "math missing: {html}");

        for fragment in [
            r#"$11 thin "N"$ to the right"#,
            r#"Forces of $8 thin "N"$ to the right and $3 thin "N"$ to the left act on a box. What is the net force?"#,
            r#"*Select all that apply.*"#,
            r#"$a = display(F/m) = display(20/4) = 5 thin "m/s"^2$"#,
        ] {
            let html = render_typst(fragment);
            assert!(!html.contains("typst-error"), "fragment failed: {fragment} => {html}");
            assert!(html.starts_with("<p>"), "expected paragraph: {fragment} => {html}");
        }
    }

    #[test]
    fn typst_notes_pdf_renders() {
        let article = parse_typst_quiz_toml(
            &SAMPLE_TYPST.replace(
                "content = '''",
                "study_short_notes = '''\n= Formula Sheet\n\n#table(columns: 2, [A], [$F = m a$])\n'''\ncontent = '''",
            ),
        )
        .unwrap();
        let pdf = article
            .study_short_notes_typst_pdf()
            .expect("PDF should render");
        assert!(pdf.starts_with(b"%PDF"));
    }
}
