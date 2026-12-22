//! trafilatura 2.4.0 main_extractor.py `extract_comments` (include_comments=True).
use super::htmlprocessing::{handle_textnode, prune_unwanted_nodes};
use super::main_extractor::{handle_paragraphs, PotentialTags};
use super::settings::TAG_CATALOG;
use super::utils_tree::sanitize_tree;
use super::xml::delete_element;
use super::xml_md::strip_block_whitespace;
use super::xpaths::{COMMENTS_DISCARD_XPATH, COMMENTS_DIV_TEXT_XPATH, COMMENTS_XPATH};
use crate::dom::{Node, Result};
use crate::trafilatura::htmlprocessing::Env;
use crate::trafilatura::main_extractor_extract::body_text;

/// `extract_comments`: (comments body, text). The comments section found is removed from `tree`.
pub fn extract_comments(env: &mut Env, tree: Node) -> Result<(Node, String)> {
    let comments_body = env.ctx.element("body")?;
    let potential_tags: PotentialTags = TAG_CATALOG.iter().copied().collect();
    for expr in COMMENTS_XPATH {
        let Some(subtree) = tree.xpath_first(expr)? else { continue };
        let subtree = prune_unwanted_nodes(env.ctx, subtree, &COMMENTS_DISCARD_XPATH, false)?;
        subtree.strip_tags(env.ctx, &["ref", "span"])?;
        for elem in subtree.xpath_nodes(COMMENTS_DIV_TEXT_XPATH)? {
            elem.set_tag("p")?;
        }
        // see crate::trafilatura::main_extractor_comments: nodes move into comments_body one at a time
        for elem in subtree.xpath_nodes(".//*")? {
            // descendants of an appended block already belong to the output
            if !potential_tags.contains(elem.tag()) || elem.iter_ancestors(&[]).any(|a| a == comments_body) {
                continue;
            }
            let processed = if elem.tag() == "p" && !elem.is_empty() {
                let processed = handle_paragraphs(env, elem, &potential_tags)?;
                if let Some(p) = processed {
                    p.set_tail(elem.tail().as_deref())?;
                }
                processed
            } else {
                handle_textnode(env, elem, true, false)?
            };
            if let Some(processed) = processed {
                processed.clear_attrs();
                comments_body.append(processed)?;
            }
        }
        if !comments_body.is_empty() {
            delete_element(env.ctx, subtree, false)?;
            break;
        }
    }
    let comments_body = sanitize_tree(comments_body)?;
    strip_block_whitespace(comments_body)?;
    let text = body_text(comments_body)?;
    Ok((comments_body, text))
}
