//! trafilatura 2.4.0 output_format="xml": `determine_returnstring`'s last cleaning, xml.py `strip_double_tags`,
//! `remove_empty_elements`, `clean_attributes`, `meta_items` and `build_xml_output`. Serialization is 1.11's.
use super::text::text_chars_test;
use super::utils_tree::sanitize_tree;
use super::xml::{delete_element, separates_inline};
use super::xml_text::replace_element_text;
use crate::dom::{Ctx, Error, Node, Result};
use crate::py::value::Value;
use crate::trafilatura::document::Document;
use crate::trafilatura::xml_output::reparse_xml;

const NESTING_WHITELIST: &[&str] = &["cell", "figure", "item", "note", "quote"];
const WITH_ATTRIBUTES: &[&str] = &["cell", "row", "del", "graphic", "head", "hi", "item", "list", "ref"];
const XML_VALID_ATTRS: &[&str] = &["alt", "rend", "role", "src", "target", "title"];

/// `META_ATTRIBUTES` with the document's values, in order.
pub(super) fn meta_fields(doc: &Document) -> [(&'static str, &Value); 16] {
    [
        ("title", &doc.title),
        ("author", &doc.author),
        ("url", &doc.url),
        ("hostname", &doc.hostname),
        ("description", &doc.description),
        ("sitename", &doc.sitename),
        ("date", &doc.date),
        ("categories", &doc.categories),
        ("tags", &doc.tags),
        ("fingerprint", &doc.fingerprint),
        ("id", &doc.id),
        ("license", &doc.license),
        ("language", &doc.language),
        ("image", &doc.image),
        ("pagetype", &doc.pagetype),
        ("filedate", &doc.filedate),
    ]
}

/// `meta_items`: the non-empty META_ATTRIBUTES as strings, lists joined with ";".
pub(super) fn meta_items(doc: &Document) -> Result<Vec<(&'static str, String)>> {
    let uncaught = || Error::Unsupported("uncaught TypeError in ';'.join".into());
    let mut out = Vec::new();
    for (name, value) in meta_fields(doc) {
        let rendered = match value {
            _ if !value.truthy() => continue,
            Value::Str(s) => s.clone(),
            Value::List(items) => {
                let strs: Option<Vec<&str>> = items.iter().map(Value::as_str).collect();
                strs.ok_or_else(uncaught)?.join(";")
            }
            _ => return Err(uncaught()),
        };
        out.push((name, rendered));
    }
    Ok(out)
}

/// `clean_attributes`: source attributes go, a code block keeps its language.
pub(super) fn clean_attributes(tree: Node) -> Result<Node> {
    for elem in tree.iter(&["*"]) {
        if WITH_ATTRIBUTES.contains(&elem.tag()) {
            for (name, _) in elem.attrs().into_iter().filter(|(k, _)| !XML_VALID_ATTRS.contains(&k.as_str())) {
                elem.pop_attr(&name);
            }
            continue;
        }
        let language = if elem.tag() == "code" { elem.get("rend").filter(|r| !r.is_empty()) } else { None };
        elem.clear_attrs();
        if let Some(language) = language {
            elem.set("rend", Some(&language))?;
        }
    }
    Ok(tree)
}

/// `is_padding_cell`: an empty cell keeping the following values of its row in their columns.
fn is_padding_cell(el: Node) -> Result<bool> {
    match el.parent() {
        Some(p) if el.tag() == "cell" => Ok(text_chars_test(Some(&p.itertext(true)?.concat()))),
        _ => Ok(false),
    }
}

/// `keeps_empty`.
fn keeps_empty(el: Node) -> Result<bool> {
    Ok(match el.parent() {
        None => true,
        Some(parent) => el.tag() == "graphic" || parent.tag() == "code" || separates_inline(el) || is_padding_cell(el)?,
    })
}

fn is_blank(s: Option<String>) -> bool {
    s.is_none_or(|s| s.is_empty())
}

/// `merge_with_parent` (include_formatting=False).
fn merge_with_parent(ctx: &Ctx, element: Node) -> Result<()> {
    let Some(parent) = element.parent() else { return Ok(()) };
    let mut full_text = replace_element_text(ctx, element, false, false)?;
    if let Some(tail) = element.tail() {
        full_text += &tail;
    }
    if let Some(prev) = element.prev() {
        let t = match prev.tail().filter(|t| !t.is_empty()) {
            Some(pt) => format!("{pt} {full_text}"),
            None => full_text,
        };
        prev.set_tail(Some(&t))?;
    } else if let Some(pt) = parent.text() {
        parent.set_text(Some(&format!("{pt} {full_text}")))?;
    } else {
        parent.set_text(Some(&full_text))?;
    }
    parent.remove(ctx, element)
}

/// `strip_double_tags`.
fn strip_double_tags(ctx: &Ctx, tree: Node) -> Result<()> {
    for elem in tree.xpath_nodes(".//head | .//code | .//p")?.into_iter().rev() {
        for subelem in elem.iter_descendants(&["code", "head", "p"]) {
            let parent_tag = subelem.parent().map(|p| p.tag());
            if subelem.tag() == elem.tag() && !parent_tag.is_some_and(|t| NESTING_WHITELIST.contains(&t)) {
                if parent_tag.is_none() {
                    return Err(Error::Runtime("AttributeError: 'NoneType' object has no attribute 'tag'".into()));
                }
                merge_with_parent(ctx, subelem)?;
            }
        }
    }
    Ok(())
}

/// `remove_empty_elements`, bottom-up.
pub(super) fn remove_empty_elements(ctx: &Ctx, tree: Node) -> Result<()> {
    for element in tree.iter(&["*"]).collect::<Vec<_>>().into_iter().rev() {
        if element.is_empty()
            && !text_chars_test(element.text().as_deref())
            && !text_chars_test(element.tail().as_deref())
            && !keeps_empty(element)?
        {
            delete_element(ctx, element, false)?;
        }
    }
    Ok(())
}

/// `determine_returnstring`'s xml branch: the last cleaning, then `control_xml_output` with `build_xml_output`.
pub fn xml_output(ctx: &Ctx, doc: &Document) -> Result<String> {
    let body = doc.body.expect("extracted body");
    for element in body.iter(&["*"]) {
        if element.is_empty() && is_blank(element.text()) && is_blank(element.tail()) && !keeps_empty(element)? {
            delete_element(ctx, element, false)?;
        }
    }
    strip_double_tags(ctx, body)?;
    remove_empty_elements(ctx, body)?;
    let output = ctx.element("doc")?;
    for (name, value) in meta_items(doc)? {
        output.set(name, Some(&value))?;
    }
    body.set_tag("main")?;
    output.append(clean_attributes(body)?)?;
    let comments = doc.commentsbody.expect("comments body");
    comments.set_tag("comments")?;
    output.append(clean_attributes(comments)?)?;
    reparse_xml(ctx, sanitize_tree(output)?)
}
