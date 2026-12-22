//! trafilatura 2.4.0 justext_lite.py: paragraph classification by length, link density and context.
use super::justext_lite_build::build;
use super::justext_lite_classify::{classify, normalize, revise, Class};
use super::utils::lstrip;
use super::xpaths::BASIC_CLEAN_XPATH;
use crate::dom::{Ctx, Node, Result};
use crate::py;
use std::collections::HashSet;

const PARAGRAPH_TAGS: &[&str] = &[
    "body",
    "blockquote",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "div",
    "dl",
    "dt",
    "fieldset",
    "form",
    "legend",
    "optgroup",
    "option",
    "p",
    "pre",
    "select",
    "table",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ol",
    "ul",
    "li",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "address",
    "article",
    "aside",
    "details",
    "dialog",
    "dir",
    "figcaption",
    "figure",
    "footer",
    "header",
    "hgroup",
    "hr",
    "main",
    "menu",
    "nav",
    "section",
    "summary",
];
const SKIP: &[&str] = &["head", "marquee", "textarea", "iframe", "noembed", "noframes", "dialog"];
const HIDDEN: &str = r"display\s*:\s*none";
const KEEP_HIDDEN: &str = "faq|accordion|collaps";
pub const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];
const INLINE: &[&str] = &[
    "a", "b", "strong", "i", "em", "u", "kbd", "samp", "tt", "var", "sub", "sup", "code", "del", "s", "strike", "img",
];
const LIST_TAGS: &[&str] = &["ol", "ul", "dl"];

/// A content block: its kind (`p`, `code`, `quote`, `ol`, `ul` or a heading tag), the number of its outermost
/// list (0 outside lists) and an element holding its inline markup.
pub struct Block {
    pub kind: &'static str,
    pub list_id: usize,
    pub elem: Node,
}

/// What a block is made of, in document order.
pub enum Piece {
    Text(String),
    Open(Node),
    Close,
}

/// `_skip`: subtrees left out of the text.
fn skip(tag: &str, elem: Node) -> bool {
    if SKIP.contains(&tag) {
        return true;
    }
    if tag == "noscript" {
        return elem.is_empty() && lstrip(&elem.text().unwrap_or_default()).starts_with('<');
    }
    if tag == "html" || tag == "body" {
        return false;
    }
    if matches!(elem.get("role").unwrap_or_default().to_lowercase().as_str(), "dialog" | "alertdialog") {
        return true;
    }
    let Some(style) = elem.get("style").filter(|s| !s.is_empty()) else { return false };
    let names = format!("{} {}", elem.get("class").unwrap_or_default(), elem.get("id").unwrap_or_default());
    py::re::search(HIDDEN, true, &style) && !py::re::search(KEEP_HIDDEN, true, &names)
}

/// `_kind`.
fn kind(stack: &[&'static str]) -> &'static str {
    if let Some(last) = stack.last().filter(|t| HEADINGS.contains(t)) {
        return last;
    }
    if stack.contains(&"pre") {
        "code"
    } else if stack.iter().any(|t| ["li", "dd", "dt"].contains(t)) {
        stack.iter().find(|t| ["ol", "ul"].contains(t)).copied().unwrap_or("ul")
    } else if stack.contains(&"blockquote") {
        "quote"
    } else {
        "p"
    }
}

#[derive(Default)]
struct Walk {
    blocks: Vec<(String, &'static str, usize, Vec<Piece>)>,
    classes: Vec<Class>,
    nodes: Vec<Piece>,
    /// Inline elements open at the current position, and at the start of the current block.
    inline: Vec<Node>,
    opened: Vec<Node>,
    stack: Vec<&'static str>,
    lists: Vec<usize>,
    link_chars: usize,
    in_link: bool,
    list_count: usize,
}

impl Walk {
    fn close(&mut self) {
        if !self.nodes.is_empty() {
            let nodes = std::mem::take(&mut self.nodes);
            let texts = nodes.iter().filter_map(|n| if let Piece::Text(t) = n { Some(t.as_str()) } else { None });
            let raw: String = texts.collect();
            let kind = kind(&self.stack);
            let text = if kind == "code" {
                raw.trim_start_matches(['\r', '\n']).trim_end_matches(py::is_space).to_owned()
            } else {
                normalize(py::strip(&raw))
            };
            if !text.is_empty() {
                self.classes.push(classify(&text, self.link_chars, self.stack.contains(&"select")));
                let pieces = self.opened.iter().map(|&e| Piece::Open(e)).chain(nodes).collect();
                self.blocks.push((text, kind, self.lists.first().copied().unwrap_or(0), pieces));
            }
            self.link_chars = 0;
        }
        self.opened = self.inline.clone();
    }

    fn start(&mut self, elem: Node) {
        let tag = elem.tag();
        if PARAGRAPH_TAGS.contains(&tag) {
            self.close();
            self.stack.push(tag);
            if LIST_TAGS.contains(&tag) {
                self.list_count += 1;
                self.lists.push(self.list_count);
            }
        } else if tag == "br" {
            self.nodes.push(Piece::Text(if self.stack.contains(&"pre") { "\n" } else { " " }.into()));
        } else if INLINE.contains(&tag) {
            self.nodes.push(Piece::Open(elem));
            self.inline.push(elem);
            self.in_link |= tag == "a";
        }
        self.text(elem.text());
    }

    fn end(&mut self, elem: Node) {
        let tag = elem.tag();
        if PARAGRAPH_TAGS.contains(&tag) {
            self.close();
            self.stack.pop();
            if LIST_TAGS.contains(&tag) {
                self.lists.pop();
            }
        } else if INLINE.contains(&tag) {
            self.nodes.push(Piece::Close);
            self.inline.pop();
            self.in_link &= tag != "a";
        }
        self.text(elem.tail());
    }

    fn text(&mut self, text: Option<String>) {
        let Some(text) = text.filter(|t| !t.is_empty()) else { return };
        if text.chars().all(py::is_space) && !self.stack.contains(&"pre") {
            self.nodes.push(Piece::Text(" ".into()));
            return;
        }
        if self.in_link {
            self.link_chars += py::len(&normalize(&text));
        }
        self.nodes.push(Piece::Text(text));
    }
}

enum Event {
    Start(Node),
    End(Node),
}

/// `extract_paragraphs`: the tree split into text blocks at block-level tags, those classified as content returned.
pub fn extract_paragraphs(ctx: &Ctx, root: Node) -> Result<Vec<Block>> {
    let dropped: HashSet<Node> = root.xpath_nodes(BASIC_CLEAN_XPATH)?.into_iter().collect();
    let mut walk = Walk::default();
    let mut pending = vec![Event::Start(root)];
    while let Some(event) = pending.pop() {
        match event {
            // comments and processing instructions only carry a tail
            Event::Start(node) if !node.is_element() => walk.text(node.tail()),
            Event::Start(elem) if elem != root && (dropped.contains(&elem) || skip(elem.tag(), elem)) => {
                walk.nodes.push(Piece::Text(" ".into()));
                walk.text(elem.tail());
            }
            Event::Start(elem) => {
                walk.start(elem);
                pending.push(Event::End(elem));
                pending.extend(elem.children().into_iter().rev().map(Event::Start));
            }
            Event::End(elem) => walk.end(elem),
        }
    }
    walk.close();
    revise(&mut walk.classes);
    let content = walk.blocks.into_iter().zip(walk.classes).filter(|(_, cls)| *cls == Class::Good);
    content
        .map(|((text, kind, list_id, pieces), _)| {
            let elem = build(ctx, &text, kind, pieces)?;
            Ok(Block { kind, list_id, elem })
        })
        .collect()
}
