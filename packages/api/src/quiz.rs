//! Quiz articles: TOML document model, validation, Markdown rendering, and
//! Nostr publishing/fetching.
//!
//! A quiz article is authored as a single TOML file:
//! - `[article]` metadata (title, slug, author, subject, level, language, version)
//! - `[[sections]]` Markdown notes
//! - `[[quizzes]]` / `[[quizzes.questions]]` questions
//!
//! `[[sections]]` and `[[quizzes]]` come from separate TOML arrays, so
//! the document order is recovered from the source text at parse time
//! (see [`ArticlePart`] / [`QuizArticle::ordered_parts`]) and sections
//! and quizzes render interleaved exactly as authored — e.g. a quiz
//! checkpoint directly below the section it tests.
//!
//! On upload the app publishes two events with the author's keys:
//! - **kind 30011** (parameterized replaceable) whose content is the raw TOML
//!   text, addressed by the `d` tag (= slug);
//! - **kind 2318** (NIP-23 long-form article) for compatibility with other
//!   clients, referencing the TOML event via an `a` tag
//!   (`30011:<author_pubkey_hex>:<slug>`).
//!
//! Viewers (no login required) fetch the kind-30011 event, re-validate it
//! (relays are untrusted), sanitize the rendered HTML, and play the quizzes
//! interactively.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::Duration;

use nostr_sdk::prelude::*;
use rand::seq::SliceRandom;
use serde::Deserialize;

use crate::Session;

/// Kind of the parameterized-replaceable event holding the raw TOML.
pub const QUIZ_TOML_KIND: Kind = Kind::Custom(30011);

/// NIP-23 long-form article kind, published for compatibility.
pub const ARTICLE_KIND: Kind = Kind::Custom(2318);

/// Hard cap on TOML size, enforced on upload and on download from relays.
pub const MAX_TOML_BYTES: usize = 256 * 1024;

/// Whether study-notes PDF export is available on this platform. PDF
/// generation uses `mdxport`/Typst and is only built for desktop and mobile;
/// the web build omits it to keep the wasm bundle small.
pub const STUDY_NOTES_PDF_SUPPORTED: bool = cfg!(not(target_arch = "wasm32"));

