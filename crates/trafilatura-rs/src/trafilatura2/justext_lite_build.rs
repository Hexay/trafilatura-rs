//! trafilatura 2.4.0 justext_lite.py output side: `_build` and `tidy_spacing`.
use super::justext_lite::Piece;
use super::justext_lite_classify::normalize;
use super::utils::{invalid_xml_char, lstrip};
use crate::dom::{html_element, Ctx, Node, Result};
use crate::py;

const IMAGE_ATTRIBUTES: &[&str] = &["src", "alt", "title", "width", "height"];

fn valid_xml(text: &str) -> String {
    text.chars().filter(|c| !invalid_xml_char(*c)).collect()
}

fn kept_attribute(tag: &str, key: &str) -> bool {
    match tag {
        "a" => key == "href",
        "img" => IMAGE_ATTRIBUTES.contains(&key) || key.starts_with("data-src"),
        _ => false,
    }
}

/// `_build`: a `p` holding the block's inline markup; code blocks keep their text only.
pub fn build(ctx: &Ctx, text: &str, kind: &str, pieces: Vec<Piece>) -> Result<Node> {
    let block = html_element(ctx, "p")?;
    if kind == "code" {
        block.set_text(Some(&valid_xml(text)))?;
        return Ok(block);
    }
    let mut stack = vec![block];
    for piece in pieces {
        let cur = *stack.last().expect("inline elements close in the block that reopened them");
        match piece {
            Piece::Close => {
                stack.pop();
            }
            Piece::Text(text) => {
                let text = valid_xml(&text);
                match cur.child(-1) {
                    Some(last) => last.set_tail(Some(&format!("{}{text}", last.tail().unwrap_or_default())))?,
                    None => cur.set_text(Some(&format!("{}{text}", cur.text().unwrap_or_default())))?,
                }
            }
            Piece::Open(node) => {
                let tag = node.tag();
                let elem = cur.sub_element(tag)?;
                for (key, value) in node.attrs() {
                    if !value.is_empty() && kept_attribute(tag, &key) {
                        elem.set(&key, Some(&valid_xml(&value)))?;
                    }
                }
                stack.push(elem);
            }
        }
    }
    Ok(block)
}

#[derive(Clone, Copy)]
enum Slot {
    Text(Node),
    Tail(Node),
}

impl Slot {
    fn get(self) -> String {
        match self {
            Slot::Text(n) => n.text(),
            Slot::Tail(n) => n.tail(),
        }
        .unwrap_or_default()
    }

    fn set(self, value: &str) -> Result<()> {
        match self {
            Slot::Text(n) => n.set_text(Some(value)),
            Slot::Tail(n) => n.set_tail(Some(value)),
        }
    }
}

/// The text and tail of each element in `iterwalk` start/end order.
fn slots(elem: Node, out: &mut Vec<Slot>) {
    out.push(Slot::Text(elem));
    for child in elem.children().into_iter().filter(|c| c.is_element()) {
        slots(child, out);
    }
    out.push(Slot::Tail(elem));
}

/// `tidy_spacing`: whitespace collapsed across the element boundaries of a block, as in its plain text.
pub fn tidy_spacing(block: Node) -> Result<()> {
    let mut order = Vec::new();
    slots(block, &mut order);
    let (mut space, mut last): (bool, Option<Slot>) = (true, None);
    for slot in order {
        let value = slot.get();
        if value.is_empty() {
            continue;
        }
        let mut value = normalize(&value);
        if space {
            match last.map(|l| (l, l.get())) {
                // a line break after a space, the space goes
                Some((l, prev)) if value.starts_with('\n') && prev.ends_with(' ') => {
                    l.set(prev.trim_end_matches(' '))?
                }
                _ => value = lstrip(&value).to_owned(),
            }
        }
        slot.set(&value)?;
        if let Some(c) = value.chars().last() {
            (space, last) = (py::is_space(c), Some(slot));
        }
    }
    if let Some(l) = last {
        l.set(l.get().trim_end_matches(py::is_space))?;
    }
    Ok(())
}
