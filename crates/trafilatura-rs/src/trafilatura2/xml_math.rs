//! trafilatura 2.4.0 xml.py math handling of the markdown serializer: `_escape_and_convert_math_tree` escapes the
//! prose and rewrites LaTeX delimiters to `$`, stepping over formulas (`_MATH_SPAN_RE`). The regexes are matched by
//! hand.
use super::xml_md::{escape_inline_specials, hi_marker};
use crate::dom::{Node, Result};
use crate::py;

fn at(text: &str, pos: usize, lit: &str) -> bool {
    text[pos..].starts_with(lit)
}

/// `\\\[(.+?)\\\]` (DOTALL) at `pos` with `(?<!\S)` before it: the match end.
fn block_math_at(text: &str, pos: usize) -> Option<usize> {
    if !at(text, pos, "\\[") || text[..pos].chars().next_back().is_some_and(|c| !py::is_space(c)) {
        return None;
    }
    let inner = pos + 2;
    let first = text[inner..].chars().next()?;
    text[inner + first.len_utf8()..].find("\\]").map(|i| inner + first.len_utf8() + i + 2)
}

/// `\\\((.+?)\\\)` (no DOTALL) at `pos`: the match end.
fn inline_math_at(text: &str, pos: usize) -> Option<usize> {
    if !at(text, pos, "\\(") {
        return None;
    }
    let inner = pos + 2;
    let first = text[inner..].chars().next().filter(|&c| c != '\n')?;
    let rest = inner + first.len_utf8();
    let close = rest + text[rest..].find("\\)")?;
    (!text[rest..close].contains('\n')).then_some(close + 2)
}

/// `_DOLLAR_MATH` at `pos`: the match end. Neither body can hold a `$`, so the first one after the opening is the
/// only candidate for the closing delimiter.
fn dollar_math_at(text: &str, pos: usize) -> Option<usize> {
    if !at(text, pos, "$") || text[..pos].ends_with(['\\', '$']) {
        return None;
    }
    let rest = &text[pos + 1..];
    if let Some(body) = rest.strip_prefix('$') {
        // `\$\$[^$]+?\$\$`; the `$...$` alternative cannot start on "$$"
        let close = body.find('$').filter(|&i| i > 0 && body[i..].starts_with("$$"))?;
        return Some(pos + 2 + close + 2);
    }
    rest.chars().next().filter(|&c| !py::is_space(c))?;
    let close = rest.find('$')?;
    let body = &rest[..close];
    let last = body.chars().next_back()?;
    if body.contains('\n') || py::is_space(last) || last == '\\' {
        return None;
    }
    if rest[close + 1..].chars().next().is_some_and(|c| py::is_word(c) || c == '(' || c == '{') {
        return None;
    }
    Some(pos + 1 + close + 1)
}

/// Rewrite each non-overlapping match of `matcher` (scanning left to right) with `repl(inner)`.
fn sub_math(text: &str, matcher: fn(&str, usize) -> Option<usize>, repl: impl Fn(&str) -> String) -> String {
    let mut out = String::new();
    let (mut last, mut pos) = (0, 0);
    while pos < text.len() {
        if let Some(end) = matcher(text, pos) {
            out.push_str(&text[last..pos]);
            out.push_str(&repl(&text[pos + 2..end - 2]));
            last = end;
            pos = end;
        } else {
            pos += text[pos..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out.push_str(&text[last..]);
    out
}

/// `_convert_math`: LaTeX delimiters to `$$`/`$`; spans already in `$` notation have none and stay as they are.
fn convert_math(text: &str) -> String {
    let text = sub_math(text, block_math_at, |m| format!("\n$$\n{}\n$$\n", py::strip(m)));
    sub_math(&text, inline_math_at, |m| format!("${m}$"))
}

/// `_escape_and_convert_math`: prose escaped, math spans (`_MATH_SPAN_RE`) converted.
fn escape_and_convert_math(text: &str) -> String {
    if !text.contains(['\\', '$']) {
        return escape_inline_specials(text);
    }
    let mut out = String::new();
    let (mut last, mut pos) = (0, 0);
    while pos < text.len() {
        let span = block_math_at(text, pos).or_else(|| inline_math_at(text, pos)).or_else(|| dollar_math_at(text, pos));
        match span {
            Some(end) => {
                out.push_str(&escape_inline_specials(&text[last..pos]));
                out.push_str(&convert_math(&text[pos..end]));
                last = end;
                pos = end;
            }
            None => pos += text[pos..].chars().next().map_or(1, char::len_utf8),
        }
    }
    out.push_str(&escape_inline_specials(&text[last..]));
    out
}

fn is_code(el: Node) -> bool {
    el.tag() == "code" || (el.tag() == "hi" && hi_marker(&el.get("rend").unwrap_or_default()) == Some("`"))
}

/// `_escape_and_convert_math_tree`: texts and tails rewritten in place, code subtrees left verbatim.
pub fn escape_and_convert_math_tree(el: Node) -> Result<()> {
    if is_code(el) {
        return Ok(());
    }
    if let Some(t) = el.text().filter(|t| !t.is_empty()) {
        el.set_text(Some(&escape_and_convert_math(&t)))?;
    }
    for child in el.children() {
        escape_and_convert_math_tree(child)?;
        if let Some(t) = child.tail().filter(|t| !t.is_empty()) {
            child.set_tail(Some(&escape_and_convert_math(&t)))?;
        }
    }
    Ok(())
}
