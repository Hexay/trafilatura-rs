//! trafilatura 2.4.0 core.py: `trafilatura_sequence` (stages 3-4 in core_cascade.rs), `bare_extraction` and
//! `extract`.
use super::baseline::html2txt_len;
pub use super::core_cascade::{baseline_rescue, count_deferred_lists, escalate, escalation_due, escalation_tree};
use super::core_cascade::{escalation_gate, salvage_forum_posts};
use super::deduplication::{content_fingerprint, duplicate_test};
use super::external::compare_extraction;
use super::htmlprocessing::{prune_unwanted_nodes, tree_cleaning};
use super::htmlprocessing_convert::convert_tags;
use super::language::detect_language;
use super::main_extractor_comments::extract_comments;
use super::main_extractor_extract::{extract_content, Extraction};
use super::metadata::extract_metadata;
use super::output::determine_returnstring;
use super::settings::{Focus, Options};
use super::utils::load_html;
use super::utils_tree::{clean_tree_copy, document_base_url};
use super::xml::delete_element;
use super::xpaths::{RAW_TREE_PRUNE_XPATH, REMOVE_COMMENTS_AND_LISTS_XPATH, REMOVE_COMMENTS_XPATH};
use crate::dom::{Ctx, Error, Node, Result};
use crate::py;
use crate::py::value::Value;
pub use crate::trafilatura::core::Request;
use crate::trafilatura::deduplication::Lru;
use crate::trafilatura::document::Document;
use crate::trafilatura::filters;
use crate::trafilatura::htmlprocessing::Env;
use crate::trafilatura::language::check_lang_early;
use crate::trafilatura::links::Urls;
use crate::trafilatura::settings::Format;

const DISCUSSION_FORUM_POSTING: &str =
    r#""@type"\s*:\s*"DiscussionForumPosting"|"@type"\s*:\s*\[[^\]]*"DiscussionForumPosting""#;

/// Per-process extraction state, as in `crate::trafilatura::core::Extractor`.
pub struct Extractor {
    pub opts: Options,
    lru: Lru,
}

impl Extractor {
    pub fn new(opts: Options) -> Extractor {
        Extractor { opts, lru: Lru::default() }
    }

    pub fn extract(&mut self, html: &str) -> Result<Option<String>> {
        extract(html, &self.opts, &Request::default(), &mut self.lru)
    }
}

/// `trafilatura.extract(html, url=..., record_id=..., ...)`: `Ok(None)` where Python returns None, `Err` where it
/// raises (2.x no longer catches RuntimeError).
pub fn extract(html: &str, opts: &Options, req: &Request, lru: &mut Lru) -> Result<Option<String>> {
    let ctx = Ctx::new();
    let document = bare_extraction(&ctx, html, opts, req, lru);
    output(&ctx, document, opts, req)
}

/// `extract` given a tree: `tree` is a copy of `filecontent` (see `dom::copy_foreign`).
pub fn extract_tree(ctx: &Ctx, tree: Node, opts: &Options, req: &Request, lru: &mut Lru) -> Result<Option<String>> {
    let document = bare_extraction_tree(ctx, tree, opts, req, lru);
    output(ctx, document, opts, req)
}

/// The rest of `extract` after `bare_extraction`.
fn output(ctx: &Ctx, document: Result<Document>, opts: &Options, req: &Request) -> Result<Option<String>> {
    let mut document = match document {
        Err(Error::Value(_) | Error::Type(_)) => return Ok(None),
        other => other?,
    };
    // txt formats only output the id and fingerprint in their metadata header
    if !matches!(opts.format, Format::Txt | Format::Markdown) || opts.with_metadata {
        document.id = req.record_id.map_or(Value::None, Value::str);
        let content = format!("{} {}", document.title.to_py_str(), document.raw_text.to_py_str());
        document.fingerprint = Value::Str(content_fingerprint(&content));
    }
    determine_returnstring(ctx, &document, opts).map(Some)
}

/// `bare_extraction` of a string, up to the TypeError/ValueError catch.
pub fn bare_extraction(ctx: &Ctx, html: &str, opts: &Options, req: &Request, lru: &mut Lru) -> Result<Document> {
    let tree = load_html(ctx, html).ok_or_else(|| Error::Value("empty HTML tree".into()))?;
    bare_extraction_loaded(ctx, tree, opts, req, lru)
}

/// `bare_extraction` of a tree: `tree` is the copy `copy_clean_tree` starts from.
pub fn bare_extraction_tree(ctx: &Ctx, tree: Node, opts: &Options, req: &Request, lru: &mut Lru) -> Result<Document> {
    bare_extraction_loaded(ctx, clean_tree_copy(ctx, tree)?, opts, req, lru)
}

