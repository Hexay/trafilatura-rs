//! trafilatura 2.4.0 xml.py: `delete_element`, `separates_inline` and the plain-text serializer `xmltotxt` /
//! `process_element`, plain text or markdown (element text rendering lives in xml_text, markdown helpers in xml_md
//! and xml_math).
use super::settings::INLINE_CARRIED;
use super::text::{sanitize, text_chars_test};
use super::xml_math::escape_and_convert_math_tree;
use super::xml_md::{collapse_emphasis, merge_adjacent_hi, strip_block_whitespace};
use super::xml_text::{
    append_spaced, append_tail, closes_container, consumes_inline_children, escape_cell, heading_prefix, image_markup,
    item_needs_marker, last_char, list_marker, opens_item, replace_element_text, ListPositions,
};
use crate::dom::{Ctx, Node, Result};
use crate::py;
use crate::trafilatura::xml_unescape::{html5, unescape};
use regex::{Captures, Regex};
use std::borrow::Cow;
use std::sync::LazyLock;

pub(super) const NEWLINE_ELEMS: &[&str] = &["graphic", "head", "lb", "list", "p", "quote", "row", "table"];
const SPECIAL_FORMATTING: &[&str] = &["code", "del", "head", "hi", "ref", "item", "cell"];
pub(super) const SEPARATORS: &[&str] = &[" ", "\n", "|", ""];

/// `_HTML_ENTITY_RE`.
static HTML_ENTITY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"&(#(?:[0-9]+|[xX][0-9a-fA-F]+);|[A-Za-z][A-Za-z0-9]+;)").expect("valid pattern"));

/// `delete_element`: remove with children; with `keep_tail` the tail joins the previous element or parent text.
pub fn delete_element(ctx: &Ctx, element: Node, keep_tail: bool) -> Result<()> {
    let Some(parent) = element.parent() else { return Ok(()) };
    if keep_tail {
        if let Some(tail) = element.tail().filter(|t| !t.is_empty()) {
            match element.prev() {
                None => parent.set_text(Some(&(parent.text().unwrap_or_default() + &tail)))?,
                Some(prev) => prev.set_tail(Some(&(prev.tail().unwrap_or_default() + &tail)))?,
            }
        }
    }
    parent.remove(ctx, element)
}

/// `separates_inline`: a line break before inline content.
pub fn separates_inline(el: Node) -> bool {
    el.tag() == "lb" && el.next().is_some_and(|n| INLINE_CARRIED.contains(&n.tag()))
}

fn truthy(s: &Option<String>) -> bool {
    s.as_deref().is_some_and(|s| !s.is_empty())
}

fn is_space_char(s: &str) -> bool {
    s.chars().next().is_some_and(py::is_space)
}

/// `process_element`; `fmt` is include_formatting.
#[allow(clippy::too_many_arguments)]
pub fn process_element(
    ctx: &Ctx,
    el: Node,
    out: &mut Vec<String>,
    fmt: bool,
    in_cell: bool,
    in_item: bool,
    positions: &mut ListPositions,
    quote_body: bool,
) -> Result<()> {
    let tag = el.tag();
    if tag == "quote" && fmt && !in_cell && !in_item && !quote_body && el.get("rend").as_deref() != Some("pre") {
        return process_quote(ctx, el, out, positions);
    }
    let in_cell = in_cell || tag == "cell";
    let in_item = in_item || tag == "item";
    let newline_elem = NEWLINE_ELEMS.contains(&tag);
    if tag == "cell" && el.prev().is_none() {
        out.push("| ".into());
    }
    let last = last_char(out);
    if newline_elem && !in_cell && !in_item && !SEPARATORS.contains(&last) {
        out.push("\n".into());
    } else if matches!(tag, "head" | "p" | "quote" | "table")
        && !is_space_char(last)
        && !SEPARATORS.contains(&last)
        && (truthy(&el.text()) || el.is_empty() || el.child(0).is_some_and(|c| c.tag() != "lb"))
    {
        out.push(" ".into());
    }
    let consumes = consumes_inline_children(el);
    let renders_inline = truthy(&el.text()) || consumes;
    if tag == "item" && !in_cell && item_needs_marker(el)? {
        out.push(list_marker(el, fmt, positions));
    }
    if renders_inline && (tag != "item" || consumes || text_chars_test(el.text().as_deref())) {
        out.push(escape_cell(&replace_element_text(ctx, el, fmt, in_cell)?, in_cell));
    } else if fmt && tag == "head" && !in_cell && !el.is_empty() {
        out.push(format!("{} ", heading_prefix(el)));
    }
    if tag == "list" && in_item && !matches!(last_char(out), "\n" | "") {
        out.push("\n".into());
    }
    if !consumes {
        for child in el.children() {
            process_element(ctx, child, out, fmt, in_cell, in_item, positions, false)?;
        }
    }
    if !renders_inline {
        if tag == "graphic" {
            out.push(escape_cell(&image_markup(el, fmt), in_cell));
            if let Some(t) = el.tail().filter(|t| !t.is_empty()) {
                out.push(escape_cell(&format!(" {}", py::strip(&t)), in_cell));
            }
        } else if newline_elem {
            if tag == "row" {
                let cells = el.findall("cell");
                if cells.iter().any(|c| c.get("role").as_deref() == Some("head")) {
                    out.push(format!("\n|{}\n", "---|".repeat(cells.len())));
                }
            } else if !in_cell && !(tag == "lb" && in_item && opens_item(el)) {
                out.push("\n".into());
            }
        } else if tag != "cell" && tag != "item" {
            // whitespace-only tails only matter inside cells
            if in_cell || text_chars_test(el.tail().as_deref()) {
                append_tail(el, out, in_cell, in_item, fmt, positions);
            }
            return Ok(());
        }
    }
    let last_in_item = in_item && closes_container(el, "item");
    let last_in_cell = in_cell && closes_container(el, "cell");
    if newline_elem && !in_cell && !in_item {
        out.push(if fmt && tag != "row" { "\n\u{2424}\n" } else { "\n" }.into());
    } else if tag == "cell" {
        out.push(" | ".into());
    } else if (tag == "head" || tag == "item") && in_cell && !last_in_cell {
        append_spaced(out, " ");
    } else if !SPECIAL_FORMATTING.contains(&tag) && !last_in_item && !last_in_cell {
        append_spaced(out, " ");
    }
    if tag != "graphic" {
        append_tail(el, out, in_cell, in_item, fmt, positions);
    }
    if last_in_item && !in_cell {
        out.push("\n".into());
    }
    Ok(())
}

