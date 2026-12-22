//! trafilatura 2.4.0 xpaths.py author expressions, Python functions over `tree.iter()` since 2.4.0 (so document-level
//! siblings of the root are not visited). None of the patterns matches "", a missing attribute never does.
use super::meta_regexes::{
    AUTHOR_CLASS_ANY, AUTHOR_CLASS_GENERIC, AUTHOR_CLASS_SPECIFIC, AUTHOR_DISCARD_CLASS, AUTHOR_DISCARD_ID,
    AUTHOR_ID_ANY, AUTHOR_ID_GENERIC,
};
use crate::dom::Node;
use crate::py::pyre::Pattern;

fn is_one_of(elem: Node, attr: &str, values: &[&str]) -> bool {
    elem.get(attr).is_some_and(|v| values.contains(&v.as_str()))
}

fn contains(elem: Node, attr: &str, needle: &str) -> bool {
    elem.get(attr).is_some_and(|v| v.contains(needle))
}

fn search(elem: Node, attr: &str, pattern: &Pattern) -> bool {
    elem.get(attr).is_some_and(|v| pattern.is_match(&v))
}

/// `_author_specific`.
pub fn author_specific(tree: Node) -> Vec<Node> {
    tree.iter(&["a", "address", "div", "link", "p", "span", "strong", "author"])
        .filter(|&elem| {
            elem.tag() == "author"
                || is_one_of(elem, "rel", &["author"])
                || is_one_of(elem, "id", &["author"])
                || is_one_of(elem, "class", &["author"])
                || is_one_of(elem, "itemprop", &["author name"])
                || is_one_of(elem, "data-testid", &["AuthorCard", "AuthorURL"])
                || search(elem, "class", &AUTHOR_CLASS_SPECIFIC)
        })
        .collect()
}

/// `_author_generic`.
pub fn author_generic(tree: Node) -> Vec<Node> {
    tree.iter(&["a", "div", "h3", "h4", "p", "span"])
        .filter(|&elem| {
            is_one_of(elem, "class", &["byline", "username", "byl", "BBL"])
                || contains(elem, "itemprop", "author")
                || search(elem, "id", &AUTHOR_ID_GENERIC)
                || search(elem, "class", &AUTHOR_CLASS_GENERIC)
        })
        .collect()
}

/// `_author_any`.
pub fn author_any(tree: Node) -> Vec<Node> {
    tree.iter(&["*"])
        .filter(|&elem| {
            contains(elem, "data-component", "Byline")
                || contains(elem, "itemprop", "author")
                || search(elem, "id", &AUTHOR_ID_ANY)
                || search(elem, "class", &AUTHOR_CLASS_ANY)
        })
        .collect()
}

/// `_author_discard`.
pub fn author_discard(tree: Node) -> Vec<Node> {
    tree.iter(&["a", "div", "section", "span"])
        .filter(|&elem| {
            is_one_of(elem, "class", &["title", "date"])
                || search(elem, "id", &AUTHOR_DISCARD_ID)
                || search(elem, "class", &AUTHOR_DISCARD_CLASS)
                || contains(elem, "data-component", "Figure")
        })
        .collect()
}

/// `AUTHOR_XPATHS`.
pub const AUTHOR_XPATHS: [fn(Node) -> Vec<Node>; 3] = [author_specific, author_generic, author_any];
