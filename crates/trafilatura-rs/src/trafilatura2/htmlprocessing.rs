//! trafilatura 2.4.0 htmlprocessing.py: pruning, link density and text-node processing (tree cleaning in
//! htmlprocessing_clean).
use super::deduplication::duplicate_test;
pub use super::htmlprocessing_clean::{prune_html, tree_cleaning};
use super::utils::{image_src, textfilter, trim_or_none};
use super::xml::{delete_element, separates_inline};
use crate::dom::{Ctx, Node, Result};
use crate::trafilatura::htmlprocessing::{truthy, Env};
use std::collections::HashSet;

/// utils.LINK_FARM_RATIO: link text above this share of the text is a link farm.
const LINK_FARM_RATIO: f64 = 0.9;

/// `prune_unwanted_nodes`. With `with_backup`, nothing is pruned when that would leave a seventh of the text or
/// less (all expressions are evaluated on the unpruned tree).
pub fn prune_unwanted_nodes(ctx: &Ctx, tree: Node, nodelist: &[&str], with_backup: bool) -> Result<Node> {
    if !with_backup {
        for expression in nodelist {
            for subtree in tree.xpath_nodes(expression)? {
                delete_element(ctx, subtree, true)?;
            }
        }
        return Ok(tree);
    }
    let mut seen = HashSet::new();
    let mut matches = Vec::new();
    for expression in nodelist {
        matches.extend(tree.xpath_nodes(expression)?.into_iter().filter(|&e| seen.insert(e)));
    }
    let outer: Vec<Node> = matches.into_iter().filter(|e| !e.iter_ancestors(&[]).any(|a| seen.contains(&a))).collect();
    let old_len = tree.text_content_len()?;
    let pruned: usize = outer.iter().map(|e| e.text_content_len()).sum::<Result<usize>>()?;
    if (old_len as f64 - pruned as f64) > old_len as f64 / 7.0 {
        for elem in outer {
            delete_element(ctx, elem, true)?;
        }
    }
    Ok(tree)
}

/// `collect_link_info`: (lengths, count, short elements). Callers only use the text list's size, so each link's
/// trimmed text is measured, not built.
fn collect_link_info(links: &[Node]) -> Result<(usize, usize, usize)> {
    let lens = links.iter().map(|l| l.text_content_trim_len()).collect::<Result<Vec<usize>>>()?;
    let lens: Vec<usize> = lens.into_iter().filter(|&n| n > 0).collect();
    Ok((lens.iter().sum(), lens.len(), lens.iter().filter(|&&n| n < 10).count()))
}

/// `is_paragraph_listing`: every link alone in its paragraph (a document listing, not a farm).
fn is_paragraph_listing(links: &[Node]) -> bool {
    links.iter().all(|l| l.parent().is_some_and(|p| p.tag() == "p" && p.findall(".//ref").len() <= 1))
}

/// `link_density_test` -> (boilerplate, short and linked).
pub fn link_density_test(element: Node, favor_precision: bool) -> Result<(bool, bool)> {
    let links = element.findall(".//ref");
    if links.is_empty() || element.find(".//graphic").is_some() {
        return Ok((false, false));
    }
    let elemlen = element.text_content_trim_len()?;
    if links.len() == 1 {
        let threshold = if favor_precision { 10 } else { 100 };
        let link_len = links[0].text_content_trim_len()?;
        if link_len > threshold && link_len as f64 > elemlen as f64 * 0.9 {
            return Ok((true, false));
        }
    }
    let limitlen = match (element.tag() == "p", element.next().is_none()) {
        (true, true) => 60,
        (true, false) => 30,
        (false, true) => 300,
        (false, false) => 100,
    };
    if elemlen < limitlen {
        let (linklen, elemnum, shortelems) = collect_link_info(&links)?;
        if elemnum == 0 {
            return Ok((true, false));
        }
        let dense = linklen as f64 > elemlen as f64 * 0.8
            || (elemnum > 1 && shortelems as f64 / elemnum as f64 > 0.8 && linklen as f64 > elemlen as f64 * 0.02);
        return Ok((dense, true));
    }
    if links.len() > 4 {
        let (linklen, elemnum, _) = collect_link_info(&links)?;
        if linklen as f64 > elemlen as f64 * LINK_FARM_RATIO && linklen < 100 * elemnum && !is_paragraph_listing(&links)
        {
            return Ok((true, false));
        }
    }
    Ok((false, false))
}

