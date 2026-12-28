#![allow(non_snake_case)]

use std::collections::HashSet;

use dioxus::prelude::*;
use dioxus_free_icons::{icons::hi_outline_icons::{HiChevronDown, HiChevronLeft, HiChevronUp, HiMenuAlt1}, Icon};

use api::quiz::{render_markdown, shuffled_options, ArticlePart, Question, Quiz, QuizArticle};
use api::quiz_typst::render_typst;
use api::use_file_saver;

const QUIZ_CSS: Asset = asset!("/assets/styling/quiz.css");

/// Renders any pending KaTeX math elements on the page, retrying until the
/// KaTeX script has loaded. Safe to call repeatedly: already-rendered
/// elements are skipped. Exposed as `window.__renderQuizMath` so components
/// whose HTML is replaced dynamically can re-run it after a re-render.
const RENDER_MATH_JS: &str = r#"
(function() {
    function renderMath() {
        if (!window.katex) {
            if (!window.__quizMathRetrying) {
                window.__quizMathRetrying = true;
                setTimeout(function() {
                    window.__quizMathRetrying = false;
                    renderMath();
                }, 100);
            }
            return;
        }
        document.querySelectorAll('[data-math-style]').forEach(function(el) {
            if (el.dataset.katexRendered === 'true') return;
            var display = el.getAttribute('data-math-style') === 'display';
            katex.render(el.textContent, el, { displayMode: display, throwOnError: false });
            el.dataset.katexRendered = 'true';
        });
    }
    window.__renderQuizMath = renderMath;
    renderMath();
})();
"#;

/// How authored text fragments (sections, notes, questions, options) are
/// decoded before rendering: Markdown via comrak, or Typst via `typst-html`.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ContentEncoding {
    #[default]
    Markdown,
    Typst,
}

/// Renders Markdown source as sanitized HTML.
///
/// All HTML goes through `api::quiz::render_markdown` (comrak with
/// `unsafe_: false`, then ammonia) before injection — never render raw
/// strings here, the source may come from untrusted relays.
///
/// LaTeX math delimiters ($...$, $$...$$, \(...\), \[...\]) are converted
/// by comrak to elements with `data-math-style` attributes. KaTeX renders
/// them client-side.
#[component]
pub fn Markdown(source: String) -> Element {
    let html = render_markdown(&source);
    rsx! {
        document::Link { rel: "stylesheet", href: QUIZ_CSS }
        document::Stylesheet { href: "https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.css" }
        document::Script { src: "https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.js" }
        div { class: "quiz-prose", dangerous_inner_html: "{html}" }
        script { {RENDER_MATH_JS} }
    }
}

/// Renders Typst source as sanitized HTML.
///
/// All HTML goes through `api::quiz_typst::render_typst` (Typst 0.15.1 HTML
/// export, then ammonia) before injection. Typst math is emitted as MathML.
#[component]
pub fn TypstContent(source: String) -> Element {
    let html = render_typst(&source);
    rsx! {
        document::Link { rel: "stylesheet", href: QUIZ_CSS }
        div { class: "quiz-prose", dangerous_inner_html: "{html}" }
    }
}

/// Renders a text fragment with the selected encoding.
#[component]
pub fn RichText(source: String, #[props(default)] encoding: ContentEncoding) -> Element {
    match encoding {
        ContentEncoding::Markdown => rsx! {
            Markdown { source }
        },
        ContentEncoding::Typst => rsx! {
            TypstContent { source }
        },
    }
}

