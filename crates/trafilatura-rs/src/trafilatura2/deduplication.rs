//! trafilatura 2.4.0 deduplication.py: `content_fingerprint` (the `Simhash` is unchanged; token sampling is not)
//! and `duplicate_test`.
use super::settings::Options;
use crate::dom::{Node, Result};
use crate::py;
use crate::trafilatura::deduplication::{simhash_hex, Lru};
use crate::trafilatura::text::trim;

/// `_is_word_with_marks`: letters or digits plus combining marks.
fn is_word_with_marks(token: &str) -> bool {
    let mut has_alnum = false;
    for c in token.chars() {
        if py::is_alnum(c) {
            has_alnum = true;
        } else if !py::is_mark(c) {
            return false;
        }
    }
    has_alnum
}

/// `t.isalnum() or (not t.isascii() and _is_word_with_marks(t))`.
fn is_word(token: &str) -> bool {
    (!token.is_empty() && token.chars().all(py::is_alnum)) || (!token.is_ascii() && is_word_with_marks(token))
}

/// `sample_tokens(inputstring, length=64)`.
fn sample_tokens(input: &str) -> Vec<String> {
    const LENGTH: usize = 64;
    let stripped = py::split(input).map(|t| t.trim_matches(|c: char| c.is_ascii_punctuation()));
    let mut tokens: Vec<String> = stripped.filter(|t| is_word(t)).map(str::to_owned).collect();
    if tokens.is_empty() {
        let spaced: String = input.chars().map(|c| if py::is_punctuation(c) { ' ' } else { c }).collect();
        tokens = py::split(&spaced).filter(|t| is_word(t)).map(str::to_owned).collect();
    }
    for i in (1..=4).rev() {
        let sample: Vec<String> = tokens.iter().filter(|t| py::len(t) > i).cloned().collect();
        if sample.len() * 2 >= LENGTH {
            return sample;
        }
    }
    tokens
}

/// `content_fingerprint`.
pub fn content_fingerprint(content: &str) -> String {
    let tokens = sample_tokens(content);
    simhash_hex(&tokens.iter().map(String::as_str).collect::<Vec<_>>())
}

/// `duplicate_test`: each text is counted once per extraction (`Lru::count_once`).
pub fn duplicate_test(el: Node, options: &Options, lru: &mut Lru) -> Result<bool> {
    let test = trim(&el.itertext(true)?.join(" "));
    let previous = lru.count_once(&test);
    Ok(py::len(&test) > options.min_duplcheck_size && previous > options.max_repetitions as i64)
}
