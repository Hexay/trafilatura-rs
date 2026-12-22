//! trafilatura 2.4.0 utils.py: input repair and loading, image checks and textfilter. Unchanged helpers (trim,
//! sanitize, text_chars_test, ...) come from 1.11.
use super::text::text_chars_test;
use crate::dom::{fromstring, Ctx, Error, Input, Node, HTML_PARSER};
use crate::py;
use crate::trafilatura::utils::fromstring_bytes;
use regex::Regex;
use std::borrow::Cow;
use std::sync::LazyLock;

static DOCTYPE_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^< ?! ?DOCTYPE[^>]*/[^<>]*>").unwrap());
static FAULTY_HTML: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?i)(<html.*?)[{}]*/>", py::SPACE_CLASS)).unwrap());
const RE_FILTER: &str = r"\W*(Drucken|E-?Mail|Facebook|Flipboard|Google|Instagram|Linkedin|Mail|PDF|Pinterest|Pocket|Print|QQ|Reddit|Twitter|WeChat|WeiBo|Whatsapp|Xing|Mehr zum Thema:?|More on this.{,8}$)$";

/// `str.lstrip()` with no argument.
pub(super) fn lstrip(s: &str) -> &str {
    s.trim_start_matches(py::is_space)
}

pub(super) fn invalid_xml_char(c: char) -> bool {
    matches!(c, '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' | '\u{fffe}' | '\u{ffff}')
}

/// Length of an INVALID_XML_CHARREFS match at the start of `s` (which starts with `&#`): the whole digit run must
/// be zeros plus one of the pattern's numbers, which are the invalid code points in decimal or hex.
fn invalid_charref_len(s: &[u8]) -> Option<usize> {
    let hex = matches!(s.get(2), Some(b'x' | b'X'));
    let start = if hex { 3 } else { 2 };
    let is_digit = |b: &u8| if hex { b.is_ascii_hexdigit() } else { b.is_ascii_digit() };
    let run = s[start..].iter().take_while(|b| is_digit(b)).count();
    let digits = &s[start..start + run];
    let significant = &digits[digits.iter().take_while(|&&b| b == b'0').count()..];
    if run == 0 || significant.len() > 5 {
        return None;
    }
    let text = std::str::from_utf8(significant).ok()?;
    let value = if text.is_empty() { 0 } else { u32::from_str_radix(text, if hex { 16 } else { 10 }).ok()? };
    if !matches!(value, 0..=8 | 11 | 12 | 14..=31 | 0xfffe | 0xffff) {
        return None;
    }
    let end = start + run;
    Some(end + usize::from(s.get(end) == Some(&b';')))
}

/// `INVALID_XML_CHARREFS.sub("", s)`, None when nothing matches.
fn remove_invalid_charrefs(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out: Option<String> = None;
    let mut copied = 0;
    let mut from = 0;
    while let Some(i) = memchr::memmem::find(&bytes[from..], b"&#").map(|i| i + from) {
        match invalid_charref_len(&bytes[i..]) {
            Some(len) => {
                out.get_or_insert_with(String::new).push_str(&s[copied..i]);
                copied = i + len;
                from = copied;
            }
            None => from = i + 2,
        }
    }
    out.map(|mut o| {
        o.push_str(&s[copied..]);
        o
    })
}

const HEAD_CONTENT_TAGS: &[&str] = &["base", "link", "meta", "noscript", "script", "style", "template", "title"];

/// `_relocate_head_content`.
fn relocate_head_content(tree: Node) -> crate::dom::Result<()> {
    let Some(head) = tree.find("head") else { return Ok(()) };
    let moved: Vec<Node> = head.children().into_iter().filter(|c| !HEAD_CONTENT_TAGS.contains(&c.tag())).collect();
    let Some(&last) = moved.last() else { return Ok(()) };
    let body = match tree.find("body") {
        Some(body) => body,
        None => tree.sub_element("body")?,
    };
    if let Some(text) = body.text().filter(|t| !t.is_empty()) {
        last.set_tail(Some(&format!("{}{text}", last.tail().unwrap_or_default())))?;
        body.set_text(None)?;
    }
    for (index, &child) in moved.iter().enumerate() {
        body.insert(index as isize, child)?;
    }
    Ok(())
}

