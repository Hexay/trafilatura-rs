//! trafilatura 2.4.0 core.py `trafilatura_sequence`, stages 3 and 4: baseline rescue, recall escalation, deferred
//! lists and the thread-forum salvage.
use super::baseline::baseline;
use super::core::{extract_and_compare, prepare_tree};
use super::external::justext_rescue;
use super::htmlprocessing::prune_unwanted_nodes;
use super::main_extractor::{deferred_lists, elem_text, DEFERRED_ATTR};
use super::main_extractor_extract::Extraction;
use super::settings::{Focus, Options};
use super::xpaths::{REMOVE_COMMENTS_AND_LISTS_XPATH, REMOVE_COMMENTS_XPATH};
use crate::dom::{Ctx, Error, Node, Result};
use crate::py;
use crate::trafilatura::htmlprocessing::Env;
use crate::trafilatura::main_extractor_extract::body_text;

const ESCALATION_MAX_LENGTH: usize = 3000;
const ESCALATION_PAGE_SHARE: f64 = 0.2;
const ESCALATION_ACCEPT_RATIO: f64 = 1.5;
const ESCALATION_JUSTEXT_RATIO: f64 = 2.0;

/// Stage 3: the baseline on the original tree (without comment containers when comments were captured), accepted
/// only if it adds text; (result, accepted).
pub fn baseline_rescue(ctx: &Ctx, tree: Node, result: Extraction, captured: bool) -> Result<(Extraction, bool)> {
    let b_tree = if captured {
        prune_unwanted_nodes(ctx, tree.deep_copy(ctx), &REMOVE_COMMENTS_AND_LISTS_XPATH, false)?
    } else {
        tree
    };
    let (b_body, b_text, b_len) = baseline(ctx, b_tree)?;
    Ok(if b_len > py::len(&result.1) { ((b_body, b_text), true) } else { (result, false) })
}

/// The part of the stage-4 gate that needs no page text.
pub(super) fn escalation_gate(opts: &Options, len_text: usize) -> bool {
    opts.focus != Focus::Precision
        && (opts.focus == Focus::Balanced || !opts.fast)
        && 0 < len_text
        && len_text < ESCALATION_MAX_LENGTH
}

/// Stage-4 gate: a short extraction, outside precision, that covers little of the page text.
pub fn escalation_due(opts: &Options, len_text: usize, page_len: usize) -> bool {
    escalation_gate(opts, len_text) && (len_text as f64) < ESCALATION_PAGE_SHARE * page_len as f64
}

/// Lists recovered after a colon stayed out of the lengths: unflag them and recount the text.
pub fn count_deferred_lists(result: Extraction) -> Result<Extraction> {
    let body = result.0;
    let deferred = deferred_lists(body);
    if deferred.is_empty() {
        return Ok(result);
    }
    for elem in deferred {
        elem.pop_attr(DEFERRED_ATTR);
    }
    Ok((body, body_text(body)?))
}

/// The escalation input: the tree itself on a thread forum or with comments off (already pruned), else a copy
/// without comment containers (and comment lists, if comments were captured).
pub fn escalation_tree(env: &Env, tree: Node, is_forum: bool, captured: bool) -> Result<Node> {
    if is_forum || !env.opts.comments {
        return Ok(tree);
    }
    let xpath: &[&str] = if captured { &REMOVE_COMMENTS_AND_LISTS_XPATH } else { &REMOVE_COMMENTS_XPATH };
    prune_unwanted_nodes(env.ctx, tree.deep_copy(env.ctx), xpath, false)
}

/// Stage 4, recall escalation on `esc_tree`: the jusText candidate when clearly longer, else (outside recall) the
/// recall retry.
pub fn escalate(env: &mut Env, esc_tree: Node, len_text: usize) -> Result<Option<Extraction>> {
    let (ctx, opts) = (env.ctx, env.opts);
    if !opts.fast {
        let jt = justext_rescue(env, esc_tree)?;
        if py::len(&jt.1) as f64 > ESCALATION_JUSTEXT_RATIO * len_text as f64 {
            return Ok(Some(jt));
        }
    }
    if opts.focus == Focus::Recall {
        return Ok(None);
    }
    let r_opts = Options { focus: Focus::Recall, ..opts.clone() };
    let mut r_env = Env { ctx, opts: &r_opts, lru: &mut *env.lru, urls: env.urls };
    // Python catches any Exception from the retry.
    let retry = caught(prepare_tree(&r_env, esc_tree).and_then(|c| extract_and_compare(&mut r_env, c, esc_tree)))?;
    let r_len = retry.as_ref().map_or(0, |r| py::len(&r.1));
    if r_len >= opts.min_extracted_size && r_len as f64 > ESCALATION_ACCEPT_RATIO * len_text as f64 {
        return Ok(retry);
    }
    Ok(None)
}

/// `try: ... except Exception`; Unsupported is the port's, not Python's, so it still escapes.
fn caught<T>(r: Result<T>) -> Result<Option<T>> {
    match r {
        Err(e @ Error::Unsupported(_)) => Err(e),
        r => Ok(r.ok()),
    }
}

/// Thread-forum salvage: append the captured posts missing from the body.
pub(super) fn salvage_forum_posts(result: Extraction, posts: Node) -> Result<Extraction> {
    let body = result.0;
    let texts = body.children().into_iter().map(elem_text).collect::<Result<Vec<_>>>()?;
    let existing = texts.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
    let mut salvaged = Vec::new();
    for el in posts.children() {
        let t = elem_text(el)?;
        if !t.is_empty() && !existing.contains(&t) {
            salvaged.push(el);
        }
    }
    if salvaged.is_empty() {
        return Ok(result);
    }
    body.extend(&salvaged)?;
    Ok((body, body_text(body)?))
}
