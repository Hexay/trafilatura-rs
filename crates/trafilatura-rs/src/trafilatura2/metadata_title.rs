//! trafilatura 2.4.0 metadata.py title handling: the `<title>` element and its segments, the page's own headline
//! (`title_from_headline`) and the site name suffix (`strip_site_suffix`).
use super::baseline::block_text;
use super::meta_regexes::{NON_WORD, TITLE_AFTER_HEADLINE, TITLE_BEFORE_HEADLINE, TITLE_SPLIT};
use super::metadata_xpaths::HEADLINE_CONTENT;
use crate::dom::{Ctx, Node, Result};
use crate::hooks::Hooks;
use crate::py;
use crate::trafilatura::text::trim;
use crate::trafilatura::xml_unescape::unescape;

const GENERIC_HOST_LABELS: &[&str] = &["blog", "blogs", "home", "info", "news", "online", "shop", "store", "web"];

/// `split_title`: the title before and after its last separator run ("Article | Site").
pub fn split_title(title: &str) -> Option<(String, String)> {
    let matches = TITLE_SPLIT.finditer(title);
    let last = matches.last()?.get(0).expect("group 0");
    (last.end() != title.len()).then(|| (title[..last.start()].to_owned(), title[last.end()..].to_owned()))
}

/// `examine_title_element`: the trimmed `<title>` ("" without one) and its two segments.
pub fn examine_title_element(tree: Node) -> Result<(String, Option<(String, String)>)> {
    let Some(title_element) = tree.xpath_first(".//head//title")? else { return Ok((String::new(), None)) };
    let title = trim(&title_element.text_content()?);
    let parts = split_title(&title);
    Ok((title, parts))
}

/// `NON_WORD.sub("", s.lower())`.
fn squash(s: &str) -> String {
    NON_WORD.sub(&s.to_lowercase(), "")
}

/// `names_site`: whether a squashed title segment names the site.
fn names_site(name: &str, segment: &str, max_extra: usize) -> bool {
    let name = squash(name);
    if name.is_empty() || segment.is_empty() {
        return false;
    }
    let (name_len, segment_len) = (py::len(&name), py::len(segment));
    segment == name
        || (name_len > 3
            && ((segment_len > 3 && name.contains(segment))
                || (segment.contains(&name) && segment_len - name_len <= max_extra)))
}

/// `str.translate(TITLE_TYPOGRAPHY)`: typographic quotes and dashes as plain ones, soft hyphens removed.
fn fold_typography(s: &str) -> String {
    s.chars()
        .filter(|&c| c != '\u{ad}')
        .map(|c| match c {
            '\u{201e}' | '\u{201c}' | '\u{201d}' | '\u{ab}' | '\u{bb}' => '"',
            '\u{2018}' | '\u{2019}' | '\u{201a}' => '\'',
            '\u{2013}' | '\u{2014}' => '-',
            c => c,
        })
        .collect()
}

/// `title_from_headline`: the h1 or itemprop="headline" the title holds whole with more around it, else None (the
/// title stays). Python sorts a set by length: among headlines of equal length its order is arbitrary, here the
/// first found comes first.
pub fn title_from_headline(ctx: &Ctx, title: &str, tree: Node, sitename: Option<&str>) -> Result<Option<String>> {
    let normalized = trim(&unescape(title));
    let site = squash(sitename.unwrap_or_default());
    let mut candidates = Vec::new();
    for h1 in tree.iter(&["h1"]) {
        candidates.push(block_text(ctx, h1)?);
    }
    candidates.extend(tree.xpath_strings(HEADLINE_CONTENT)?);
    let mut headlines: Vec<String> = Vec::new();
    for headline in candidates.iter().map(|c| trim(c)) {
        if py::len(&headline) >= 10 && squash(&headline) != site && !headlines.contains(&headline) {
            headlines.push(headline);
        }
    }
    headlines.sort_by_key(|h| std::cmp::Reverse(py::len(h)));
    if headlines.is_empty() || headlines.contains(&normalized) {
        return Ok(None);
    }
    let folded = fold_typography(&normalized);
    for headline in headlines {
        let after = || TITLE_AFTER_HEADLINE.match_at(&normalized, headline.len()).is_some();
        let before = || {
            normalized.strip_suffix(&headline).is_some_and(|rest| {
                TITLE_BEFORE_HEADLINE.search(rest).is_some() && py::len(py::strip(rest)) < py::len(&headline)
            })
        };
        if (normalized.starts_with(&headline) && after()) || before() || fold_typography(&headline) == folded {
            return Ok(Some(headline));
        }
    }
    Ok(None)
}

/// `strip_site_suffix`: the title without its last segment when that names the site ("Article | Site").
pub fn strip_site_suffix(
    title: &str,
    sitename: Option<&str>,
    hostname: Option<&str>,
    hooks: &dyn Hooks,
) -> Result<String> {
    let Some((head, tail)) = split_title(title) else { return Ok(title.to_owned()) };
    let last = squash(&tail);
    let host = hostname.unwrap_or_default().to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    // first host label (unless generic) and registered domain, e.g. 'edition' and 'cnn' for edition.cnn.com
    let first = host.split('.').next().unwrap_or_default();
    let names = |label: &str| names_site(label, &last, py::len(&last));
    if names_site(sitename.unwrap_or_default(), &last, 4) || (!GENERIC_HOST_LABELS.contains(&first) && names(first)) {
        return Ok(head);
    }
    // Python resolves the domain before these tests; courlan gives None for an empty host
    let domain = if host.is_empty() { None } else { hooks.extract_domain(&format!("http://{host}"))? };
    let label = domain.as_deref().unwrap_or_default().split('.').next().unwrap_or_default();
    Ok(if names(label) { head } else { title.to_owned() })
}