/// `bare_extraction` from the loaded tree on.
fn bare_extraction_loaded(ctx: &Ctx, tree: Node, opts: &Options, req: &Request, lru: &mut Lru) -> Result<Document> {
    if opts.dedup {
        lru.begin_extraction();
    }
    check_lang_early(tree, opts)?;
    let mut document = Document::default();
    if opts.with_metadata {
        document = extract_metadata(ctx, tree, req, opts)?;
        if req.url.is_some_and(|url| opts.url_blacklist.iter().any(|b| b == url)) {
            return Err(Error::Value("blacklisted URL".into()));
        }
        filters::check_metadata(&document, opts)?;
    }
    let page_url = req.url.filter(|u| !u.is_empty()).or(document.url.as_str());
    let base_url = document_base_url(req.hooks, tree, page_url)?;
    filters::prune_xpath(tree, opts, filters::FirstRead::GetParent, |node| delete_element(ctx, node, true))?;
    // options.url is the base URL from here on
    let urls = Urls { hooks: req.hooks, page: base_url.as_deref(), convert: base_url.as_deref() };
    let mut env = Env { ctx, opts, lru, urls };
    let ((postbody, temp_text), (commentsbody, temp_comments)) = trafilatura_sequence(&mut env, tree)?;
    if let Some(max) = opts.max_tree_size {
        if postbody.len() > max {
            postbody.strip_tags(ctx, &["hi"])?;
        }
        if postbody.len() > max {
            return Err(Error::Value("output tree too long".into()));
        }
    }
    if py::len(&temp_text) < opts.min_output_size && py::len(&temp_comments) < opts.min_output_comm_size {
        return Err(Error::Value("text and comments not long enough".into()));
    }
    if opts.dedup && duplicate_test(postbody, opts, env.lru)? {
        return Err(Error::Value("duplicate document".into()));
    }
    detect_language(&mut document, &temp_text, &temp_comments, opts, req.hooks)?;
    document.raw_text = Value::Str(temp_text);
    document.body = Some(postbody);
    document.commentsbody = Some(commentsbody);
    Ok(document)
}

/// `_forum_thread_page`: a JSON-LD script declaring a DiscussionForumPosting.
pub fn forum_thread_page(tree: Node) -> bool {
    tree.findall(r#".//script[@type="application/ld+json"]"#)
        .into_iter()
        .any(|s| s.text().is_some_and(|t| py::re::search(DISCUSSION_FORUM_POSTING, false, &t)))
}

/// The raw-tree prunes at the start of `trafilatura_sequence` (in place, as in Python).
pub fn prune_raw_tree(env: &Env, tree: Node, is_forum: bool) -> Result<Node> {
    let tree = prune_unwanted_nodes(env.ctx, tree, &RAW_TREE_PRUNE_XPATH, false)?;
    if !env.opts.comments && (env.opts.focus == Focus::Precision || !is_forum) {
        return prune_unwanted_nodes(env.ctx, tree, &REMOVE_COMMENTS_AND_LISTS_XPATH, false);
    }
    Ok(tree)
}

/// `_prepare_tree`: a cleaned and converted copy.
pub fn prepare_tree(env: &Env, tree: Node) -> Result<Node> {
    let cleaned = tree_cleaning(env.ctx, tree.deep_copy(env.ctx), env.opts)?;
    convert_tags(env.ctx, cleaned, env.opts, env.urls.hooks, env.urls.convert)
}

/// `_extract_and_compare`: cascade stages 1-2.
pub fn extract_and_compare(env: &mut Env, cleaned: Node, tree: Node) -> Result<Extraction> {
    let result = extract_content(env, cleaned)?;
    if env.opts.fast {
        return Ok(result);
    }
    compare_extraction(env, tree, result)
}

/// `trafilatura_sequence`: the body and the comments body, each with its text.
pub fn trafilatura_sequence(env: &mut Env, tree: Node) -> Result<(Extraction, Extraction)> {
    let (ctx, opts) = (env.ctx, env.opts);
    let is_forum = forum_thread_page(tree);
    let tree = prune_raw_tree(env, tree, is_forum)?;
    let mut cleaned = prepare_tree(env, tree)?;
    let mut comments = (ctx.element("body")?, String::new());
    let mut forum_posts = None;
    if opts.comments {
        let (c_body, c_text) = extract_comments(env, cleaned)?;
        if !c_text.is_empty() && is_forum {
            // thread forum: the "comments" are the posts, routed into the body (salvaged below if dropped)
            forum_posts = Some(c_body);
            cleaned = prepare_tree(env, tree)?;
        } else {
            comments = (c_body, c_text);
        }
    }
    if opts.focus == Focus::Precision && !is_forum {
        cleaned = prune_unwanted_nodes(ctx, cleaned, &REMOVE_COMMENTS_XPATH, false)?;
    }
    let mut result = extract_and_compare(env, cleaned, tree)?;
    if py::len(&result.1) < opts.min_extracted_size && opts.focus != Focus::Precision {
        let rescued = baseline_rescue(ctx, tree, result, !comments.1.is_empty())?;
        forum_posts = forum_posts.filter(|_| !rescued.1);
        result = rescued.0;
    }
    // short-circuit as in Python: html2txt only runs once the cheaper gates pass
    let len_text = py::len(&result.1);
    if escalation_gate(opts, len_text) && escalation_due(opts, len_text, html2txt_len(tree)?) {
        let esc_tree = escalation_tree(env, tree, is_forum, !comments.1.is_empty())?;
        if let Some(better) = escalate(env, esc_tree, len_text)? {
            result = better;
            forum_posts = None;
        }
    }
    result = count_deferred_lists(result)?;
    if let Some(posts) = forum_posts {
        result = salvage_forum_posts(result, posts)?;
    }
    Ok((result, comments))
}
