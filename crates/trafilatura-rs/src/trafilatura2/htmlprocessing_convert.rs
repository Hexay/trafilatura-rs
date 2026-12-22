//! trafilatura 2.4.0 htmlprocessing.py `convert_tags`. Unchanged converters (lists, headings, details) are 1.11's.
use super::settings::Options;
use super::utils::image_src;
use super::xml::delete_element;
use crate::dom::{Ctx, Error, Node, Result};
use crate::hooks::Hooks;
use crate::py;
use crate::trafilatura::htmlprocessing::truthy;
use crate::trafilatura::htmlprocessing_convert::{
    convert_details, convert_headings, convert_link, convert_lists, REND_TAGS, REND_VALUES,
};
use crate::trafilatura::links::fix_relative_urls_v15;

const CODE_INDICATORS: &[&str] = &["{", "(\"", "('", "\n    "];

const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];
/// The keys of CONVERSIONS.
const CONVERSION_TAGS: &[&str] = &[
    "dl",
    "ol",
    "ul",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "br",
    "hr",
    "blockquote",
    "pre",
    "del",
    "s",
    "strike",
    "details",
];
const PERMALINK_CLASSES: &[&str] = &["headerlink", "doc-anchor"];

/// `convert_quotes`: `pre` becomes `code` for a lone span child, hljs spans or code-like text, else a quote that
/// remembers it was preformatted.
fn convert_quotes(elem: Node) -> Result<()> {
    if elem.tag() == "blockquote" {
        elem.pop_attr("lang");
    }
    let mut code_flag = false;
    if elem.tag() == "pre" {
        if elem.len() == 1 && elem.child(0).is_some_and(|c| c.tag() == "span") {
            code_flag = true;
        }
        let code_elems = elem.xpath_nodes(".//span[starts-with(@class,'hljs')]")?;
        if !code_elems.is_empty() {
            code_flag = true;
            for sub in code_elems {
                sub.clear_attrs();
            }
        }
        if elem.text().is_some_and(|t| CODE_INDICATORS.iter().any(|i| t.contains(i))) {
            code_flag = true;
        }
        if !code_flag {
            elem.set("rend", Some("pre"))?;
        }
    }
    elem.set_tag(if code_flag { "code" } else { "quote" })
}

/// `_is_permalink_anchor`: a same-page fragment link classed as a documentation permalink.
fn is_permalink_anchor(element: Node) -> bool {
    let target = element.get("href").unwrap_or_default();
    let class = element.get("class").unwrap_or_default();
    target.starts_with('#') && py::len(&target) > 1 && py::split(&class).any(|c| PERMALINK_CLASSES.contains(&c))
}

/// Documentation permalinks inside headings go, with the wrappers they leave empty.
fn delete_permalink_anchors(ctx: &Ctx, tree: Node) -> Result<()> {
    for elem in tree.iter(HEADINGS) {
        for subelem in elem.iter(&["a"]).collect::<Vec<_>>() {
            if !is_permalink_anchor(subelem) {
                continue;
            }
            let mut parent = subelem.parent();
            delete_element(ctx, subelem, true)?;
            while let Some(wrapper) = parent.filter(|&p| p != elem && !truthy(&p.text()) && p.is_empty()) {
                parent = wrapper.parent();
                delete_element(ctx, wrapper, true)?;
            }
        }
    }
    Ok(())
}

/// An `img` without a source of its own takes the srcset of the `source` it is nested in or follows.
fn adopt_source_srcset(elem: Node) -> Result<()> {
    if image_src(elem).is_some() {
        return Ok(());
    }
    let source = elem.iter_ancestors(&["source"]).next().or_else(|| elem.iter_siblings(&["source"], true).next());
    if let Some(source) = source {
        for attr in ["srcset", "data-srcset"] {
            if let Some(value) = source.get(attr).filter(|v| !v.is_empty()) {
                elem.set(attr, Some(&value))?;
            }
        }
    }
    Ok(())
}

