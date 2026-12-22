//! trafilatura 2.4.0 text helpers of utils.py that differ from 1.11's (`trafilatura::text`): zero-width joiners
//! are kept as characters but never count as text.
use crate::py;
use crate::trafilatura::text::trim;
use std::borrow::Cow;

const ZERO_WIDTH_JOINERS: [char; 2] = ['\u{200c}', '\u{200d}'];

fn without_joiners(s: &str) -> Cow<'_, str> {
    if s.contains(ZERO_WIDTH_JOINERS) {
        s.replace(ZERO_WIDTH_JOINERS, "").into()
    } else {
        s.into()
    }
}

/// `text_chars_test`.
pub fn text_chars_test(s: Option<&str>) -> bool {
    s.is_some_and(|s| {
        let s = without_joiners(s);
        !s.is_empty() && !s.chars().all(py::is_space)
    })
}

/// `remove_control_characters`, borrowing when nothing is removed.
pub fn without_control_characters(s: &str) -> Cow<'_, str> {
    // branch-free per chunk so the scan vectorizes
    let plain = |c: &[u8]| c.iter().fold(true, |acc, &b| acc & matches!(b, b'\t'..=b'\r' | 0x1c..=0x7e));
    if s.as_bytes().chunks(64).all(plain) {
        return s.into();
    }
    let keep = |c: char| py::is_printable(c) || py::is_space(c) || ZERO_WIDTH_JOINERS.contains(&c);
    if s.chars().all(keep) {
        return s.into();
    }
    s.chars().filter(|&c| keep(c)).collect::<String>().into()
}

/// `remove_control_characters`.
pub fn remove_control_characters(s: &str) -> String {
    without_control_characters(s).into_owned()
}

/// `line_processing`.
pub fn line_processing(line: &str, preserve_space: bool, trailing_space: bool) -> Option<String> {
    let replaced = line.replace("&#13;", "\r").replace("&#10;", "\n").replace("&nbsp;", "\u{a0}");
    let mut new_line = remove_control_characters(&replaced);
    if !preserve_space {
        new_line = trim(&new_line);
        if new_line.is_empty() {
            return None;
        }
        if trailing_space {
            let before = if line.chars().next().is_some_and(py::is_space) { " " } else { "" };
            let after = if line.chars().next_back().is_some_and(py::is_space) { " " } else { "" };
            new_line = format!("{before}{new_line}{after}");
        }
    }
    let only_joiners = new_line.contains(ZERO_WIDTH_JOINERS) && py::strip(&without_joiners(&new_line)).is_empty();
    (!only_joiners).then_some(new_line)
}

/// `sanitize`.
pub fn sanitize(text: &str, preserve_space: bool, trailing_space: bool) -> Option<String> {
    if trailing_space {
        return line_processing(text, preserve_space, true);
    }
    let lines: Vec<String> = py::splitlines(text)
        .filter_map(|l| line_processing(l, preserve_space, false))
        .filter(|l| !l.is_empty())
        .collect();
    Some(lines.join("\n").replace('\u{2424}', ""))
}
