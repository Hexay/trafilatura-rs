//! trafilatura 2.4.0 external.py: readability/jusText fallbacks and the choice between them and the own extraction.
use super::htmlprocessing::{prune_unwanted_nodes, tree_cleaning};
use super::htmlprocessing_convert::convert_tags;
use super::justext_lite::{extract_paragraphs, HEADINGS};
use super::justext_lite_build::tidy_spacing;
use super::main_extractor_extract::Extraction;
use super::main_extractor_table::handle_image;
use super::settings::{Focus, Options};
use super::xml::delete_element;
use super::xpaths::{OVERALL_DISCARD_XPATH, SANITIZED_XPATH};
use crate::dom::{html_element, Ctx, Error, Method, Node, Result};
use crate::py;
use crate::readability::v23;
use crate::trafilatura::htmlprocessing::Env;
use crate::trafilatura::links::Urls;
use crate::trafilatura::text::trim;
use crate::trafilatura::utils::fromstring_bytes;
use std::collections::HashSet;

const TEI_VALID_TAGS: &[&str] = &[
    "ab", "body", "cell", "code", "del", "div", "graphic", "head", "hi", "item", "lb", "list", "p", "quote", "ref",
    "row", "table",
];
/// Adopt justext only when the text it replaces is at most this much longer.
const JUSTEXT_OVERRIDE_RATIO: usize = 3;

fn joined_text(n: Node) -> Result<String> {
    Ok(trim(&n.itertext(true)?.join(" ")))
}

/// `try_readability`: the summary re-parsed as bytes, or an empty `HtmlElement()` when anything fails.
fn try_readability(ctx: &Ctx, tree: Node) -> Result<Node> {
    match v23::summary(ctx, tree, 25).ok().and_then(|s| fromstring_bytes(ctx, &s)) {
        Some(n) => Ok(n),
        None => html_element(ctx, "HtmlElement"),
    }
}

/// `_prefer_readability`.
fn prefer_readability(
    body: Node,
    algo: Node,
    algo_text: &str,
    len_text: usize,
    len_algo: usize,
    opts: &Options,
) -> Result<bool> {
    if len_algo == 0 || len_algo == len_text || len_text > 2 * len_algo {
        return Ok(false);
    }
    let recall = opts.focus == Focus::Recall;
    Ok(len_text == 0
        || (len_algo > 2 * len_text && !algo_text.starts_with('{'))
        || (len_algo > opts.min_extracted_size * 2
            && (body.xpath_strings(".//p//text()")?.is_empty()
                || body.findall(".//table").len() > body.findall(".//p").len()))
        || (recall && len_algo as f64 > 1.5 * len_text as f64 && !algo_text.starts_with('{'))
        || (recall
            && body.xpath_nodes(".//head")?.is_empty()
            && algo.iter(&["h2", "h3", "h4"]).next().is_some()
            && len_algo > len_text))
}

/// `compare_extraction(tree, body, text, options)`.
pub fn compare_extraction(env: &mut Env, tree: Node, own: Extraction) -> Result<Extraction> {
    let (ctx, opts) = (env.ctx, env.opts);
    let (mut body, mut text) = own;
    let mut len_text = py::len(&text);
    if opts.focus == Focus::Recall && len_text > opts.min_extracted_size * 10 {
        return Ok((body, text));
    }
    let mut raw_tree = tree.deep_copy(ctx);
    if opts.focus == Focus::Precision {
        raw_tree = prune_unwanted_nodes(ctx, raw_tree, &OVERALL_DISCARD_XPATH, false)?;
    }
    let algo = try_readability(ctx, raw_tree)?;
    let algo_text = trim(&algo.tostring(Method::Text, true));
    let len_algo = py::len(&algo_text);
    let mut use_readability = prefer_readability(body, algo, &algo_text, len_text, len_algo, opts)?;
    if use_readability {
        (body, text, len_text) = (algo, algo_text, len_algo);
    }
    let unclean = !body.xpath_nodes(SANITIZED_XPATH)?.is_empty();
    if unclean || len_text < opts.min_extracted_size {
        let (body2, text2) = justext_rescue(env, tree_cleaning(ctx, tree.deep_copy(ctx), opts)?)?;
        let len2 = py::len(&text2);
        let accept = len2 > len_text
            || (unclean
                && len_text <= JUSTEXT_OVERRIDE_RATIO * len2
                && (!opts.images || body.find(".//graphic").is_none()));
        if !text2.is_empty() && accept {
            (body, text) = (body2, text2);
            use_readability = false;
        }
    }
    if use_readability {
        return sanitize_tree(ctx, body, opts, &env.urls);
    }
    Ok((body, text))
}

