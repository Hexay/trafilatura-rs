//! trafilatura 2.4.0 htmlprocessing.py: `tree_cleaning` with its MathML, table, image and form handling, and
//! `prune_html`.
use super::settings::{Focus, Options, CUT_EMPTY_ELEMS, MANUALLY_CLEANED, MANUALLY_STRIPPED};
use super::utils::image_src;
use super::xml::delete_element;
use crate::dom::{Ctx, Node, Result};
use crate::py;
use crate::trafilatura::text::trim;
use std::collections::{HashMap, HashSet};

const PRESERVE_IMG_CLEANING: &[&str] = &["figure", "picture", "source"];
const TEX_ANNOTATION_XPATH: &str = r#".//*[local-name()="annotation"][@encoding="application/x-tex"]"#;
/// Fallback or embedded copies: paragraphs inside them neither count as removed nor as surviving content.
const ALTERNATE_CONTENT: &[&str] = &["noscript", "fencedframe"];
const UNDO_MAX_WORDS: usize = 50;

/// `recover_math`: MathML becomes its LaTeX source, written into the tail that survives the `math` deletion.
fn recover_math(tree: Node) -> Result<()> {
    for element in tree.iter(&["math"]) {
        let latex = match element.xpath_first(TEX_ANNOTATION_XPATH)? {
            Some(annotation) => trim(&annotation.text().unwrap_or_default()),
            None => trim(&element.get("alttext").unwrap_or_default()),
        };
        if latex.is_empty() {
            continue;
        }
        let (open, close) =
            if element.get("display").as_deref() == Some("block") { ("\\[", "\\]") } else { ("\\(", "\\)") };
        element.set_tail(Some(&format!("{open}{latex}{close}{}", element.tail().unwrap_or_default())))?;
    }
    Ok(())
}

/// `_handle_forms`: a form holding most of the text is a layout wrapper (demoted to div), others go.
fn handle_forms(ctx: &Ctx, tree: Node) -> Result<()> {
    let forms: Vec<Node> = tree.iter(&["form"]).collect();
    if forms.is_empty() {
        return Ok(());
    }
    let total = tree.text_content_len()?;
    for form in forms {
        if total > 0 && form.text_content_len()? as f64 > total as f64 / 2.0 {
            form.set_tag("div")?;
        } else {
            delete_element(ctx, form, true)?;
        }
    }
    Ok(())
}

/// The table part of `tree_cleaning` with tables on: layout tables become divs, footer row groups move last and
/// head-row cells become header cells.
fn prepare_tables(tree: Node) -> Result<()> {
    for elem in tree.iter(&["figure", "table"]) {
        let layout = if elem.tag() == "figure" {
            elem.find(".//table").is_some()
        } else {
            matches!(elem.get("role").as_deref(), Some("presentation" | "none"))
        };
        if layout {
            elem.set_tag("div")?;
        }
    }
    for tfoot in tree.iter(&["tfoot"]).collect::<Vec<_>>() {
        if let Some(parent) = tfoot.parent().filter(|p| p.tag() == "table") {
            parent.append(tfoot)?;
        }
    }
    for cell in tree.xpath_nodes(".//thead/tr/td")? {
        cell.set_tag("th")?;
    }
    Ok(())
}

/// Images of `noscript` elements (the fallback of lazy loading) move before them, except tracking pixels and
/// copies of an image already in the same parent.
fn keep_noscript_images(tree: Node) -> Result<()> {
    let mut seen: HashMap<Option<Node>, HashSet<Option<String>>> = HashMap::new();
    for noscript in tree.iter(&["noscript"]).collect::<Vec<_>>() {
        let parent = noscript.parent();
        let present = seen.entry(parent).or_insert_with(|| {
            let others = parent.map(|p| p.iter(&["img"]).collect::<Vec<_>>()).unwrap_or_default();
            others.into_iter().filter(|i| i.iter_ancestors(&["noscript"]).next().is_none()).map(image_src).collect()
        });
        for img in noscript.iter(&["img"]).collect::<Vec<_>>() {
            let src = image_src(img);
            let wanted = src.as_deref().is_some_and(|s| !s.is_empty());
            if wanted && !present.contains(&src) && img.get("width").as_deref() != Some("1") {
                img.set_tail(None)?;
                noscript.addprevious(img)?;
                present.insert(src);
            }
        }
    }
    Ok(())
}

