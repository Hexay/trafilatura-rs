//! trafilatura 2.4.0 settings.py `Document.clean_and_trim`, the last step of `extract_metadata`: every str, list or
//! dict slot is coerced to its type (a str, or a list of str for categories and tags), trimmed and deduplicated.
use super::json_metadata_authors::normalize_authors;
use super::text::line_processing;
use crate::dom::{Error, Result};
use crate::py;
use crate::py::case::is_cased;
use crate::py::value::Value;
use crate::trafilatura::document::Document;
use crate::trafilatura::xml_unescape::unescape;

const MAX_LEN: usize = 10000;

#[derive(Clone, Copy, PartialEq)]
enum Slot {
    Text,
    /// url, image, hostname: already decoded, entity-like query parameters stay literal.
    Url,
    /// `LIST_SLOTS`.
    List,
    Author,
}

/// `_trim_value`.
fn trim_value(slot: Slot, value: &Value) -> Option<String> {
    let mut value = value.as_str()?.to_owned();
    if py::len(&value) > MAX_LEN {
        value = format!("{}…", value.chars().take(MAX_LEN - 1).collect::<String>());
    }
    if slot != Slot::Url {
        value = unescape(&value);
    }
    line_processing(&value, false, false)
}

/// `str.casefold()` where it is the per-character `lower()` plus the foldings listed here; other cased
/// characters beyond Latin (with IPA and fullwidth), Greek, Cyrillic, Armenian, Georgian and Roman numerals are
/// left to Python.
/// `harness casefold` + harness/diff_casefold.py check every code point against each supported Python.
pub fn casefold(s: &str) -> Result<String> {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{df}' => out.push_str("ss"),
            // final sigma, long s, micro sign
            '\u{3c2}' => out.push('\u{3c3}'),
            '\u{17f}' => out.push('s'),
            '\u{b5}' => out.push('\u{3bc}'),
            c if c.is_ascii() => out.push(c.to_ascii_lowercase()),
            // ordinal indicators are cased without a mapping; "Ãª" is mojibake for "ê"
            c if !is_cased(c) || matches!(c, '\u{aa}' | '\u{ba}') => out.push(c),
            '\u{587}' => out.push_str("\u{565}\u{582}"),
            '\u{c0}'..='\u{2af}'
            | '\u{2160}'..='\u{217f}'
            | '\u{ff21}'..='\u{ff5a}'
            | '\u{386}'..='\u{3ce}'
            | '\u{400}'..='\u{52f}'
            | '\u{531}'..='\u{586}'
            | '\u{10d0}'..='\u{10ff}'
            | '\u{1e00}'..='\u{1eff}'
                if !matches!(
                    c,
                    '\u{149}' | '\u{1f0}' | '\u{390}' | '\u{3b0}' | '\u{1e96}'..='\u{1e9b}' | '\u{1e9e}'
                ) =>
            {
                out.extend(c.to_lowercase());
            }
            _ => return Err(Error::Unsupported("str.casefold() outside the stable range".into())),
        }
    }
    Ok(out)
}

/// The slot's values, trimmed, without empty ones and duplicates.
fn trimmed_values(slot: Slot, value: &Value) -> Vec<String> {
    let items = match value {
        Value::List(items) => items.as_slice(),
        other => std::slice::from_ref(other),
    };
    let mut out: Vec<String> = Vec::new();
    for item in items.iter().filter_map(|v| trim_value(slot, v)).filter(|c| !c.is_empty()) {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

fn clean_slot(slot: Slot, value: &mut Value) -> Result<()> {
    if !matches!(value, Value::Str(_) | Value::List(_) | Value::Dict(_)) {
        return Ok(());
    }
    let cleaned = trimmed_values(slot, value);
    let is_list = matches!(value, Value::List(_));
    *value = match slot {
        Slot::List if cleaned.len() < 2 => Value::List(cleaned.into_iter().map(Value::Str).collect()),
        Slot::List => {
            // regardless of case, the first spelling stays
            let mut seen = Vec::new();
            let mut unique = Vec::new();
            for item in cleaned {
                let folded = casefold(&item)?;
                if !seen.contains(&folded) {
                    seen.push(folded);
                    unique.push(Value::Str(item));
                }
            }
            Value::List(unique)
        }
        Slot::Author if is_list => {
            let mut authors = None;
            for name in &cleaned {
                authors = normalize_authors(authors.as_deref(), name)?;
            }
            authors.map_or(Value::None, Value::Str)
        }
        _ => cleaned.into_iter().next().map_or(Value::None, Value::Str),
    };
    Ok(())
}

/// `Document.clean_and_trim`.
pub fn clean_and_trim(doc: &mut Document) -> Result<()> {
    let slots = [
        (Slot::Text, &mut doc.title),
        (Slot::Author, &mut doc.author),
        (Slot::Url, &mut doc.url),
        (Slot::Url, &mut doc.hostname),
        (Slot::Text, &mut doc.description),
        (Slot::Text, &mut doc.sitename),
        (Slot::Text, &mut doc.date),
        (Slot::List, &mut doc.categories),
        (Slot::List, &mut doc.tags),
        (Slot::Text, &mut doc.fingerprint),
        (Slot::Text, &mut doc.id),
        (Slot::Text, &mut doc.license),
        (Slot::Text, &mut doc.raw_text),
        (Slot::Text, &mut doc.language),
        (Slot::Url, &mut doc.image),
        (Slot::Text, &mut doc.pagetype),
        (Slot::Text, &mut doc.filedate),
    ];
    for (slot, value) in slots {
        clean_slot(slot, value)?;
    }
    Ok(())
}
