//! Markdown-to-PDF conversion for study notes via `mdxport`.
//!
//! We use mdxport's frontmatter/conversion/template stages and compile the
//! resulting Typst document to PDF in memory. This mirrors
//! `mdxport::markdown_to_pdf` without its temp-file round-trip, which does
//! not work on wasm or mobile sandboxes.

use mdxport::{
    compose_document, convert_markdown_to_typst, split_frontmatter, ConvertOptions, Options,
};

use crate::typst_engine::compile_typst_to_pdf;

pub(crate) fn markdown_to_pdf(markdown: &str, options: &Options) -> Result<Vec<u8>, String> {
    let parsed = split_frontmatter(markdown).map_err(|e| format!("frontmatter: {e}"))?;
    let converted = convert_markdown_to_typst(
        &parsed.body,
        &parsed.frontmatter,
        &ConvertOptions {
            title_override: options.title.clone(),
            author_override: options.author.clone(),
            lang_override: options.lang.clone(),
            force_toc: options.toc,
        },
    )
    .map_err(|e| format!("convert: {e}"))?;

    // tex2typst maps \xrightarrow / \xleftarrow to bare `xrightarrow` /
    // `xleftarrow` calls, which are not Typst math. Use labelled arrows.
    let body = patch_arrow_commands(&converted.body);

    let typst_source = if let Some(ref custom) = options.custom_template {
        mdxport::template::compose_document_with_custom(
            custom,
            converted.title.as_deref(),
            &converted.authors,
            &converted.lang,
            converted.toc,
            &body,
        )
    } else {
        compose_document(
            options.style,
            converted.title.as_deref(),
            &converted.authors,
            &converted.lang,
            converted.toc,
            &body,
        )
    };

    compile_typst_to_pdf(&typst_source)
}

/// Replace `xrightarrow` / `xleftarrow` tokens with valid Typst labelled arrows.
fn patch_arrow_commands(typst: &str) -> String {
    fn replace_token(input: &str, token: &str, replacement: &str) -> String {
        let mut out = String::with_capacity(input.len());
        let mut rest = input;
        while let Some(pos) = rest.find(token) {
            let before = rest[..pos].chars().next_back();
            let after = rest[pos + token.len()..].chars().next();
            let is_ident = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
            out.push_str(&rest[..pos]);
            if is_ident(before) || is_ident(after) {
                out.push_str(token);
            } else {
                out.push_str(replacement);
            }
            rest = &rest[pos + token.len()..];
        }
        out.push_str(rest);
        out
    }
    let out = replace_token(typst, "xrightarrow", "-->^");
    replace_token(&out, "xleftarrow", "<--^")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_xrightarrow_to_typst_arrow() {
        let out = patch_arrow_commands(r#"a xrightarrow "Electric Current" b"#);
        assert_eq!(out, r#"a -->^ "Electric Current" b"#);
        let out = patch_arrow_commands("xleftarrow xmyxrightarrow");
        assert_eq!(out, "<--^ xmyxrightarrow");
    }
}
