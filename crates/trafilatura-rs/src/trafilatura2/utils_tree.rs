//! trafilatura 2.4.0 utils.py helpers on a tree: `copy_clean_tree`, `sanitize_tree` and `document_base_url`.
use super::text::sanitize;
use super::utils::invalid_xml_char;
use crate::dom::{Ctx, Error, Node, Result};
use crate::hooks::Hooks;
use crate::py;
use crate::py::urllib::urlsplit;
use crate::trafilatura::links::fix_relative_urls_v15;

const FORMATTING_PROTECTED: &[&str] = &["cell", "head", "hi", "item", "p", "quote", "ref", "td"];
const SPACING_PROTECTED: &[&str] = &["code", "pre"];

fn valid_xml(text: Option<String>) -> Option<String> {
    let text = text.filter(|t| t.contains(invalid_xml_char))?;
    Some(text.chars().filter(|c| !invalid_xml_char(*c)).collect())
}

/// `copy_clean_tree` after its copy: comments, processing instructions and invalid XML characters removed.
pub fn clean_tree_copy(ctx: &Ctx, tree: Node) -> Result<Node> {
    tree.strip_comments(ctx)?;
    for elem in tree.iter(&[]) {
        if let Some(text) = valid_xml(elem.text()) {
            elem.set_text(Some(&text))?;
        }
        if let Some(tail) = valid_xml(elem.tail()) {
            elem.set_tail(Some(&tail))?;
        }
    }
    Ok(tree)
}

/// `sanitize_tree`: text and tails sanitized; attributes with a colon go (no prefix is declared in these trees).
pub fn sanitize_tree(tree: Node) -> Result<Node> {
    for elem in tree.iter(&[]) {
        let parent_tag = elem.parent().map_or("", |p| p.tag());
        let within = |tags: &[&str]| tags.contains(&elem.tag()) || tags.contains(&parent_tag);
        let preserve = within(SPACING_PROTECTED);
        let trailing = within(FORMATTING_PROTECTED) || preserve;
        for (key, _) in elem.attrs().into_iter().filter(|(k, _)| k.contains(':')) {
            elem.pop_attr(&key);
        }
        if let Some(text) = elem.text().filter(|t| !t.is_empty()) {
            elem.set_text(sanitize(&text, preserve, trailing).as_deref())?;
        }
        if let Some(tail) = elem.tail().filter(|t| !t.is_empty()) {
            elem.set_tail(sanitize(&tail, preserve, trailing).as_deref())?;
        }
    }
    Ok(tree)
}

/// `document_base_url`: the first `<base href>` joined with the page URL, else the page URL.
pub fn document_base_url(hooks: &dyn Hooks, tree: Node, url: Option<&str>) -> Result<Option<String>> {
    let page = url.map(str::to_owned);
    let Some(href) = tree.iter(&["base"]).find_map(|e| e.get("href")) else { return Ok(page) };
    let href = py::strip(&href);
    let base = match url.filter(|u| !u.is_empty()) {
        Some(url) => match fix_relative_urls_v15(hooks, url, href) {
            Err(Error::Value(_)) => String::new(),
            fixed => fixed?,
        },
        None => href.to_owned(),
    };
    // a URL the native urlsplit leaves to Python may also be one Python rejects
    let parts = urlsplit(&base).ok_or_else(|| Error::Unsupported("urlsplit of the base URL".into()))?;
    let absolute = matches!(parts.scheme.as_str(), "http" | "https") && !parts.netloc.is_empty();
    Ok(if absolute { Some(base) } else { page })
}
