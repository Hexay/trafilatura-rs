//! trafilatura 2.4.0 justext_lite.py: whitespace normalisation and the paragraph classes.
use crate::py;

const LENGTH_LOW: usize = 50;
const LENGTH_HIGH: usize = 150;
const MAX_LINK_DENSITY: f64 = 0.25;

#[derive(Clone, Copy, PartialEq)]
pub enum Class {
    Bad,
    Short,
    NearGood,
    Good,
}

/// `_normalize`: each whitespace run becomes a newline if it holds a line break, else a space.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run: Option<bool> = None;
    for c in text.chars() {
        if py::is_space(c) {
            run = Some(run.unwrap_or(false) || c == '\n' || c == '\r');
            continue;
        }
        if let Some(line_break) = run.take() {
            out.push(if line_break { '\n' } else { ' ' });
        }
        out.push(c);
    }
    if let Some(line_break) = run {
        out.push(if line_break { '\n' } else { ' ' });
    }
    out
}

/// `_classify`.
pub fn classify(text: &str, link_chars: usize, in_select: bool) -> Class {
    let length = py::len(text);
    if link_chars as f64 / length as f64 > MAX_LINK_DENSITY || in_select || text.contains('\u{a9}') {
        Class::Bad
    } else if length < LENGTH_LOW {
        if link_chars > 0 {
            Class::Bad
        } else {
            Class::Short
        }
    } else if length > LENGTH_HIGH {
        Class::Good
    } else {
        Class::NearGood
    }
}

/// `_nearest`: the nearest class outside `skip` on each side, `Bad` at the ends.
fn nearest(classes: &[Class], skip: &[Class]) -> (Vec<Class>, Vec<Class>) {
    let scan = |order: &mut dyn Iterator<Item = &Class>| {
        let mut last = Class::Bad;
        order
            .map(|cls| {
                let seen = last;
                if !skip.contains(cls) {
                    last = *cls;
                }
                seen
            })
            .collect::<Vec<_>>()
    };
    let left = scan(&mut classes.iter());
    let mut right = scan(&mut classes.iter().rev());
    right.reverse();
    (left, right)
}

/// `_revise`: short and near-good paragraphs follow their neighbours.
pub fn revise(classes: &mut [Class]) {
    let (prev_gb, next_gb) = nearest(classes, &[Class::Short, Class::NearGood]);
    let (prev_any, next_any) = nearest(classes, &[Class::Short]);
    for i in 0..classes.len() {
        if classes[i] != Class::Short {
            continue;
        }
        let (prev, next) = (prev_gb[i], next_gb[i]);
        classes[i] = if prev == next {
            prev
        } else {
            let near = if prev == Class::Bad { prev_any[i] } else { next_any[i] };
            if near == Class::NearGood {
                Class::Good
            } else {
                Class::Bad
            }
        };
    }
    let (prev_gb, next_gb) = nearest(classes, &[Class::NearGood]);
    for i in 0..classes.len() {
        if classes[i] == Class::NearGood {
            let bad = prev_gb[i] == Class::Bad && next_gb[i] == Class::Bad;
            classes[i] = if bad { Class::Bad } else { Class::Good };
        }
    }
}