/// `_process_quote`: the quote rendered on its own, each line marked with '>', its tail kept outside.
fn process_quote(ctx: &Ctx, el: Node, out: &mut Vec<String>, positions: &mut ListPositions) -> Result<()> {
    if !matches!(last_char(out), "\n" | "") {
        out.push("\n".into());
    }
    let tail = el.tail();
    el.set_tail(None)?;
    let mut quoted = Vec::new();
    process_element(ctx, el, &mut quoted, true, false, false, positions, true)?;
    el.set_tail(tail.as_deref())?;
    let quoted = quoted.concat();
    let mut lines: Vec<String> = Vec::new();
    for line in py::splitlines(&quoted).filter(|l| !l.is_empty()) {
        if !line.trim_matches('\u{2424}').is_empty() {
            lines.push(format!("> {line}"));
        } else if lines.last().is_some_and(|l| l != ">") {
            lines.push(">".into());
        }
    }
    while lines.last().is_some_and(|l| l == ">") {
        lines.pop();
    }
    out.push(lines.join("\n"));
    out.push("\n\u{2424}\n".into());
    append_tail(el, out, false, false, true, positions);
    Ok(())
}

/// `_unescape_text`: complete entities only, an unknown name stays literal.
fn unescape_text(text: &str) -> Cow<'_, str> {
    if !text.contains('&') {
        return Cow::Borrowed(text);
    }
    HTML_ENTITY.replace_all(text, |c: &Captures| {
        if c[1].starts_with('#') {
            unescape(&c[0])
        } else {
            html5(&c[1]).unwrap_or(&c[0]).to_owned()
        }
    })
}

/// The entity decoding pass of `xmltotxt`; a text without a complete entity is left as it is (Python assigns it back).
fn unescape_tree(tree: Node) -> Result<()> {
    for el in tree.iter(&[]) {
        if let Some(Cow::Owned(t)) = el.text().as_deref().map(unescape_text) {
            el.set_text(Some(&t))?;
        }
        if let Some(Cow::Owned(t)) = el.tail().as_deref().map(unescape_text) {
            el.set_tail(Some(&t))?;
        }
        if el.tag() == "graphic" {
            for attribute in ["title", "alt"] {
                if let Some(Cow::Owned(v)) = el.get(attribute).as_deref().map(unescape_text) {
                    el.set(attribute, Some(&v))?;
                }
            }
        }
    }
    Ok(())
}

/// `xmltotxt(xmloutput, include_formatting)`: entities decoded, then the markdown passes, all on a copy.
pub fn xmltotxt(ctx: &Ctx, xmloutput: Node, include_formatting: bool) -> Result<String> {
    let xmloutput = xmloutput.deep_copy(ctx);
    unescape_tree(xmloutput)?;
    if include_formatting {
        escape_and_convert_math_tree(xmloutput)?;
        collapse_emphasis(ctx, xmloutput, &[])?;
        merge_adjacent_hi(ctx, xmloutput)?;
        strip_block_whitespace(xmloutput)?;
    }
    let mut out = Vec::new();
    process_element(ctx, xmloutput, &mut out, include_formatting, false, false, &mut ListPositions::new(), false)?;
    Ok(sanitize(&out.concat(), true, false).unwrap_or_default())
}