/// `_blocks`: paragraphs, headings, quotes, code and list items.
fn blocks(body: Node) -> Vec<Node> {
    body.children().into_iter().flat_map(|e| if e.tag() == "list" { e.children() } else { vec![e] }).collect()
}

fn classified_body(env: &Env, tree: Node) -> Result<Node> {
    let ctx = env.ctx;
    let body = html_element(ctx, "body")?;
    let mut current: Option<(Node, usize)> = None;
    for block in extract_paragraphs(ctx, tree)? {
        if matches!(block.kind, "ol" | "ul") {
            let list = match current {
                Some((list, id)) if id == block.list_id => list,
                _ => {
                    let list = body.sub_element("list")?;
                    list.set("rend", Some(block.kind))?;
                    current = Some((list, block.list_id));
                    list
                }
            };
            block.elem.set_tag("item")?;
            list.append(block.elem)?;
            continue;
        }
        current = None;
        if HEADINGS.contains(&block.kind) {
            block.elem.set_tag("head")?;
            block.elem.set("rend", Some(block.kind))?;
        } else {
            block.elem.set_tag(block.kind)?;
        }
        body.append(block.elem)?;
    }
    convert_markup(ctx, body, env.opts, &env.urls)?;
    for elem in blocks(body).into_iter().filter(|e| e.tag() != "code") {
        tidy_spacing(elem)?;
    }
    Ok(body)
}

/// `try_justext`: the classifier's content blocks as a body; an empty one where Python catches an exception.
fn try_justext(env: &Env, tree: Node) -> Result<Node> {
    match classified_body(env, tree) {
        Err(Error::Value(_) | Error::Type(_) | Error::Runtime(_)) => html_element(env.ctx, "body"),
        body => body,
    }
}

/// `justext_rescue`: blocks joined by a space, inline markup without.
pub fn justext_rescue(env: &Env, tree: Node) -> Result<Extraction> {
    let body = try_justext(env, tree)?;
    let texts: Vec<String> = blocks(body).into_iter().map(|b| Ok(b.itertext(true)?.concat())).collect::<Result<_>>()?;
    Ok((body, trim(&texts.join(" "))))
}

/// `sanitize_tree`: readability output converted to trafilatura's vocabulary.
fn sanitize_tree(ctx: &Ctx, tree: Node, opts: &Options, urls: &Urls) -> Result<Extraction> {
    let cleaned = convert_markup(ctx, tree_cleaning(ctx, tree, opts)?, opts, urls)?;
    let text = joined_text(cleaned)?;
    Ok((cleaned, text))
}

/// `convert_markup`: HTML markup converted to the output vocabulary, other tags stripped.
fn convert_markup(ctx: &Ctx, cleaned: Node, opts: &Options, urls: &Urls) -> Result<Node> {
    cleaned.strip_tags(ctx, if opts.links { &["span"] } else { &["span", "a"] })?;
    let cleaned = convert_tags(ctx, cleaned, opts, urls.hooks, urls.page)?;
    for elem in cleaned.iter(&["graphic"]).collect::<Vec<_>>() {
        match handle_image(ctx, urls, elem)? {
            None => delete_element(ctx, elem, true)?,
            Some(image) => {
                elem.clear_attrs();
                for (key, value) in image.attrs() {
                    elem.set(&key, Some(&value))?;
                }
            }
        }
    }
    let mut seen_groups: HashSet<Option<Node>> = HashSet::new();
    for tr in cleaned.iter(&["tr"]) {
        let parent = tr.parent();
        let kids = tr.children();
        if !seen_groups.contains(&parent) && kids.iter().any(|c| c.tag() == "th") {
            seen_groups.insert(parent);
            for c in kids.into_iter().filter(|c| c.tag() == "th") {
                c.set("role", Some("head"))?;
            }
        }
    }
    for el in cleaned.iter(&["td", "th", "tr"]) {
        el.set_tag(if el.tag() == "tr" { "row" } else { "cell" })?;
    }
    let invalid: Vec<&str> = cleaned.iter(&["*"]).map(|e| e.tag()).filter(|t| !TEI_VALID_TAGS.contains(t)).collect();
    cleaned.strip_tags(ctx, &invalid)?;
    Ok(cleaned)
}