/// The only `[article].version` this build understands.
pub const SUPPORTED_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct QuizArticle {
    pub article: ArticleMeta,
    #[serde(default)]
    pub sections: Vec<Section>,
    #[serde(default)]
    pub quizzes: Vec<Quiz>,
    #[serde(skip)]
    pub order: Vec<ArticlePart>,
    /// Original TOML source, retained for the viewer's download link.
    #[serde(skip)]
    pub raw_toml: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ArticlePart {
    Section(usize),
    Quiz(usize),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ArticleMeta {
    pub title: String,
    pub slug: String,
    pub author: String,
    pub subject: String,
    pub level: String,
    pub language: String,
    pub version: u32,
    /// Content encoding of the section/note/quiz text. Omitted or
    /// `"markdown"` for Markdown articles; `"typst"` for Typst articles.
    #[serde(default)]
    pub encoding_type: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Section {
    pub title: String,
    /// Optional short summary/bullet notes shown above the section body.
    #[serde(default)]
    pub short_notes: Option<String>,
    /// Section body for Markdown quizzes.
    #[serde(default)]
    pub markdown: String,
    /// Section body for Typst quizzes (`content = '''...'''`).
    #[serde(default)]
    pub content: Option<String>,
    /// Optional study notes shown on a separate study-notes page (never in
    /// the quiz view). Supports Markdown and LaTeX math.
    #[serde(default)]
    pub study_short_notes: Option<String>,
    /// When true, use the section `markdown` as the study notes instead of
    /// (or in the absence of) `study_short_notes`.
    #[serde(default)]
    pub study_short_notes_copy: bool,
}

impl Section {
    /// Non-empty study notes: the section `markdown` when
    /// `study_short_notes_copy = true`, otherwise `study_short_notes`.
    pub fn study_notes(&self) -> Option<&str> {
        let notes = if self.study_short_notes_copy {
            Some(self.markdown.as_str())
        } else {
            self.study_short_notes.as_deref()
        };
        notes.map(str::trim).filter(|s| !s.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Quiz {
    pub id: String,
    pub title: String,
    #[serde(rename = "type")]
    pub quiz_type: String,
    #[serde(default)]
    pub questions: Vec<Question>,
}

/// Correct-answer specification for a question.
///
/// TOML accepts either a scalar (`answer = 1`, for `single_choice`) or a
/// list (`answer = [0, 2]`, for `multiple_choice` with more than one
/// correct option).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Answer {
    Single(usize),
    Multiple(Vec<usize>),
}

impl Answer {
    /// Whether this question has more than one correct option.
    pub fn is_multiple(&self) -> bool {
        matches!(self, Answer::Multiple(_))
    }

    /// Whether `index` (pre-shuffle position in `options`) is correct.
    pub fn contains(&self, index: usize) -> bool {
        match self {
            Answer::Single(i) => *i == index,
            Answer::Multiple(v) => v.contains(&index),
        }
    }

    /// All correct option indexes (pre-shuffle).
    pub fn correct_indexes(&self) -> Vec<usize> {
        match self {
            Answer::Single(i) => vec![*i],
            Answer::Multiple(v) => v.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Question {
    pub id: String,
    pub question: String,
    /// Choices for `single_choice` / `multiple_choice`; empty for
    /// `short_question` questions.
    #[serde(default)]
    pub options: Vec<String>,
    /// Correct option(s): 0-based index (`answer = 1`) for
    /// `single_choice`, or index list (`answer = [0, 2]`) for
    /// `multiple_choice`. Absent for `short_question` questions.
    #[serde(default)]
    pub answer: Option<Answer>,
    /// Optional kind of free-form response expected (`long_text` /
    /// `short_text`) for `short_question` questions; defaults to `long_text`.
    #[serde(default)]
    pub answer_type: Option<String>,
    /// Model answer shown when the learner clicks "Show answer" on an
    /// `short_question` question.
    #[serde(default)]
    pub expected_answer: Option<String>,
    #[serde(default)]
    pub introduction: Option<String>,
    #[serde(default)]
    pub explanation: Option<String>,
}

impl Quiz {
    /// Whether this quiz contains free-form questions with no score.
    pub fn is_short_question(&self) -> bool {
        self.quiz_type == "short_question"
    }
}

impl QuizArticle {
    /// Total number of questions across all quizzes.
    pub fn question_count(&self) -> usize {
        self.quizzes.iter().map(|q| q.questions.len()).sum()
    }

    /// Number of scored (choice) questions across all quizzes. Short-question
    /// quizzes are excluded from progress and scoring.
    pub fn scored_question_count(&self) -> usize {
        self.quizzes
            .iter()
            .filter(|q| !q.is_short_question())
            .map(|q| q.questions.len())
            .sum()
    }

    /// Whether any section has non-empty study notes (`study_short_notes`,
    /// or `markdown` when `study_short_notes_copy = true`).
    pub fn has_study_short_notes(&self) -> bool {
        self.sections.iter().any(|s| s.study_notes().is_some())
    }

    /// Combined Markdown for the study-notes page/PDF: study notes from
    /// sections that define them (`study_short_notes`, or the section
    /// `markdown` when `study_short_notes_copy = true`), with each section
    /// title as a heading. `short_notes` and `markdown` (unless copied) are
    /// intentionally excluded.
    pub fn study_short_notes_markdown(&self) -> String {
        let mut out = String::new();
        for section in &self.sections {
            let Some(notes) = section.study_notes() else {
                continue;
            };
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            let title = section.title.trim();
            if !title.is_empty() {
                out.push_str("## ");
                out.push_str(title);
                out.push_str("\n\n");
            }
            out.push_str(notes);
        }
        out
    }

    /// Render the study short notes to PDF bytes using `mdxport`.
    ///
    /// Only available on desktop/mobile; the web build does not compile the
    /// PDF stack and returns an error instead.
    pub fn study_short_notes_pdf(&self) -> Result<Vec<u8>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = self;
            return Err("PDF export is not available on web.".into());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let markdown = self.study_short_notes_markdown();
            if markdown.trim().is_empty() {
                return Err("This article has no study notes to export.".into());
            }
            let options = mdxport::Options {
                title: Some(self.article.title.clone()),
                author: Some(self.article.author.clone()),
                lang: Some(self.article.language.clone()),
                ..Default::default()
            };
            crate::quiz_pdf::markdown_to_pdf(&markdown, &options)
        }
    }

    /// Sections and quizzes interleaved in TOML declaration order.
    ///
    /// Computed by [`parse_quiz_toml`] from the source text; falls back to
    /// all sections followed by all quizzes if the order was never set
    /// (e.g. a manually constructed article).
    pub fn ordered_parts(&self) -> Vec<ArticlePart> {
        if self.order.is_empty() {
            let mut fallback: Vec<ArticlePart> =
                Vec::with_capacity(self.sections.len() + self.quizzes.len());
            for i in 0..self.sections.len() {
                fallback.push(ArticlePart::Section(i));
            }
            for i in 0..self.quizzes.len() {
                fallback.push(ArticlePart::Quiz(i));
            }
            fallback
        } else {
            self.order.clone()
        }
    }
}

/// Parses and strictly validates a quiz TOML document.
///
/// On failure returns a `String` with one human-readable error per line —
/// suitable for showing inline in the upload UI.
pub fn parse_quiz_toml(text: &str) -> Result<QuizArticle, String> {
    parse_quiz_toml_with_encoding(text, None)
}

/// Parses and validates a quiz TOML document. `required_encoding` selects
/// which module is parsing: `Some("typst")` requires
/// `[article].encoding_type = "typst"`; `None` is the Markdown module and
/// rejects `typst` articles so they open only in the Typst module.
pub(crate) fn parse_quiz_toml_with_encoding(
    text: &str,
    required_encoding: Option<&str>,
) -> Result<QuizArticle, String> {
    if text.len() > MAX_TOML_BYTES {
        return Err(format!(
            "TOML is {} bytes; the limit is {} bytes (256 KB).",
            text.len(),
            MAX_TOML_BYTES
        ));
    }

    let mut article: QuizArticle = toml::from_str(text).map_err(|e| format!("Invalid TOML: {e}"))?;
    article.order = compute_article_order(text);
    article.raw_toml = text.to_string();

    let mut errors: Vec<String> = Vec::new();
    let meta = &article.article;

    let declared_encoding = meta
        .encoding_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match required_encoding {
        Some("typst") => {
            if declared_encoding != Some("typst") {
                errors.push(
                    "article.encoding_type must be \"typst\" for a Typst quiz.".to_string(),
                );
            }
        }
        _ => {
            if let Some(encoding) = declared_encoding {
                if encoding != "markdown" {
                    errors.push(format!(
                        "article.encoding_type '{encoding}' is not supported by the Markdown quiz module; open it in the Typst quiz module instead."
                    ));
                }
            }
        }
    }

    for (field, value) in [
        ("article.title", &meta.title),
        ("article.slug", &meta.slug),
        ("article.author", &meta.author),
        ("article.subject", &meta.subject),
        ("article.level", &meta.level),
        ("article.language", &meta.language),
    ] {
        if value.trim().is_empty() {
            errors.push(format!("{field} is required and must not be empty."));
        }
    }
    if meta.version != SUPPORTED_VERSION {
        errors.push(format!(
            "article.version must be {SUPPORTED_VERSION}, got {}.",
            meta.version
        ));
    }
    if !meta.slug.is_empty() && !is_valid_slug(&meta.slug) {
        errors.push(format!(
            "article.slug '{}' is invalid: use lowercase letters, digits, and hyphens, starting with a letter or digit.",
            meta.slug
        ));
    }

    if article.sections.is_empty() && article.quizzes.is_empty() {
        errors.push("The article needs at least one [[sections]] or [[quizzes]] entry.".into());
    }
    let is_typst = required_encoding == Some("typst");
    for (i, section) in article.sections.iter_mut().enumerate() {
        if section.title.trim().is_empty() {
            errors.push(format!("sections[{i}].title must not be empty."));
        }
        if is_typst {
            let body = section.content.clone().unwrap_or_default();
            if body.trim().is_empty() {
                errors.push(format!("sections[{i}].content must not be empty."));
            }
            // Normalize the Typst body into `markdown` so the shared article
            // rendering, study-notes, and publishing code can use one field.
            section.markdown = body;
        } else if section.markdown.trim().is_empty() {
            errors.push(format!("sections[{i}].markdown must not be empty."));
        }
    }

    let mut quiz_ids: HashSet<&str> = HashSet::new();
    for quiz in &article.quizzes {
        let label = format!("quiz '{}'", quiz.id);
        if quiz.id.trim().is_empty() {
            errors.push("A quiz has an empty id.".into());
        } else if !quiz_ids.insert(quiz.id.as_str()) {
            errors.push(format!("Duplicate quiz id '{}'.", quiz.id));
        }
        let is_single_choice = quiz.quiz_type == "single_choice";
        let is_multiple_choice = quiz.quiz_type == "multiple_choice";
        let is_short_question = quiz.is_short_question();
        if !is_single_choice && !is_multiple_choice && !is_short_question {
            errors.push(format!(
                "{label}: unsupported type '{}' (supported: \"single_choice\", \"multiple_choice\", \"short_question\").",
                quiz.quiz_type
            ));
        }
        if quiz.questions.is_empty() {
            errors.push(format!("{label} has no questions."));
        }
        let mut question_ids: HashSet<&str> = HashSet::new();
        for question in &quiz.questions {
            let qlabel = format!("{label}, question '{}'", question.id);
            if question.id.trim().is_empty() {
                errors.push(format!("{label} has a question with an empty id."));
            } else if !question_ids.insert(question.id.as_str()) {
                errors.push(format!("{label}: duplicate question id '{}'.", question.id));
            }
            if question.question.trim().is_empty() {
                errors.push(format!("{qlabel}: question text must not be empty."));
            }
            if is_short_question {
                if !question.options.is_empty() {
                    errors.push(format!(
                        "{qlabel}: short_question questions must not have options."
                    ));
                }
                if question.answer.is_some() {
                    errors.push(format!(
                        "{qlabel}: short_question questions must not have answer."
                    ));
                }
                // answer_type is optional; when present it selects the
                // free-form input style (defaults to long_text in the UI).
                if let Some(other) = question
                    .answer_type
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty() && *t != "long_text" && *t != "short_text")
                {
                    errors.push(format!(
                        "{qlabel}: unsupported answer_type '{other}' (supported: \"long_text\", \"short_text\")."
                    ));
                }
                if question
                    .expected_answer
                    .as_deref()
                    .map(|s| s.trim().is_empty())
                    .unwrap_or(true)
                {
                    errors.push(format!(
                        "{qlabel}: short_question questions need a non-empty expected_answer."
                    ));
                }
            } else {
                if question.options.len() < 2 {
                    errors.push(format!(
                        "{qlabel}: needs at least 2 options, got {}.",
                        question.options.len()
                    ));
                }
                // The answer shape must match the quiz type: single_choice
                // takes one index, multiple_choice takes a list of indexes.
                match (&question.answer, is_single_choice, is_multiple_choice) {
                    (None, true, _) => errors.push(format!(
                        "{qlabel}: type single_choice needs a single answer index, e.g. answer = 1."
                    )),
                    (None, _, true) => errors.push(format!(
                        "{qlabel}: type multiple_choice needs answer as a list, e.g. answer = [0, 2]."
                    )),
                    (Some(Answer::Multiple(_)), true, _) => errors.push(format!(
                        "{qlabel}: type single_choice needs a single answer index, e.g. answer = 1."
                    )),
                    (Some(Answer::Single(_)), _, true) => errors.push(format!(
                        "{qlabel}: type multiple_choice needs answer as a list, e.g. answer = [0, 2]."
                    )),
                    _ => {}
                }
                match &question.answer {
                    Some(Answer::Single(index)) => {
                        if *index >= question.options.len() {
                            errors.push(format!(
                                "{qlabel}: answer index {} is out of range for {} options.",
                                index,
                                question.options.len()
                            ));
                        }
                    }
                    Some(Answer::Multiple(indexes)) => {
                        if indexes.is_empty() {
                            errors.push(format!(
                                "{qlabel}: answer must list at least one correct option, e.g. answer = [0, 2]."
                            ));
                        }
                        let mut seen: HashSet<usize> = HashSet::new();
                        let mut reported_out_of_range = false;
                        for index in indexes {
                            if *index >= question.options.len() && !reported_out_of_range {
                                errors.push(format!(
                                    "{qlabel}: answer index {} is out of range for {} options.",
                                    index,
                                    question.options.len()
                                ));
                                reported_out_of_range = true;
                            }
                            if !seen.insert(*index) {
                                errors.push(format!(
                                    "{qlabel}: answer index {} is listed more than once.",
                                    index
                                ));
                            }
                        }
                    }
                    None => {}
                }
            }
        }
    }

    if errors.is_empty() {
        Ok(article)
    } else {
        Err(errors.join("\n"))
    }
}

fn is_valid_slug(slug: &str) -> bool {
    let mut chars = slug.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    slug.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Scan raw TOML text for `[[sections]]` / `[[quizzes]]` headers in document
/// order, building an interleaved order vector so callers can render
/// sections and quizzes mixed as they appear in the source file.
fn compute_article_order(text: &str) -> Vec<ArticlePart> {
    let mut order = Vec::new();
    let mut section_idx = 0usize;
    let mut quiz_idx = 0usize;
    for line in text.lines() {
        let trimmed = line.trim();
        match trimmed {
            "[[sections]]" => {
                order.push(ArticlePart::Section(section_idx));
                section_idx += 1;
            }
            "[[quizzes]]" => {
                order.push(ArticlePart::Quiz(quiz_idx));
                quiz_idx += 1;
            }
            _ => {}
        }
    }
    order
}

/// The single, shared Markdown → HTML path for the whole feature.
///
/// Defense in depth: comrak runs with `unsafe_ = false` (raw HTML in the
/// source is escaped), and the result is then passed through `ammonia`
/// (strips scripts/handlers/`javascript:` URLs, keeps sanitized inline
/// styles from syntect) before anything reaches `dangerously_set_inner_html`.
///
/// LaTeX math is rendered with comrak's dollar-syntax (`$...$` inline,
/// `$$...$$` block) and LaTeX-style (`\(...\)` / `\[...\]`) delimiters.
/// The emitted `data-math-style` attributes survive ammonia sanitisation
/// so KaTeX can render them client-side.
pub fn render_markdown(markdown: &str) -> String {
    static ADAPTER: OnceLock<comrak::plugins::syntect::SyntectAdapter> = OnceLock::new();
    let adapter = ADAPTER
        .get_or_init(|| comrak::plugins::syntect::SyntectAdapter::new(Some("base16-ocean.dark")));

    let mut options = comrak::Options::default();
    options.extension.strikethrough = true;
    options.extension.autolink = true;
    options.extension.table = true;
    options.extension.footnotes = true;
    options.extension.math_dollars = true;
    options.extension.math_dollars_block = true;
    options.extension.math_latex = true;
    options.render.r#unsafe = false;

    let mut plugins = comrak::options::Plugins::default();
    plugins.render.codefence_syntax_highlighter = Some(adapter);

    let html = comrak::markdown_to_html_with_plugins(markdown, &options, &plugins);

    let mut cleaner = ammonia::Builder::new();
    cleaner
        .add_tag_attributes("span", &["data-math-style"])
        .add_tag_attributes("div", &["data-math-style"])
        .add_generic_attribute_prefixes(&["data-"]);
    cleaner.clean(&html).to_string()
}

/// Returns the question's options in random display order, each paired with
/// whether it is a correct answer (one for `single_choice`, one or more for
/// `multiple_choice`).
pub fn shuffled_options(question: &Question) -> Vec<(String, bool)> {
    let Some(answer) = &question.answer else {
        return Vec::new();
    };
    let mut options: Vec<(String, bool)> = question
        .options
        .iter()
        .enumerate()
        .map(|(i, text)| (text.clone(), answer.contains(i)))
        .collect();
    options.shuffle(&mut rand::thread_rng());
    options
}

/// The NIP-19 coordinate (`30011:<pubkey_hex>:<slug>`) referencing a TOML event.
pub fn toml_coordinate(pubkey_hex: &str, slug: &str) -> String {
    format!("{}:{pubkey_hex}:{slug}", QUIZ_TOML_KIND.as_u16())
}

/// Publishes the raw TOML as a kind-30011 event. Returns the event id.
pub async fn publish_quiz_toml(
    session: &Session,
    raw_toml: &str,
    article: &QuizArticle,
) -> Result<EventId, String> {
    let mut builder = EventBuilder::new(QUIZ_TOML_KIND, raw_toml);
    for tag in [
        Tag::parse(["d", &article.article.slug]),
        Tag::parse(["title", &article.article.title]),
        Tag::parse(["t", &article.article.subject]),
        Tag::parse(["t", &article.article.level]),
    ] {
        let tag = tag.map_err(|e| format!("Couldn't build tag: {e}"))?;
        builder = builder.tag(tag);
    }
    let event = builder
        .sign_with_keys(&session.keys)
        .map_err(|e| format!("Couldn't sign TOML event: {e}"))?;
    let event_id = event.id;
    session
        .client
        .send_event(&event)
        .await
        .map_err(|e| format!("Couldn't publish TOML event: {e}"))?;
    Ok(event_id)
}

/// Publishes the NIP-23 (kind 2318) compatibility article referencing the
/// TOML event at `toml_ref` (see [`toml_coordinate`]). Returns the event id.
pub async fn publish_nip23_article(
    session: &Session,
    article: &QuizArticle,
    toml_ref: &str,
) -> Result<EventId, String> {
    let mut content_parts: Vec<String> = Vec::new();
    for section in &article.sections {
        content_parts.push(format!(
            "# {}\n\n{}",
            section.title,
            section.markdown.trim()
        ));
    }
    content_parts.push(format!(
        "---\n\n*Interactive version: this article has quiz questions. Open the source TOML event `{toml_ref}` in BlueNostr to play them.*"
    ));
    let content = content_parts.join("\n\n");

    let summary: String = article
        .sections
        .first()
        .map(|s| {
            s.markdown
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

/// Creates a throwaway client for anonymous (logged-out) fetching.
pub async fn anonymous_client() -> Result<Client, String> {
    let client = Client::new(Keys::generate());
    for relay in crate::DEFAULT_RELAYS {
        let _ = client.add_relay(*relay).await;
    }
    client.connect().await;
    Ok(client)
}

/// Downloads and validates the kind-30011 TOML event for `author` + `slug`.
pub async fn fetch_quiz_toml(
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
        .ok_or_else(|| format!("No quiz TOML found for slug '{slug}'."))?;

    parse_quiz_toml(&newest.content)
}

/// Lightweight per-article metadata for library listings
/// (e.g. the `/quizzes` page showing an author's published quizzes).
#[derive(Clone, Debug, PartialEq)]
pub struct QuizSummary {
    pub slug: String,
    pub title: String,
    pub subject: String,
    pub level: String,
    pub author: String,
    pub created_at: u64,
}

/// The `d` tag (slug) of an event, if present.
pub(crate) fn tag_slug(event: &Event) -> Option<String> {
    event.tags.iter().find_map(|tag| {
        let values = tag.clone().to_vec();
        match values.first().map(String::as_str) {
            Some("d") => values.get(1).cloned(),
            _ => None,
        }
    })
}

/// Keeps only the newest event per slug — kind 30011 is parameterized
/// replaceable, but multiple relays may return overlapping copies.
pub(crate) fn dedupe_latest_by_slug(events: Vec<Event>) -> Vec<Event> {
    let mut by_slug: HashMap<String, Event> = HashMap::new();
    for event in events {
        let Some(slug) = tag_slug(&event) else {
            continue;
        };
        match by_slug.get(&slug) {
            Some(current) if current.created_at.as_secs() >= event.created_at.as_secs() => {}
            _ => {
                by_slug.insert(slug, event);
            }
        }
    }
    by_slug.into_values().collect()
}

/// Lists an author's published quiz articles (newest first), parsing each
/// TOML for display metadata. Events whose TOML fails validation are
/// skipped (they would fail to open in the viewer anyway).
pub async fn fetch_quizzes_by_author(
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
        if let Ok(article) = parse_quiz_toml(&event.content) {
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

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
[article]
title = "Understanding Newton's Laws"
slug = "newtons-laws"
author = "Amiya"
subject = "Physics"
level = "Class 9"
language = "en"
version = 1

[[sections]]
title = "Introduction"
markdown = """
# Newton's Laws of Motion

Newton's laws explain how objects move.
"""

[[sections]]
title = "First Law"
markdown = """
## Law of Inertia

An object remains at rest or in uniform motion unless acted upon by an external force.
"""

[[quizzes]]
id = "quiz-1"
title = "Understanding Inertia"
type = "single_choice"

[[quizzes.questions]]
id = "q1"
question = "What happens when no external force acts on an object?"
options = [
    "It always stops",
    "It maintains its state of motion",
    "It accelerates",
    "It changes direction"
]
answer = 1
introduction = """Short markdown introduction at top of quiz"""
explanation = """This is Newton's first law of motion written in markdown"""

[[quizzes]]
id = "quiz-2"
title = "Forces Around You"
type = "multiple_choice"

[[quizzes.questions]]
id = "q2"
question = "Which of the following are forces?"
options = [
    "Gravity",
    "Temperature",
    "Friction",
    "Colour"
]
answer = [0, 2]
introduction = """**Select all that apply.**"""
explanation = """Gravity pulls objects toward Earth and friction opposes motion — both are forces. Temperature measures heat, and colour is a property of light, not a force."""
"#;

    #[test]
    fn parses_valid_sample() {
        let article = parse_quiz_toml(SAMPLE).expect("sample should parse");
        assert_eq!(article.article.slug, "newtons-laws");
        assert_eq!(article.sections.len(), 2);
        assert_eq!(article.quizzes.len(), 2);
        assert_eq!(article.question_count(), 2);
        assert_eq!(article.raw_toml, SAMPLE);
        let q = &article.quizzes[0].questions[0];
        assert_eq!(q.answer, Some(Answer::Single(1)));
        assert_eq!(
            q.options[q.answer.as_ref().unwrap().correct_indexes()[0]],
            "It maintains its state of motion"
        );
    }

    const INTERLEAVED: &str = r#"
[article]
title = "Interleaved"
slug = "interleaved"
author = "Amiya"
subject = "Physics"
level = "Class 9"
language = "en"
version = 1

[[sections]]
title = "One"
markdown = "content one"

[[quizzes]]
id = "q1"
title = "Q One"
type = "single_choice"

[[quizzes.questions]]
id = "q1a"
question = "A?"
options = ["a", "b"]
answer = 0

[[sections]]
title = "Two"
markdown = "content two"
"#;

    const INTERLEAVED_MULTI: &str = r#"
[article]
title = "Multi"
slug = "multi"
author = "Amiya"
subject = "Physics"
level = "Class 9"
language = "en"
version = 1

[[sections]]
title = "One"
markdown = "content one"

[[quizzes]]
id = "q1"
title = "Q One A"
type = "single_choice"

[[quizzes.questions]]
id = "q1a"
question = "A?"
options = ["a", "b"]
answer = 0

[[quizzes]]
id = "q2"
title = "Q One B"
type = "multiple_choice"

[[quizzes.questions]]
id = "q2a"
question = "B?"
options = ["a", "b", "c"]
answer = [0, 1]

[[sections]]
title = "Two"
markdown = "content two"
"#;

    #[test]
    fn order_handles_consecutive_quizzes() {
        let article = parse_quiz_toml(INTERLEAVED_MULTI).expect("sample should parse");
        assert_eq!(
            article.ordered_parts(),
            vec![
                ArticlePart::Section(0),
                ArticlePart::Quiz(0),
                ArticlePart::Quiz(1),
                ArticlePart::Section(1),
            ]
        );
    }

    #[test]
    fn order_preserves_interleaved_sections_and_quizzes() {
        let article = parse_quiz_toml(INTERLEAVED).expect("interleaved sample should parse");
        assert_eq!(
            article.ordered_parts(),
            vec![
                ArticlePart::Section(0),
                ArticlePart::Quiz(0),
                ArticlePart::Section(1),
            ]
        );
    }

    #[test]
    fn parses_multiple_choice_question() {
        let article = parse_quiz_toml(SAMPLE).expect("sample should parse");
        let quiz = &article.quizzes[1];
        assert_eq!(quiz.quiz_type, "multiple_choice");
        let q = &quiz.questions[0];
        assert_eq!(q.answer, Some(Answer::Multiple(vec![0, 2])));
        assert!(q.answer.as_ref().unwrap().is_multiple());
        assert!(q.answer.as_ref().unwrap().contains(0));
        assert!(q.answer.as_ref().unwrap().contains(2));
        assert!(!q.answer.as_ref().unwrap().contains(1));
        assert_eq!(q.answer.as_ref().unwrap().correct_indexes(), vec![0, 2]);
    }

    #[test]
    fn rejects_answer_out_of_range() {
        let bad = SAMPLE.replace("answer = 1", "answer = 9");
        let err = parse_quiz_toml(&bad).expect_err("must reject");
        assert!(err.contains("out of range"), "got: {err}");
    }

    #[test]
    fn rejects_duplicate_question_ids() {
        // Appends to the last quiz in SAMPLE (quiz-2, question q2).
        let bad = format!(
            "{SAMPLE}\n[[quizzes.questions]]\nid = \"q2\"\nquestion = \"Again?\"\noptions = [\"a\", \"b\"]\nanswer = [0]\n"
        );
        let err = parse_quiz_toml(&bad).expect_err("must reject");
        assert!(err.contains("duplicate question id"), "got: {err}");
    }

    #[test]
    fn rejects_wrong_version_and_bad_slug() {
        let bad = SAMPLE
            .replace("version = 1", "version = 2")
            .replace("newtons-laws", "Newton's Laws!");
        let err = parse_quiz_toml(&bad).expect_err("must reject");
        assert!(err.contains("version"), "got: {err}");
        assert!(err.contains("slug"), "got: {err}");
    }

    #[test]
    fn rejects_unsupported_quiz_type() {
        let bad = SAMPLE.replace("single_choice", "essay");
        let err = parse_quiz_toml(&bad).expect_err("must reject");
        assert!(err.contains("unsupported type"), "got: {err}");
    }

    #[test]
    fn rejects_multiple_with_duplicate_index() {
        let bad = SAMPLE.replace("answer = [0, 2]", "answer = [0, 0]");
        let err = parse_quiz_toml(&bad).expect_err("must reject");
        assert!(err.contains("more than once"), "got: {err}");
    }

    #[test]
    fn rejects_multiple_with_empty_list() {
        let bad = SAMPLE.replace("answer = [0, 2]", "answer = []");
        let err = parse_quiz_toml(&bad).expect_err("must reject");
        assert!(err.contains("at least one correct option"), "got: {err}");
    }

    #[test]
    fn rejects_multiple_with_out_of_range_index() {
        let bad = SAMPLE.replace("answer = [0, 2]", "answer = [0, 9]");
        let err = parse_quiz_toml(&bad).expect_err("must reject");
        assert!(err.contains("out of range"), "got: {err}");
    }

    #[test]
    fn rejects_single_choice_with_list_answer() {
        let bad = SAMPLE.replace("answer = 1\n", "answer = [0, 2]\n");
        let err = parse_quiz_toml(&bad).expect_err("must reject");
        assert!(err.contains("single_choice needs a single"), "got: {err}");
    }

    #[test]
    fn rejects_multiple_choice_with_scalar_answer() {
        let bad = SAMPLE.replace("answer = [0, 2]", "answer = 0");
        let err = parse_quiz_toml(&bad).expect_err("must reject");
        assert!(
            err.contains("multiple_choice needs answer as a list"),
            "got: {err}"
        );
    }

    const SHORT_QUESTION: &str = r#"
[article]
title = "Open Questions"
slug = "open-questions"
author = "Amiya"
subject = "Physics"
level = "Class 9"
language = "en"
version = 1

[[quizzes]]
id = "quiz-3"
title = "Understanding Newton's First Law"
type = "short_question"

[[quizzes.questions]]
id = "q1"
question = "Why does a passenger move forward when a moving bus suddenly stops?"
introduction = """
Think about Newton's first law of motion
and the concept of inertia.
"""
answer_type = "long_text"
expected_answer = """
When a moving bus suddenly stops, the passenger's
body tends to continue moving forward due to inertia.
"""
explanation = """
This happens because of Newton's first law.
"""

[[quizzes]]
id = "quiz-1"
title = "Scored Quiz"
type = "single_choice"

[[quizzes.questions]]
id = "q2"
question = "Pick one."
options = ["a", "b"]
answer = 0
"#;

    #[test]
    fn parses_optional_section_short_notes() {
        let with_notes = SAMPLE.replace(
            "title = \"Introduction\"\nmarkdown = \"\"\"",
            "title = \"Introduction\"\nshort_notes = \"\"\"\n- Key point one\n- Key point two\n\"\"\"\nmarkdown = \"\"\"",
        );
        let article = parse_quiz_toml(&with_notes).expect("short_notes should parse");
        assert_eq!(
            article.sections[0].short_notes.as_deref().map(str::trim),
            Some("- Key point one\n- Key point two")
        );
        // Sections without short_notes continue to work.
        let without_notes = parse_quiz_toml(SAMPLE).expect("missing short_notes should parse");
        assert_eq!(without_notes.sections[0].short_notes, None);
    }

    #[test]
    fn parses_optional_section_study_short_notes() {
        let with_study = SAMPLE.replace(
            "title = \"Introduction\"\nmarkdown = \"\"\"",
            "title = \"Introduction\"\nstudy_short_notes = \"\"\"\nKey formula: $E = mc^2$\n\"\"\"\nmarkdown = \"\"\"",
        );
        let article = parse_quiz_toml(&with_study).expect("study_short_notes should parse");
        assert!(article.has_study_short_notes());
        assert_eq!(
            article.sections[0].study_notes(),
            Some("Key formula: $E = mc^2$")
        );
        assert_eq!(article.sections[1].study_notes(), None);

        let combined = article.study_short_notes_markdown();
        assert!(combined.contains("Key formula: $E = mc^2$"));
        assert!(combined.contains("## Introduction"));
        // Only study_short_notes are included, not the section body.
        assert!(!combined.contains("Newton's laws explain how objects move"));
        assert!(!combined.contains("Law of Inertia"));

        // Sections without study_short_notes continue to work.
        let without_study = parse_quiz_toml(SAMPLE).expect("missing study notes should parse");
        assert!(!without_study.has_study_short_notes());
        assert_eq!(without_study.study_short_notes_markdown(), "");
    }

    #[test]
    fn study_short_notes_copy_uses_section_markdown() {
        let copied = SAMPLE.replace(
            "title = \"Introduction\"\nmarkdown = \"\"\"",
            "title = \"Introduction\"\nstudy_short_notes_copy = true\nmarkdown = \"\"\"",
        );
        let article = parse_quiz_toml(&copied).expect("study_short_notes_copy should parse");
        assert!(article.has_study_short_notes());
        assert!(
            article.sections[0]
                .study_notes()
                .expect("markdown copied")
                .contains("Newton's laws explain how objects move")
        );
        assert_eq!(article.sections[1].study_notes(), None);

        let combined = article.study_short_notes_markdown();
        assert!(combined.contains("## Introduction"));
        assert!(combined.contains("Newton's laws explain how objects move"));
        // Sections without the flag still don't copy their body.
        assert!(!combined.contains("Law of Inertia"));
    }

    #[test]
    fn study_short_notes_render_to_pdf() {
        let with_study = SAMPLE.replace(
            "title = \"Introduction\"\nmarkdown = \"\"\"",
            "title = \"Introduction\"\nstudy_short_notes = \"\"\"\nKey formula: $E = mc^2$\n\"\"\"\nmarkdown = \"\"\"",
        );
        let article = parse_quiz_toml(&with_study).unwrap();
        let pdf = article.study_short_notes_pdf().expect("PDF should render");
        assert!(pdf.starts_with(b"%PDF"), "unexpected PDF header");
    }

    #[test]
    fn parses_short_question() {
        let article = parse_quiz_toml(SHORT_QUESTION).expect("open ended sample should parse");
        assert_eq!(article.quizzes.len(), 2);
        let quiz = &article.quizzes[0];
        assert!(quiz.is_short_question());
        let q = &quiz.questions[0];
        assert_eq!(q.answer_type.as_deref(), Some("long_text"));
        assert!(q.answer.is_none());
        assert!(q.options.is_empty());
        assert!(q.expected_answer.as_deref().unwrap().contains("inertia"));
        assert_eq!(
            q.explanation.as_deref().unwrap().trim(),
            "This happens because of Newton's first law."
        );
    }

    #[test]
    fn short_question_answer_type_is_optional() {
        let without_type = SHORT_QUESTION.replace("answer_type = \"long_text\"\n", "");
        let article = parse_quiz_toml(&without_type).expect("answer_type is optional");
        assert_eq!(article.quizzes[0].questions[0].answer_type, None);
        assert!(article.quizzes[0].is_short_question());
    }

    #[test]
    fn short_question_questions_are_not_scored() {
        let article = parse_quiz_toml(SHORT_QUESTION).unwrap();
        assert_eq!(article.question_count(), 2);
        assert_eq!(article.scored_question_count(), 1);
    }

    #[test]
    fn rejects_short_question_without_expected_answer() {
        let bad = SHORT_QUESTION.replace(
            "expected_answer = \"\"\"\nWhen a moving bus suddenly stops, the passenger's\nbody tends to continue moving forward due to inertia.\n\"\"\"\n",
            "",
        );
        let err = parse_quiz_toml(&bad).expect_err("must reject");
        assert!(err.contains("expected_answer"), "got: {err}");
    }

    #[test]
    fn rejects_short_question_with_options_or_answer() {
        let mut bad = SHORT_QUESTION.replace(
            "answer_type = \"long_text\"",
            "answer_type = \"long_text\"\noptions = [\"yes\", \"no\"]\nanswer = 0",
        );
        // Make sure the replacement targeted the short-question question only.
        assert!(bad.contains("options = [\"yes\", \"no\"]"));
        let err = parse_quiz_toml(&bad).expect_err("must reject");
        assert!(err.contains("must not have options"), "got: {err}");
        assert!(err.contains("must not have answer"), "got: {err}");
        bad.push('\n');
    }

    #[test]
    fn rejects_unsupported_short_question_answer_type() {
        let bad = SHORT_QUESTION.replace("answer_type = \"long_text\"", "answer_type = \"essay\"");
        let err = parse_quiz_toml(&bad).expect_err("must reject");
        assert!(err.contains("unsupported answer_type"), "got: {err}");
    }

    #[test]
    fn rejects_oversize() {
        let big = "x".repeat(MAX_TOML_BYTES + 1);
        let err = parse_quiz_toml(&big).expect_err("must reject");
        assert!(err.contains("256 KB"), "got: {err}");
    }

    #[test]
    fn markdown_is_sanitized() {
        let html =
            render_markdown("# Title\n\n<script>alert(1)</script>\n\n[x](javascript:alert(1))");
        assert!(!html.contains("<script>"), "script leaked: {html}");
        assert!(html.contains("<h1>"), "heading missing: {html}");
        assert!(!html.contains("javascript:"), "js url leaked: {html}");
    }

    #[test]
    fn shuffle_keeps_exactly_one_correct() {
        let article = parse_quiz_toml(SAMPLE).unwrap();
        let q = &article.quizzes[0].questions[0];
        for _ in 0..50 {
            let shuffled = shuffled_options(q);
            assert_eq!(shuffled.len(), q.options.len());
            assert_eq!(shuffled.iter().filter(|(_, correct)| *correct).count(), 1);
            let correct_text = &shuffled.iter().find(|(_, c)| *c).unwrap().0;
            assert_eq!(
                correct_text,
                &q.options[q.answer.as_ref().unwrap().correct_indexes()[0]]
            );
        }
    }

    #[test]
    fn shuffle_multiple_preserves_correct_count() {
        let article = parse_quiz_toml(SAMPLE).unwrap();
        let q = &article.quizzes[1].questions[0];
        for _ in 0..50 {
            let shuffled = shuffled_options(q);
            assert_eq!(shuffled.len(), q.options.len());
            assert_eq!(shuffled.iter().filter(|(_, correct)| *correct).count(), 2);
            let mut correct_texts: Vec<&String> = shuffled
                .iter()
                .filter(|(_, c)| *c)
                .map(|(text, _)| text)
                .collect();
            correct_texts.sort();
            assert_eq!(correct_texts, vec![&q.options[2], &q.options[0]]);
        }
    }

    fn toml_event(slug: &str, created_at: u64) -> Event {
        EventBuilder::new(QUIZ_TOML_KIND, "content")
            .tag(Tag::parse(["d", slug]).unwrap())
            .custom_created_at(Timestamp::from_secs(created_at))
            .sign_with_keys(&Keys::generate())
            .unwrap()
    }

    #[test]
    fn dedupe_keeps_newest_per_slug() {
        let events = vec![
            toml_event("alpha", 100),
            toml_event("alpha", 200),
            toml_event("beta", 150),
            toml_event("alpha", 50),
        ];
        let mut deduped = dedupe_latest_by_slug(events);
        deduped.sort_by_key(|e| e.created_at.as_secs());
        assert_eq!(deduped.len(), 2);
        assert_eq!(deduped[0].created_at.as_secs(), 150); // beta
        assert_eq!(deduped[1].created_at.as_secs(), 200); // alpha, newest kept
        assert_eq!(tag_slug(&deduped[1]).as_deref(), Some("alpha"));
    }
}