/// Whether the deletions leave no paragraph: there is one outside alternate content and none can survive.
fn no_paragraph_survives(tree: Node, cleaning_list: &[&str]) -> bool {
    let mut survives = tree
        .iter(&["p"])
        .filter(|p| p.iter_ancestors(ALTERNATE_CONTENT).next().is_none())
        .map(|p| !cleaning_list.contains(&"p") && p.iter_ancestors(cleaning_list).next().is_none());
    survives.next() == Some(false) && !survives.any(|s| s)
}

/// `len(" ".join(tree.itertext()).split())`.
fn word_count(tree: Node) -> Result<usize> {
    Ok(tree.itertext(true)?.iter().map(|t| py::split(t).count()).sum())
}

/// `tree_cleaning`.
pub fn tree_cleaning(ctx: &Ctx, tree: Node, opts: &Options) -> Result<Node> {
    recover_math(tree)?;
    let mut cleaning_list: Vec<&str> = MANUALLY_CLEANED.to_vec();
    let mut stripping_list: Vec<&str> = MANUALLY_STRIPPED.to_vec();
    let clean_forms = cleaning_list.contains(&"form");
    cleaning_list.retain(|&t| t != "form");
    if !opts.tables {
        cleaning_list.extend(["table", "td", "th", "tr"]);
    } else {
        prepare_tables(tree)?;
    }
    if opts.images {
        cleaning_list.retain(|e| !PRESERVE_IMG_CLEANING.contains(e));
        stripping_list.retain(|&t| t != "img");
        if cleaning_list.contains(&"noscript") {
            keep_noscript_images(tree)?;
        }
    }
    let inert = |t: &Node| t.get("shadowrootmode").is_none() && t.get("shadowroot").is_none();
    for template in tree.iter(&["template"]).filter(inert).collect::<Vec<_>>() {
        delete_element(ctx, template, true)?;
    }
    tree.strip_tags(ctx, &stripping_list)?;
    // undo the deletions if they remove every paragraph and leave almost no text
    let tcopy = no_paragraph_survives(tree, &cleaning_list).then(|| tree.deep_copy(ctx));
    tree.strip_elements(ctx, &cleaning_list, false)?;
    let mut tree = tree;
    if let Some(copy) = tcopy {
        if opts.focus == Focus::Recall || word_count(tree)? < UNDO_MAX_WORDS {
            tree = copy;
            if !opts.tables && opts.focus != Focus::Recall {
                tree.strip_tags(ctx, &["table", "tr", "td", "th"])?;
            }
        }
    }
    let prefixed: HashSet<&str> = tree.iter(&["*"]).map(|e| e.tag()).filter(|t| t.contains(':')).collect();
    if !prefixed.is_empty() {
        tree.strip_tags(ctx, &prefixed.into_iter().collect::<Vec<_>>())?;
    }
    if clean_forms {
        handle_forms(ctx, tree)?;
    }
    prune_html(ctx, tree, opts.focus)
}

/// `prune_html`: empty CUT_EMPTY_ELEMS go, their tails kept except in precision mode.
pub fn prune_html(ctx: &Ctx, tree: Node, focus: Focus) -> Result<Node> {
    let tails = focus != Focus::Precision;
    let empty: Vec<Node> =
        tree.iter_descendants(CUT_EMPTY_ELEMS).filter(|e| e.text().is_none() && e.is_empty()).collect();
    for element in empty {
        delete_element(ctx, element, tails)?;
    }
    Ok(tree)
}