fn convert(elem: Node) -> Result<()> {
    match elem.tag() {
        "dl" | "ol" | "ul" => convert_lists(elem),
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => convert_headings(elem),
        "br" | "hr" => elem.set_tag("lb"),
        "blockquote" | "pre" => convert_quotes(elem),
        "del" | "s" | "strike" => {
            elem.set_tag("del")?;
            elem.set("rend", Some("overstrike"))
        }
        "details" => convert_details(elem),
        other => Err(Error::Runtime(format!("KeyError: {other:?}"))),
    }
}

/// `safe_relative_url`: "" where courlan raises ValueError.
fn safe(r: Result<String>) -> Result<String> {
    match r {
        Err(Error::Value(_)) => Ok(String::new()),
        r => r,
    }
}

/// `convert_tags`; `hooks` resolve the links `url` leaves to Python.
pub fn convert_tags(ctx: &Ctx, tree: Node, opts: &Options, hooks: &dyn Hooks, url: Option<&str>) -> Result<Node> {
    delete_permalink_anchors(ctx, tree)?;
    if !opts.links {
        let mut expr = String::from(".//*[self::div or self::li or self::p]//a");
        if opts.tables {
            expr += "|.//table//a";
        }
        for elem in tree.xpath_nodes(&expr)? {
            elem.set_tag("ref")?;
        }
        tree.strip_tags(ctx, &["a"])?;
    } else {
        for elem in tree.iter(&["a", "ref"]) {
            convert_link(elem, url.unwrap_or_default(), |base, target| {
                let fixed = safe(fix_relative_urls_v15(hooks, base, target))?;
                Ok(if fixed.is_empty() { target.to_owned() } else { fixed })
            })?;
        }
    }
    for elem in tree.xpath_nodes(r#".//strong[contains(@class, "schema-faq-question")]"#)? {
        elem.clear_attrs();
        elem.set("rend", Some("h3"))?;
        elem.set_tag("head")?;
    }
    for elem in tree.iter(&["sub", "sup"]) {
        if !truthy(&elem.text()) && elem.is_empty() {
            delete_element(ctx, elem, true)?;
        }
    }
    if opts.formatting {
        for elem in tree.iter(REND_TAGS) {
            elem.clear_attrs();
            let i = REND_TAGS.iter().position(|&t| t == elem.tag());
            let rend =
                i.map(|i| REND_VALUES[i]).ok_or_else(|| Error::Runtime(format!("KeyError: {:?}", elem.tag())))?;
            elem.set("rend", Some(rend))?;
            elem.set_tag("hi")?;
        }
    } else {
        tree.strip_tags(ctx, REND_TAGS)?;
    }
    tree.strip_tags(ctx, &["q"])?;
    for elem in tree.iter(CONVERSION_TAGS) {
        convert(elem)?;
    }
    if opts.images {
        for elem in tree.iter(&["img"]) {
            adopt_source_srcset(elem)?;
            elem.set_tag("graphic")?;
        }
        if opts.links {
            move_graphics_out_of_links(ctx, tree)?;
        }
    }
    Ok(tree)
}

/// Each `ref`'s images move before it, their tails staying where they were; a ref left without text is deleted.
fn move_graphics_out_of_links(ctx: &Ctx, tree: Node) -> Result<()> {
    for link in tree.iter(&["ref"]).collect::<Vec<_>>() {
        let graphics: Vec<Node> = link.iter(&["graphic"]).collect();
        for &graphic in &graphics {
            if let Some(tail) = graphic.tail().filter(|t| !t.is_empty()) {
                if let Some(prev) = graphic.prev() {
                    prev.set_tail(Some(&format!("{}{tail}", prev.tail().unwrap_or_default())))?;
                } else if let Some(parent) = graphic.parent() {
                    parent.set_text(Some(&format!("{}{tail}", parent.text().unwrap_or_default())))?;
                }
                graphic.set_tail(None)?;
            }
            link.addprevious(graphic)?;
        }
        if !graphics.is_empty() && py::strip(&link.text_content()?).is_empty() {
            delete_element(ctx, link, true)?;
        }
    }
    Ok(())
}
