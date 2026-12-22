//! Predicate atoms on an element's text and headings (grammar in pred.rs).
use super::super::iter::traverse_next;
use super::super::raw::P;
use super::super::{cstr, ELEMENT};
use libxml2_sys as ffi;

/// `string-length(normalize-space()) >= min`: XPath whitespace is space, tab, CR and LF; length counts code points.
pub(super) unsafe fn normalized_len_at_least(n: P, min: usize) -> bool {
    let s = ffi::xmlNodeGetContent(n);
    let (mut len, mut pending_space) = (0usize, false);
    for &b in cstr(s).as_bytes() {
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            pending_space = len > 0;
        } else if b & 0xC0 != 0x80 {
            len += 1 + usize::from(pending_space);
            pending_space = false;
        }
    }
    ffi::xmlFree.expect("xmlFree")(s as *mut _);
    len >= min
}

unsafe fn named(n: P, name: &str) -> bool {
    (*n).type_ == ELEMENT && cstr((*n).name) == name
}

/// Elements named `name` strictly below `top`, document order.
unsafe fn descendants(top: P, name: &'static str) -> impl Iterator<Item = P> {
    let mut n = top;
    std::iter::from_fn(move || loop {
        n = unsafe { traverse_next(top, n) };
        if n.is_null() || unsafe { named(n, name) } {
            return (!n.is_null()).then_some(n);
        }
    })
}

unsafe fn is_ancestor(a: P, n: P) -> bool {
    let mut p = (*n).parent;
    while !p.is_null() && p != a {
        p = (*p).parent;
    }
    !p.is_null()
}

/// `not(.//h1) and not(.//h2[not(//h1) and not(preceding::h2)])`: no h1 below `n`, and no h2 below it that leads
/// an h1-less document (every earlier h2 being one of its ancestors).
pub(super) unsafe fn no_lead_heading(n: P) -> bool {
    if descendants(n, "h1").next().is_some() {
        return false;
    }
    let doc = (*n).doc as P;
    assert!(!doc.is_null(), "libxml2 nodes belong to a document");
    if descendants(doc, "h1").next().is_some() {
        return true;
    }
    !descendants(n, "h2").any(|h2| descendants(doc, "h2").take_while(|&x| x != h2).all(|x| is_ancestor(x, h2)))
}