/// One quiz question: shuffled options, lock-on-submit, instant feedback.
///
/// Single-answer questions behave like radio buttons; multi-answer
/// (`multiple_choice`) questions use checkboxes — toggle any number of
/// options and submit. Scoring is exact-match: the selected set must
/// equal the set of correct options.
#[component]
fn QuizQuestion(
    question: Question,
    correct: Signal<usize>,
    answered: Signal<usize>,
    #[props(default)] encoding: ContentEncoding,
) -> Element {
    let introduction = question
        .introduction
        .clone()
        .filter(|s| !s.trim().is_empty());
    let explanation = question
        .explanation
        .clone()
        .filter(|s| !s.trim().is_empty());
    let question_text = question.question.clone();
    let is_multiple = question
        .answer
        .as_ref()
        .is_some_and(|answer| answer.is_multiple());
    let options = use_signal(move || shuffled_options(&question));
    let mut selected = use_signal(HashSet::<usize>::new);
    let mut submitted = use_signal(|| false);
    let is_submitted = submitted();

    // Toggling a checkbox changes the marker glyph inside the option's
    // `dangerous_inner_html`, which replaces the DOM node and discards the
    // KaTeX-rendered content. Re-run math rendering after the update.
    use_effect(move || {
        let _ = selected();
        let _ = submitted();
        if encoding == ContentEncoding::Markdown {
            document::eval(RENDER_MATH_JS);
        }
    });

    let correct_set: HashSet<usize> = options()
        .iter()
        .enumerate()
        .filter(|(_, (_, is_correct))| *is_correct)
        .map(|(i, _)| i)
        .collect();

    let was_correct = is_submitted && selected() == correct_set;

    let submit_correct_set = correct_set.clone();
    let submit = move |_| {
        if submitted() || selected().is_empty() {
            return;
        }
        submitted.set(true);
        answered.set(answered() + 1);
        if selected() == submit_correct_set {
            correct.set(correct() + 1);
        }
    };

    rsx! {
        div { class: "border-t border-gray-100 dark:border-gray-800 pt-4 mt-4 first:border-t-0 first:pt-0 first:mt-0",
            if let Some(intro) = introduction {
                RichText { source: intro, encoding }
            }
            p { class: "text-sm font-medium text-gray-900 dark:text-gray-100 mb-3",
                RichText { source: question_text, encoding }
            }
            if is_multiple && !is_submitted {
                p { class: "text-xs text-gray-500 dark:text-gray-400 mb-2", "Select all that apply." }
            }

            div { class: "space-y-2",
                for (i, (text, is_correct)) in options().iter().enumerate() {
                    {
                        let chosen = selected().contains(&i);
                        let missed = is_submitted && *is_correct && !chosen;
                        let cls = if is_submitted && *is_correct && chosen {
                            "w-full text-left text-sm px-3 py-2 rounded-lg border bg-green-50 dark:bg-green-950 border-green-400 dark:border-green-700 text-green-800 dark:text-green-300 font-medium"
                        } else if missed {
                            "w-full text-left text-sm px-3 py-2 rounded-lg border border-dashed border-green-500 bg-green-50/50 dark:bg-green-950/50 text-green-800 dark:text-green-300"
                        } else if is_submitted && chosen && !*is_correct {
                            "w-full text-left text-sm px-3 py-2 rounded-lg border bg-red-50 dark:bg-red-950 border-red-400 dark:border-red-700 text-red-800 dark:text-red-300 font-medium"
                        } else if chosen {
                            "w-full text-left text-sm px-3 py-2 rounded-lg border bg-purple-50 dark:bg-purple-950 border-purple-500 text-gray-900 dark:text-gray-100 font-medium"
                        } else {
                            "w-full text-left text-sm px-3 py-2 rounded-lg border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-800 text-gray-900 dark:text-gray-100 hover:border-purple-300 dark:hover:border-purple-800"
                        };
                        let letter = (b'A' + i as u8) as char;
                        let idx = i;
                        // Render option markdown, injecting the marker (letter for
                        // single choice, checkbox for multiple choice) inside the
                        // first <p> tag so paragraph structure is preserved and the
                        // marker appears on the same line as the option text.
                        let option_html = match encoding {
                            ContentEncoding::Markdown => render_markdown(&text),
                            ContentEncoding::Typst => render_typst(&text),
                        };
                        let option_html = if option_html.starts_with("<p>") {
                            let marker_span = if is_multiple {
                                format!(
                                    r#"<span class="font-semibold mr-2">{}</span>"#,
                                    if chosen { "☑" } else { "☐" },
                                )
                            } else {
                                format!(r#"<span class="font-semibold mr-2">{letter}.</span>"#)
                            };
                            format!("<p>{marker_span}{}</p>", &option_html[3..])
                        } else if option_html.starts_with("<") {
                            let marker_span = if is_multiple {
                                format!(
                                    r#"<span class="font-semibold mr-2">{}</span>"#,
                                    if chosen { "☑" } else { "☐" },
                                )
                            } else {
                                format!(r#"<span class="font-semibold mr-2">{letter}.</span>"#)
                            };
                            format!("<p>{marker_span}{}</p>", &option_html[1..])
                        } else {
                            let marker_span = if is_multiple {
                                format!(
                                    r#"<span class="font-semibold mr-2">{}</span>"#,
                                    if chosen { "☑" } else { "☐" },
                                )
                            } else {
                                format!(r#"<span class="font-semibold mr-2">{letter}.</span>"#)
                            };
                            format!("<p>{marker_span}{}</p>", option_html)
                        };
                        rsx! {
                            button {
                                class: cls,
                                disabled: is_submitted,
                                onclick: move |_| {
                                    if submitted() {
                                        return;
                                    }
                                    if is_multiple {
                                        let mut current = selected();
                                        if current.contains(&idx) {
                                            current.remove(&idx);
                                        } else {
                                            current.insert(idx);
                                        }
                                        selected.set(current);
                                    } else {
                                        selected.set(HashSet::from([idx]));
                                    }
                                },
                                // Inline option text (with marker inside first <p>)
                                span { dangerous_inner_html: "{option_html}" }
                                if missed {
                                    span { class: "ml-2 text-xs italic", "(correct answer)" }
                                }
                            }
                        }
                    }
                }
            }
            if !is_submitted {
                div { class: "mt-3",
                    button {
                        class: "bg-purple-600 hover:bg-purple-500 disabled:opacity-50 disabled:cursor-not-allowed text-white rounded-lg px-4 py-2 text-sm font-medium transition-colors",
                        disabled: selected().is_empty(),
                        onclick: submit,
                        if is_multiple {
                            "Submit answers"
                        } else {
                            "Submit answer"
                        }
                    }
                }
            } else {
                div { class: if was_correct { "mt-3 text-sm text-green-700 dark:text-green-300 bg-green-50 dark:bg-green-950 border border-green-200 dark:border-green-900 rounded-lg p-3" } else { "mt-3 text-sm text-red-700 dark:text-red-300 bg-red-50 dark:bg-red-950 border border-red-200 dark:border-red-900 rounded-lg p-3" },
                    if was_correct {
                        "✓ Correct!"
                    } else if is_multiple {
                        "✗ Not quite — the correct answers are highlighted above."
                    } else {
                        "✗ Not quite — the correct answer is highlighted above."
                    }
                }
                if let Some(expl) = explanation {
                    div { class: "mt-3 text-sm text-gray-800 dark:text-gray-200 bg-gray-50 dark:bg-gray-800 border border-gray-200 dark:border-gray-700 rounded-lg p-3",
                        RichText { source: expl, encoding }
                    }
                }
            }
        }
    }
}

/// One free-form, ungraded short-question question: optional introduction,
/// question text, a response field (long or short text), and a "Show answer"
/// toggle that reveals the expected answer and explanation as Markdown.
///
/// Short-question quizzes do not touch the shared score/progress signals.
#[component]
fn ShortQuestion(question: Question, #[props(default)] encoding: ContentEncoding) -> Element {
    let introduction = question
        .introduction
        .clone()
        .filter(|s| !s.trim().is_empty());
    let explanation = question
        .explanation
        .clone()
        .filter(|s| !s.trim().is_empty());
    let expected_answer = question
        .expected_answer
        .clone()
        .filter(|s| !s.trim().is_empty());
    let question_text = question.question.clone();
    let is_short = question.answer_type.as_deref().map(str::trim) == Some("short_text");
    let mut response = use_signal(String::new);
    let mut show_answer = use_signal(|| false);

    rsx! {
        div { class: "border-t border-gray-100 dark:border-gray-800 pt-4 mt-4 first:border-t-0 first:pt-0 first:mt-0",
            if let Some(intro) = introduction {
                RichText { source: intro, encoding }
            }
            p { class: "text-sm font-medium text-gray-900 dark:text-gray-100 mb-3",
                RichText { source: question_text, encoding }
            }
            if is_short {
                input {
                    class: "w-full text-sm bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 focus:outline-none focus:ring-2 focus:ring-purple-600",
                    placeholder: "Type your answer…",
                    value: "{response}",
                    oninput: move |e| response.set(e.value()),
                }
            } else {
                textarea {
                    class: "w-full text-sm bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 resize-y focus:outline-none focus:ring-2 focus:ring-purple-600",
                    rows: "4",
                    placeholder: "Type your answer…",
                    value: "{response}",
                    oninput: move |e| response.set(e.value()),
                }
            }
            div { class: "mt-3",
                button {
                    class: "bg-purple-600 hover:bg-purple-500 text-white rounded-lg px-4 py-2 text-sm font-medium transition-colors",
                    onclick: move |_| show_answer.set(!show_answer()),
                    if show_answer() {
                        "Hide answer"
                    } else {
                        "Show answer"
                    }
                }
            }
            if show_answer() {
                div { class: "mt-3 space-y-3",
                    if let Some(expected) = expected_answer {
                        div { class: "text-sm text-gray-800 dark:text-gray-200 bg-green-50 dark:bg-green-950 border border-green-200 dark:border-green-900 rounded-lg p-3",
                            p { class: "text-xs font-semibold uppercase tracking-wide text-green-700 dark:text-green-300 mb-1",
                                "Answer"
                            }
                            RichText { source: expected, encoding }
                        }
                    }
                    if let Some(expl) = explanation {
                        div { class: "text-sm text-gray-800 dark:text-gray-200 bg-gray-50 dark:bg-gray-800 border border-gray-200 dark:border-gray-700 rounded-lg p-3",
                            p { class: "text-xs font-semibold uppercase tracking-wide text-gray-500 dark:text-gray-400 mb-1",
                                "Explanation"
                            }
                            RichText { source: expl, encoding }
                        }
                    }
                }
            }
        }
    }
}

/// One quiz: title + its questions, feeding shared score signals for
/// choice-based questions. Short-question quizzes render ungraded questions.
#[component]
pub fn QuizBlock(
    quiz: Quiz,
    correct: Signal<usize>,
    answered: Signal<usize>,
    #[props(default)] encoding: ContentEncoding,
) -> Element {
    let is_short_question = quiz.is_short_question();
    rsx! {
        div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-5 mb-6",
            h2 { class: "text-base font-semibold text-gray-900 dark:text-gray-100 mb-2",
                "{quiz.title}"
            }
            if is_short_question {
                for question in quiz.questions.clone() {
                    ShortQuestion { key: "{question.id}", question: question.clone(), encoding }
                }
            } else {
                for question in quiz.questions.clone() {
                    QuizQuestion {
                        key: "{question.id}",
                        question: question.clone(),
                        correct,
                        answered,
                        encoding,
                    }
                }
            }
        }
    }
}

/// Full article body: header metadata, Markdown sections, quizzes, and a
/// score summary once every question is answered.
///
/// Remount (via `key` from the parent) to reset quiz state — e.g. when
/// navigating to a different article or editing the upload preview.
#[component]
pub fn ArticleBody(
    article: QuizArticle,
    #[props(default)] study_notes_href: Option<String>,
    #[props(default)] encoding: ContentEncoding,
) -> Element {
    let correct = use_signal(|| 0usize);
    let answered = use_signal(|| 0usize);
    let total = article.scored_question_count();
    let meta = article.article.clone();
    let saver = use_file_saver();
    let mut download_error = use_signal(|| Option::<String>::None);
    let download_name = format!("{}.toml", meta.slug);
    let has_download = !article.raw_toml.is_empty();
    let download_toml = {
        let saver = saver.clone();
        let download_name = download_name.clone();
        let raw_toml = article.raw_toml.clone();
        move |_| match saver.save(&download_name, "text/plain", raw_toml.as_bytes()) {
            Ok(()) => download_error.set(None),
            Err(e) => download_error.set(Some(e)),
        }
    };

    let mut parts: Vec<Element> = Vec::with_capacity(article.sections.len() + article.quizzes.len());
    let mut section_idx = 0usize;
    let mut quiz_idx = 0usize;
    for part in article.ordered_parts() {
        match part {
            ArticlePart::Section(_) => {
                let section = &article.sections[section_idx];
                let section_id = format!("sec-{section_idx}");
                let short_notes = section
                    .short_notes
                    .clone()
                    .filter(|s| !s.trim().is_empty());
                parts.push(rsx! {
                    div {
                        class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-2xl p-5 mb-6",
                        key: "section-{section_idx}",
                        id: section_id,
                        h2 { class: "text-base font-semibold text-gray-900 dark:text-gray-100 mb-2",
                            "{section.title}"
                        }
                        if let Some(notes) = short_notes {
                            div { class: "mb-4 rounded-lg border border-purple-200 dark:border-purple-900 bg-purple-50 dark:bg-purple-950/50 px-4 py-2",
                                RichText { source: notes, encoding }
                            }
                        }
                        RichText { source: section.markdown.clone(), encoding }
                    }
                });
                section_idx += 1;
            }
            ArticlePart::Quiz(_) => {
                let quiz = &article.quizzes[quiz_idx];
                let quiz_id = format!("quiz-{quiz_idx}");
                parts.push(rsx! {
                    div { key: "quiz-{quiz.id}", id: quiz_id,
                        QuizBlock { quiz: quiz.clone(), correct, answered, encoding }
                    }
                });
                quiz_idx += 1;
            }
        }
    }

    rsx! {
        div {
            div { class: "mb-8",
                div { class: "flex items-start justify-between gap-3 mb-2",
                    h1 { class: "text-2xl font-bold text-gray-900 dark:text-gray-100",
                        "{meta.title}"
                    }
                    div { class: "flex items-center gap-2 shrink-0",
                        if let Some(href) = study_notes_href {
                            Link {
                                class: "text-xs font-medium px-2.5 py-1.5 rounded-lg border border-gray-200 dark:border-gray-700 text-gray-700 dark:text-gray-300 bg-gray-50 dark:bg-gray-800 hover:bg-gray-100 dark:hover:bg-gray-700 transition-colors",
                                to: href,
                                "Study notes"
                            }
                        }
                        if has_download {
                            button {
                                class: "text-xs font-medium px-2.5 py-1.5 rounded-lg border border-purple-200 dark:border-purple-900 text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 hover:bg-purple-100 dark:hover:bg-purple-900 transition-colors",
                                onclick: download_toml,
                                "Download TOML"
                            }
                        }
                    }
                }
                div { class: "flex gap-1.5 flex-wrap text-xs",
                    span { class: "px-2 py-0.5 bg-purple-100 dark:bg-purple-900/30 text-purple-700 dark:text-purple-300 rounded-full",
                        "{meta.subject}"
                    }
                    span { class: "px-2 py-0.5 bg-purple-100 dark:bg-purple-900/30 text-purple-700 dark:text-purple-300 rounded-full",
                        "{meta.level}"
                    }
                    span { class: "px-2 py-0.5 bg-gray-100 dark:bg-gray-800 text-gray-600 dark:text-gray-400 rounded-full",
                        "{meta.language}"
                    }
                    span { class: "px-2 py-0.5 bg-gray-100 dark:bg-gray-800 text-gray-600 dark:text-gray-400 rounded-full",
                        "by {meta.author}"
                    }
                }
            }

            if let Some(err) = download_error() {
                p { class: "text-sm text-red-700 dark:text-red-300 bg-red-50 dark:bg-red-950 border border-red-200 dark:border-red-900 rounded-lg p-3 mb-4",
                    "{err}"
                }
            }

            {parts.into_iter()}

            if total > 0 {
                if answered() >= total {
                    {
                        let pct = if total == 0 { 0 } else { correct() * 100 / total };
                        rsx! {
                            div { class: "bg-purple-50 dark:bg-purple-950 border border-purple-200 dark:border-purple-900 rounded-2xl p-5 mb-8 text-center",
                                p { class: "text-lg font-semibold text-purple-900 dark:text-purple-100",
                                    "You scored {correct()} out of {total} ({pct}%)"
                                }
                                p { class: "text-sm text-purple-700 dark:text-purple-300 mt-1",
                                    if pct == 100 {
                                        "Perfect score — excellent work!"
                                    } else if pct >= 60 {
                                        "Good effort — review the explanations above for the ones you missed."
                                    } else {
                                        "Keep studying the sections above and try again."
                                    }
                                }
                            }
                        }
                    }
                } else {
                    p { class: "text-sm text-gray-500 dark:text-gray-400 mb-8",
                        "Progress: {answered()} of {total} answered · {correct()} correct"
                    }
                }
            }
        }
    }
}

/// Sections and quizzes in document order, paired with the DOM id each part
/// renders under (see [`ArticleBody`]), so nav clicks can scroll to them.
fn chapter_entries(article: &QuizArticle) -> Vec<(String, String, bool)> {
    let mut entries = Vec::new();
    for part in article.ordered_parts() {
        match part {
            ArticlePart::Section(i) => entries.push((
                format!("sec-{i}"),
                article.sections[i].title.clone(),
                false,
            )),
            ArticlePart::Quiz(i) => entries.push((
                format!("quiz-{i}"),
                article.quizzes[i].title.clone(),
                true,
            )),
        }
    }
    entries
}

/// Smooth-scrolls the browser to the element with `id`.
fn scroll_to(id: &str) {
    let js = format!(
        "document.getElementById('{id}').scrollIntoView({{behavior:'smooth', block:'start'}});"
    );
    document::eval(&js);
}

/// Left-side chapter navigation for a quiz article: every section and quiz in
/// article order; clicking an entry scrolls to it. Quizzes hidden by default.
/// The pane is draggable to resize its width. Hover entries to see a tooltip
/// with the full title.
#[component]
pub fn ChapterNav(
    article: QuizArticle,
    open: bool,
    nav_width: Signal<f32>,
    onclose: EventHandler<()>,
) -> Element {
    let entries = chapter_entries(&article);
    let mut show_quizzes = use_signal(|| false);
    let visible: Vec<_> = if show_quizzes() {
        entries.clone()
    } else {
        entries.into_iter().filter(|(_, _, is_quiz)| !is_quiz).collect()
    };
    let mut dragging = use_signal(|| false);
    let mut start_x = use_signal(|| 0.0);
    let mut start_width = use_signal(|| 200.0);

    let aside_base = if open {
        "fixed inset-y-0 left-0 z-20 border-r border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 p-4 overflow-y-auto overscroll-y-contain"
    } else {
        "hidden"
    };

    let quiz_label = if show_quizzes() { "Hide quizs" } else { "Show quizs" };

    let start_drag = move |e: Event<MouseData>| {
        dragging.set(true);
        start_x.set(e.client_coordinates().x as f32);
        start_width.set(nav_width());
    };
    let start_drag_touch = move |e: Event<TouchData>| {
        dragging.set(true);
        if let Some(touch) = e.touches().first() {
            start_x.set(touch.client_coordinates().x as f32);
        }
        start_width.set(nav_width());
    };
    let do_drag = move |e: Event<MouseData>| {
        if dragging() {
            let dx = e.client_coordinates().x as f32 - start_x();
            let w = f32::clamp(start_width() + dx, 150.0, 600.0);
            nav_width.set(w);
        }
    };
    let do_drag_touch = move |e: Event<TouchData>| {
        if dragging() {
            if let Some(touch) = e.touches().first() {
                let dx = touch.client_coordinates().x as f32 - start_x();
                let w = f32::clamp(start_width() + dx, 150.0, 600.0);
                nav_width.set(w);
            }
        }
    };
    let end_drag = move |_: Event<MouseData>| {
        dragging.set(false);
    };
    let end_drag_touch = move |_: Event<TouchData>| {
        dragging.set(false);
    };

    rsx! {
        aside { class: aside_base, style: format!("width: {:.0}px", nav_width()),
            div { class: "sticky top-0 z-10 bg-white dark:bg-gray-900",
                button {
                    class: "w-full flex items-center justify-center text-xs text-gray-500 dark:text-gray-400 hover:text-gray-800 dark:hover:text-gray-200 transition-colors mb-3 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-800",
                    onclick: move |_| onclose.call(()),
                    Icon {
                        width: 16,
                        height: 16,
                        fill: "currentColor",
                        icon: HiChevronLeft,
                        class: "w-4 h-4",
                    }
                }
                h2 { class: "text-xs font-semibold text-gray-500 dark:text-gray-400 uppercase tracking-wide mb-3",
                    "Chapters"
                }
                button {
                    class: "w-full flex justify-end text-xs text-purple-600 dark:text-purple-400 hover:underline mb-3",
                    onclick: move |_| show_quizzes.set(!show_quizzes()),
                    if show_quizzes() {
                        Icon {
                            width: 16,
                            height: 16,
                            fill: "currentColor",
                            icon: HiChevronUp,
                            class: "w-4 h-4 mr-1",
                        }
                    } else {
                        Icon {
                            width: 16,
                            height: 16,
                            fill: "currentColor",
                            icon: HiChevronDown,
                            class: "w-4 h-4 mr-1",
                        }
                    }
                    span { "{quiz_label}" }
                }
            }
            div {
                class: "absolute right-2 top-0 bottom-0 w-2 bg-gray-400 dark:bg-gray-500 hover:bg-gray-300 dark:hover:bg-gray-400 cursor-ew-resize z-[30] select-none border-l border-gray-300 dark:border-gray-700 touch-none",
                onmousedown: start_drag,
                ontouchstart: start_drag_touch,
            }
            div { class: "space-y-1",
                for (id, label, is_quiz) in visible {
                    button {
                        class: "w-full flex items-center gap-2 text-left text-sm text-gray-700 dark:text-gray-300 rounded-lg px-2 py-1.5 hover:bg-gray-100 dark:hover:bg-gray-800 transition-colors",
                        onclick: move |_| scroll_to(&id),
                        title: "{label}",
                        if is_quiz {
                            span { class: "text-xs font-medium text-purple-600 dark:text-purple-400 shrink-0",
                                "Quiz"
                            }
                        }
                        span { class: "truncate", "{label}" }
                    }
                }
            }
        }
        if dragging() {
            div {
                class: "fixed inset-0 z-[60] cursor-ew-resize select-none touch-none",
                onmousemove: do_drag,
                ontouchmove: do_drag_touch,
                onmouseup: end_drag,
                ontouchend: end_drag_touch,
            }
        }
    }
}