/// `htmlstring[:n]` in code points.
fn prefix_chars(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// `repair_faulty_html`. Borrows the input when nothing changes (the common case): the control-character filter
/// only copies when a byte scan finds one, and the doctype rebuild only differs from the input when the first line
/// changed or there was no newline (Python appends one).
pub fn repair_faulty_html<'a>(html: &'a str, beginning: &str) -> Cow<'a, str> {
    // U+FFFE/U+FFFF are EF BF BE / EF BF BF in UTF-8.
    let bytes = html.as_bytes();
    // branch-free per chunk so the scan vectorizes
    let control = |c: &[u8]| c.iter().fold(false, |acc, &b| acc | (b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r')));
    let has_invalid = bytes.chunks(64).any(control)
        || memchr::memmem::find_iter(bytes, b"\xef\xbf").any(|i| bytes.get(i + 2).is_some_and(|&c| c >= 0xbe));
    let mut s: Cow<str> = if has_invalid {
        Cow::Owned(html.chars().filter(|&c| !invalid_xml_char(c)).collect())
    } else {
        Cow::Borrowed(html)
    };
    if let Some(without) = remove_invalid_charrefs(&s) {
        s = Cow::Owned(without);
    }
    if beginning.contains("doctype") {
        let (first, rest) = s.split_once('\n').unwrap_or((&s, ""));
        let fixed = DOCTYPE_TAG.replacen(first, 1, "");
        if matches!(fixed, Cow::Owned(_)) || !s.contains('\n') {
            s = Cow::Owned(format!("{fixed}\n{rest}"));
        }
    }
    let faulty = py::splitlines(prefix_chars(&s, 4096)).take(4).any(|l| l.contains("<html") && l.ends_with("/>"));
    if faulty {
        return Cow::Owned(FAULTY_HTML.replacen(&s, 1, "$1>").into_owned());
    }
    s
}

/// `load_html` for str input (decode_file and its MAX_FILE_SIZE cap only apply to bytes).
pub fn load_html(ctx: &Ctx, html: &str) -> Option<Node> {
    let beginning = html.chars().take(50).collect::<String>().to_lowercase();
    let check_flag = !beginning.contains("html");
    let html = repair_faulty_html(html, &beginning);
    let mut fallback_parse = false;
    let mut tree = match fromstring(ctx, &Input::Str(&html), HTML_PARSER) {
        Ok(t) => Some(t),
        Err(Error::Value(_)) => {
            fallback_parse = true;
            fromstring_bytes(ctx, &html)
        }
        Err(_) => None,
    };
    if tree.is_none_or(|t| t.is_empty()) && !fallback_parse {
        tree = fromstring_bytes(ctx, &html);
    }
    let tree = tree.filter(|t| !(check_flag && t.len() < 2))?;
    relocate_head_content(tree).ok()?;
    Some(tree)
}

/// `trim(s) or None`.
pub fn trim_or_none(s: Option<String>) -> Option<String> {
    s.map(|s| crate::trafilatura::text::trim(&s)).filter(|t| !t.is_empty())
}

/// Python `re.I` equality of one input char with a lowercase ASCII pattern letter.
fn eq_ignorecase(c: char, letter: char) -> bool {
    c.to_ascii_lowercase() == letter || (letter == 'i' && matches!(c, '\u{130}' | '\u{131}'))
}

const IMAGE_EXTENSIONS: &[&str] = &["avif", "bmp", "gif", "heic", "heif", "jpeg", "jpg", "png", "webp"];

/// `is_image_file`: at most 8192 code points, `[^\s]+\.(avif|bmp|gif|hei[cf]|jpe?g|png|webp)(\b|$)` under re.I.
pub fn is_image_file(src: Option<&str>) -> bool {
    let Some(s) = src else { return false };
    let chars: Vec<char> = s.chars().collect();
    if chars.len() > 8192 {
        return false;
    }
    (1..chars.len()).any(|k| {
        chars[k] == '.'
            && !py::is_space(chars[k - 1])
            && IMAGE_EXTENSIONS.iter().any(|ext| {
                let end = k + 1 + ext.len();
                end <= chars.len()
                    && chars[k + 1..end].iter().zip(ext.chars()).all(|(&c, l)| eq_ignorecase(c, l))
                    && chars.get(end).is_none_or(|&c| !py::is_word(c))
            })
    })
}

const PLACEHOLDER_IMAGES: &[&str] = &["blank", "dummy", "spacer", "placeholder", "pixel", "1x1", "transparent"];

/// Whether the file name of `src` (after the last `/`, before `?`) starts with a placeholder word.
fn is_placeholder(src: &str) -> bool {
    let path = src.split('?').next().unwrap_or_default();
    let name = path.rsplit('/').next().unwrap_or_default().to_lowercase();
    PLACEHOLDER_IMAGES.iter().any(|word| name.starts_with(word))
}

/// `image_src`: lazy-loading attributes, src, the first data-src* attribute pointing to an image file, then the
/// first image URL of a srcset attribute; a placeholder src only when nothing else is found.
pub fn image_src(el: Node) -> Option<String> {
    let mut placeholder = None;
    for attr in ["data-src", "data-lazy-src", "data-original", "src"] {
        let value = el.get(attr).unwrap_or_default();
        let src = py::strip(&value);
        if is_image_file(Some(src)) {
            if attr == "src" && is_placeholder(src) {
                placeholder = Some(src.to_owned());
                continue;
            }
            return Some(src.to_owned());
        }
    }
    let attrs = el.attrs();
    let data_srcs = attrs.iter().filter(|(a, _)| a.starts_with("data-src") && !a.contains("srcset")).map(|kv| &kv.1);
    if let Some(src) = data_srcs.into_iter().find(|v| is_image_file(Some(v))) {
        return Some(src.clone());
    }
    let variants = attrs.iter().map(|kv| kv.0.as_str()).filter(|a| a.contains("srcset") && !FIRST_SRCSETS.contains(a));
    for attr in FIRST_SRCSETS.iter().copied().chain(variants) {
        let value = el.get(attr).unwrap_or_default();
        let found = py::split(&value).map(|u| u.trim_end_matches(',')).find(|u| is_image_file(Some(u)));
        if let Some(url) = found.map(str::to_owned) {
            return Some(url);
        }
    }
    placeholder
}

const FIRST_SRCSETS: [&str; 2] = ["data-srcset", "srcset"];

/// `textfilter`: True when the element's text (or tail) should be discarded.
pub fn textfilter(el: Node) -> bool {
    let test = match el.text() {
        None => el.tail(),
        t => t,
    };
    let Some(t) = test.filter(|t| text_chars_test(Some(t))) else { return true };
    thread_local! {
        static FILTER: std::rc::Rc<Regex> = py::re::compile(&format!("^(?:{RE_FILTER})"), true);
    }
    FILTER.with(|re| py::splitlines(&t).any(|l| re.is_match(l)))
}
