//! trafilatura 2.4.0 declared language: metadata.py `extract_language` and utils.py `language_code`.
use crate::dom::Node;
use crate::py;

/// utils.py `language_code` of a str (None for any other type): the first ISO 639-1 code of a declared language
/// ("en-US", "fr_FR", "de, en").
pub fn language_code(value: &str) -> Option<String> {
    value.split(|c: char| py::is_space(c) || matches!(c, ',' | ';')).find_map(|part| {
        let code = part.split(['-', '_']).next().unwrap_or_default();
        // str.lower(): the Kelvin sign is the only non-ASCII character with an ASCII lowercase
        let code: String = code.chars().map(|c| if c == '\u{212a}' { 'k' } else { c.to_ascii_lowercase() }).collect();
        (code.len() == 2 && code.bytes().all(|b| b.is_ascii_lowercase())).then_some(code)
    })
}

fn code_of(value: Option<String>) -> Option<String> {
    value.as_deref().and_then(language_code)
}

/// The `content` of the metas whose `attr` is `name` in any case (no letter of the names used has a non-ASCII
/// character lowercasing to it).
fn declared<'a>(metas: &'a [Node], attr: &'a str, name: &'a str) -> impl Iterator<Item = Option<String>> + 'a {
    metas.iter().filter(move |m| m.get(attr).is_some_and(|v| v.eq_ignore_ascii_case(name))).map(|m| m.get("content"))
}

/// `extract_language`: `<html lang>`, then the content-language metas, then og:locale.
pub fn extract_language(tree: Node) -> Option<String> {
    if let Some(code) = tree.iter(&["html"]).find_map(|elem| code_of(elem.get("lang"))) {
        return Some(code);
    }
    let metas: Vec<Node> = tree.iter(&["meta"]).collect();
    for content in declared(&metas, "http-equiv", "content-language").chain(declared(&metas, "property", "og:locale")) {
        if let Some(code) = code_of(content) {
            return Some(code);
        }
    }
    None
}