/// `link_density_test_tables`.
pub fn link_density_test_tables(element: Node) -> Result<bool> {
    let links = element.findall(".//ref");
    if links.is_empty() {
        return Ok(false);
    }
    let elemlen = element.text_content_trim_len()?;
    if elemlen < 200 {
        return Ok(false);
    }
    let (linklen, _, _) = collect_link_info(&links)?;
    let factor = if elemlen < 1000 { 0.8 } else { 0.5 };
    Ok(linklen as f64 > factor * elemlen as f64)
}

/// `delete_by_link_density`.
pub fn delete_by_link_density(
    ctx: &Ctx,
    subtree: Node,
    tagname: &str,
    backtracking: bool,
    favor_precision: bool,
) -> Result<Node> {
    let mut deletions: Vec<Node> = Vec::new();
    let len_threshold = if favor_precision { 200 } else { 100 };
    let depth_threshold = if favor_precision { 1 } else { 3 };
    for elem in subtree.iter(&[tagname]) {
        let (result, short_with_links) = link_density_test(elem, favor_precision)?;
        let backtrack = backtracking
            && short_with_links
            && elem.len() >= depth_threshold
            && elem.text_content_trim_len()? < len_threshold;
        if result || backtrack {
            if tagname == "p" && elem.parent().is_some_and(|p| matches!(p.tag(), "item" | "td" | "th")) {
                continue;
            }
            deletions.push(elem);
        }
    }
    let mut seen = HashSet::new();
    for elem in deletions {
        if seen.insert(elem) {
            delete_element(ctx, elem, true)?;
        }
    }
    Ok(subtree)
}

/// `handle_textnode`.
pub fn handle_textnode(env: &mut Env, elem: Node, comments_fix: bool, preserve_spaces: bool) -> Result<Option<Node>> {
    if elem.tag() == "graphic" && image_src(elem).is_some() {
        return Ok(Some(elem));
    }
    if elem.tag() == "done"
        || (elem.is_empty()
            && !truthy(&elem.text())
            && !truthy(&elem.tail())
            && (comments_fix || !separates_inline(elem)))
    {
        return Ok(None);
    }
    if !comments_fix && elem.tag() == "lb" {
        if !preserve_spaces {
            elem.set_tail(trim_or_none(elem.tail()).as_deref())?;
        }
        return Ok(Some(elem));
    }
    if !truthy(&elem.text()) && elem.is_empty() {
        let tail = elem.tail();
        elem.set_text(tail.as_deref())?;
        elem.set_tail(Some(""))?;
        if comments_fix && elem.tag() == "lb" {
            elem.set_tag("p")?;
        }
    }
    if !preserve_spaces {
        elem.set_text(trim_or_none(elem.text()).as_deref())?;
        if truthy(&elem.tail()) {
            elem.set_tail(trim_or_none(elem.tail()).as_deref())?;
        }
    }
    if (!truthy(&elem.text()) && textfilter(elem)) || (env.opts.dedup && duplicate_test(elem, env.opts, env.lru)?) {
        return Ok(None);
    }
    Ok(Some(elem))
}

/// `process_node`.
pub fn process_node(env: &mut Env, elem: Node) -> Result<Option<Node>> {
    if elem.tag() == "done" || (elem.is_empty() && !truthy(&elem.text()) && !truthy(&elem.tail())) {
        return Ok(None);
    }
    let (text, tail) = (trim_or_none(elem.text()), trim_or_none(elem.tail()));
    elem.set_text(text.as_deref())?;
    elem.set_tail(tail.as_deref())?;
    if elem.tag() != "lb" && !truthy(&elem.text()) && truthy(&elem.tail()) && elem.is_empty() {
        let tail = elem.tail();
        elem.set_text(tail.as_deref())?;
        elem.set_tail(None)?;
    }
    if (truthy(&elem.text()) || truthy(&elem.tail()))
        && (textfilter(elem) || (env.opts.dedup && duplicate_test(elem, env.opts, env.lru)?))
    {
        return Ok(None);
    }
    Ok(Some(elem))
}
