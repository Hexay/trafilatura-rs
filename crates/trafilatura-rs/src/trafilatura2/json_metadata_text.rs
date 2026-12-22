//! trafilatura 2.4.0 json_metadata.py on JSON-LD text and strings: `normalize_json`, `normalize_json_values` and the
//! regex fallback for unparsable data (`extract_json_parse_error`).
use super::json_metadata_authors::normalize_authors;
use super::meta_regexes::{JSON_CATEGORY, JSON_STRING, JSON_TYPE};
use crate::dom::Result;
use crate::py::pyre::{group, Pattern};
use crate::py::value::Value;
use crate::trafilatura::document::Document;
use crate::trafilatura::json_metadata::{is_plausible_sitename, JSON_OGTYPE_SCHEMA};
use crate::trafilatura::meta_regexes::{
    HTML_STRIP_TAGS, JSON_AUTHOR_1, JSON_AUTHOR_2, JSON_AUTHOR_REMOVE, JSON_HEADLINE, JSON_NAME, JSON_PUBLISHER,
    JSON_UNICODE_REPLACE,
};
use crate::trafilatura::text::trim;
use crate::trafilatura::xml_unescape::unescape;

/// `extract_json_author`: names from the first non-empty group of each match.
fn extract_json_author(elemtext: &str, pattern: &Pattern) -> Result<Option<String>> {
    let mut text = elemtext.to_owned();
    let mut authors: Option<String> = None;
    while let Some(caps) = pattern.search(&text) {
        let name = (1..caps.len()).find_map(|i| group(&caps, i).filter(|g| !g.is_empty()));
        let Some(name) = name.filter(|n| n.contains(' ')) else { break };
        authors = normalize_authors(authors.as_deref(), name)?;
        text = pattern.sub_with(&text, 1, |_| String::new());
    }
    Ok(authors.filter(|a| !a.is_empty()))
}

/// The strings of a `[...]` body matched by JSON_TYPE or JSON_CATEGORY.
fn list_strings<'t>(body: Option<&'t str>) -> Vec<&'t str> {
    JSON_STRING.findall(body.unwrap_or_default())
}

/// `extract_json_parse_error`.
pub fn extract_json_parse_error(elem: &str, metadata: &mut Document) -> Result<()> {
    let element_text_author = JSON_AUTHOR_REMOVE.sub(elem, "");
    let mut author = extract_json_author(&element_text_author, &JSON_AUTHOR_1)?;
    if author.is_none() {
        author = extract_json_author(&element_text_author, &JSON_AUTHOR_2)?;
    }
    if let Some(author) = author {
        metadata.author = Value::Str(author);
    }
    // first known value of the first @type
    if let Some(m) = JSON_TYPE.search(elem) {
        let values = group(&m, 1).map_or_else(|| list_strings(group(&m, 2)), |value| vec![value]);
        for value in values {
            let candidate = normalize_json(&value.to_lowercase());
            if JSON_OGTYPE_SCHEMA.contains(&candidate.as_str()) {
                metadata.pagetype = Value::Str(candidate);
                break;
            }
        }
    }
    if elem.contains("\"publisher\"") {
        if let Some(m) = JSON_PUBLISHER.search(elem) {
            let name = group(&m, 1).unwrap_or("");
            if !name.contains(',') {
                let candidate = Value::Str(normalize_json(name));
                if is_plausible_sitename(metadata, &candidate, None)? {
                    metadata.sitename = candidate;
                }
            }
        }
    }
    // a string or a list, an empty list keeps earlier values
    if let Some(m) = JSON_CATEGORY.search(elem) {
        let section = group(&m, 1).filter(|section| !section.is_empty());
        let categories = section.map_or_else(|| list_strings(group(&m, 2)), |section| vec![section]);
        if !categories.is_empty() {
            metadata.categories = Value::List(categories.into_iter().map(|c| Value::Str(normalize_json(c))).collect());
        }
    }
    for (key, pattern) in [("\"name\"", &JSON_NAME), ("\"headline\"", &JSON_HEADLINE)] {
        if elem.contains(key) && !metadata.title.truthy() {
            if let Some(m) = pattern.search(elem) {
                metadata.title = Value::Str(normalize_json(group(&m, 1).unwrap_or("")));
                break;
            }
        }
    }
    Ok(())
}

/// `normalize_json`.
pub fn normalize_json(string: &str) -> String {
    let mut s = string.to_owned();
    if s.contains('\\') {
        s = s.replace("\\n", "").replace("\\r", "").replace("\\t", "");
        s = JSON_UNICODE_REPLACE.sub_with(&s, 0, |caps| {
            let code = u32::from_str_radix(group(caps, 1).expect("hex group"), 16).expect("hex");
            // `unescape_json_string` drops the surrogates right after
            char::from_u32(code).map(String::from).unwrap_or_default()
        });
        s = unescape(&s);
    }
    trim(&HTML_STRIP_TAGS.sub(&s, ""))
}

/// `normalize_json_values`: every string of a parsed JSON value without markup, with entities decoded, trimmed.
/// `unescape_json_string` is `unescape` here: `py::json` leaves input with a lone surrogate to Python.
pub fn normalize_json_values(value: Value) -> Value {
    match value {
        Value::Str(s) => Value::Str(trim(&unescape(&HTML_STRIP_TAGS.sub(&s, "")))),
        Value::List(items) => Value::List(items.into_iter().map(normalize_json_values).collect()),
        Value::Dict(items) => Value::Dict(items.into_iter().map(|(k, v)| (k, normalize_json_values(v))).collect()),
        other => other,
    }
}
