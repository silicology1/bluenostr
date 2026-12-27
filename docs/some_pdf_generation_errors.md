The PDF failed because its unable to convert \xrightarrow and \xleftarrow

This patch is added. 


```rust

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
```
