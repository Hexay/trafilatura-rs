//! Parsing of one location step into a `Step` (grammar in pred.rs). Splitting is quote- and bracket-aware:
//! trafilatura 2.x regex arguments contain `[`, `]`, `(`, `)` and `|`.
use super::pred::{AttrTests, Preds, Step, UnionKind, UnionTest};
use aho_corasick::AhoCorasick;
use regex::Regex;
use std::sync::LazyLock;

const ATTRS: &str = r"@[\w-]+(?:\s*\|\s*@[\w-]+)*";

static STR_FN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r#"^(contains|starts-with)\(\s*({ATTRS})\s*,\s*(["'])(.*?)["']\s*\)$"#)).unwrap()
});
static TRANSLATE_FN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^(contains|starts-with)\(\s*translate\(\s*@([\w-]+)\s*,\s*["']([A-Za-z]+)["']\s*,\s*["']([a-z]+)["']\s*\)\s*,\s*["']([^"']*)["']\s*\)$"#).unwrap()
});
static RE_TEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r#"^re:test\(\s*({ATTRS})\s*,\s*'([^']*)'\s*(?:,\s*'([^']*)'\s*)?\)$"#)).unwrap()
});
static EQUALS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^@([\w-]+)\s*=\s*(["'])(.*?)["']$"#).unwrap());
static PRESENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^@([\w-]+)$").unwrap());
static MIN_TEXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^string-length\(normalize-space\(\)\)\s*>=\s*(\d+)$").unwrap());
static CHILD_EQUALS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^([A-Za-z_][\w-]*)\s*=\s*(["'])(.*?)["']$"#).unwrap());

/// Splits `s` at top-level (outside quotes, parentheses and brackets) occurrences of `sep`.
pub(crate) fn split_top<'a>(s: &'a str, sep: &str) -> Vec<&'a str> {
    let (mut depth, mut quote, mut start, mut parts) = (0i32, None, 0, Vec::new());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == b'"' || c == b'\'' => quote = Some(c),
            None if c == b'(' || c == b'[' => depth += 1,
            None if c == b')' || c == b']' => depth -= 1,
            None if depth == 0 && s[i..].starts_with(sep) => {
                parts.push(&s[start..i]);
                i += sep.len();
                start = i;
                continue;
            }
            None => {}
        }
        i += 1;
    }
    parts.push(&s[start..]);
    parts
}

/// `head[g1][g2]...` -> (head, group bodies); None when the brackets don't close cleanly.
fn bracket_groups(s: &str) -> Option<(&str, Vec<&str>)> {
    let first = s.find('[').unwrap_or(s.len());
    let (head, mut rest) = s.split_at(first);
    let mut groups = Vec::new();
    while !rest.is_empty() {
        let (depth0, mut depth, mut quote, mut end) = (rest.strip_prefix('[')?, 0i32, None, None);
        for (i, c) in depth0.char_indices() {
            match (quote, c) {
                (Some(q), _) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '"' | '\'') => quote = Some(c),
                (None, '[' | '(') => depth += 1,
                (None, ')') => depth -= 1,
                (None, ']') if depth == 0 => {
                    end = Some(i);
                    break;
                }
                (None, ']') => depth -= 1,
                _ => {}
            }
        }
        let end = end?;
        groups.push(depth0[..end].trim());
        rest = depth0[end + 1..].trim_start();
    }
    Some((head, groups))
}

fn tag_group(g: &str) -> Option<Vec<String>> {
    let inner = g.strip_prefix('(').and_then(|x| x.strip_suffix(')')).unwrap_or(g);
    split_top(inner, " or ")
        .into_iter()
        .map(|t| t.trim().strip_prefix("self::").filter(|n| super::is_name(n)).map(str::to_owned))
        .collect()
}

fn attr_names(list: &str) -> Vec<Vec<u8>> {
    list.split('|').map(|a| a.trim().trim_start_matches('@').as_bytes().to_vec()).collect()
}

pub(crate) fn parse_step(b: &str) -> Option<Step> {
    let (head, groups) = bracket_groups(b.strip_prefix(".//")?)?;
    let mut tags = match head {
        "*" => None,
        name if super::is_name(name) => Some(vec![name.to_owned()]),
        _ => return None,
    };
    let mut groups = groups.as_slice();
    if tags.is_none() {
        if let Some(t) = groups.first().and_then(|g| tag_group(g)) {
            tags = Some(t);
            groups = &groups[1..];
        }
    }
    let mut preds = Vec::new();
    for g in groups {
        match no_descendants(g) {
            Some(names) => preds.extend(names.into_iter().map(|n| Preds { not_desc: vec![n], ..Preds::default() })),
            None => preds.push(parse_preds(g)?),
        }
    }
    Some(Step::new(tags, preds))
}

/// `not(.//a or .//b ...)` with several names -> the names (none may be below the element).
fn no_descendants(group: &str) -> Option<Vec<String>> {
    let inner = enclosed(group.strip_prefix("not")?)?;
    let names: Option<Vec<String>> = split_top(inner, " or ")
        .into_iter()
        .map(|t| t.trim().strip_prefix(".//").filter(|n| super::is_name(n)).map(str::to_owned))
        .collect();
    names.filter(|n| n.len() > 1)
}

/// The inside of `(...)` when the opening parenthesis closes at the very end.
fn enclosed(s: &str) -> Option<&str> {
    s.strip_prefix('(')?.strip_suffix(')').filter(|inner| balanced(inner))
}

fn balanced(s: &str) -> bool {
    let (mut depth, mut quote) = (0i32, None);
    for c in s.bytes() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == b'"' || c == b'\'' => quote = Some(c),
            None if c == b'(' || c == b'[' => depth += 1,
            None if c == b')' || c == b']' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            None => {}
        }
    }
    depth == 0 && quote.is_none()
}

const LEAD_HEADING: [&str; 2] = ["not(.//h1)", "not(.//h2[not(//h1) and not(preceding::h2)])"];

/// A parenthesised conjunction: an attribute guard and its `re:test`, or the lead-heading test.
fn parse_conjunction(inner: &str, preds: &mut Preds) -> Option<()> {
    let parts: Vec<&str> = split_top(inner, " and ").into_iter().map(str::trim).collect();
    if parts == LEAD_HEADING {
        preds.no_lead_heading = true;
        return Some(());
    }
    let [guard, test] = parts[..] else { return None };
    let mut guarded: Vec<&str> =
        split_top(enclosed(guard).unwrap_or(guard), " or ").into_iter().map(str::trim).collect();
    let c = RE_TEST.captures(test)?;
    let mut tested: Vec<&str> = c[1].split('|').map(str::trim).collect();
    guarded.sort_unstable();
    tested.sort_unstable();
    (guarded == tested && guarded.iter().all(|a| PRESENT.is_match(a))).then_some(())?;
    preds.unions.push(UnionTest { names: attr_names(&c[1]), kind: regex_kind(&c), guarded: true });
    Some(())
}

fn regex_kind(c: &regex::Captures) -> UnionKind {
    let ignorecase = c.get(3).is_some_and(|f| f.as_str().contains('i'));
    if crate::py::re::has_lookaround(&c[2]) {
        UnionKind::Fancy(crate::py::re::compile_fancy(&c[2], ignorecase))
    } else {
        UnionKind::Regex(crate::py::re::compile(&c[2], ignorecase))
    }
}

/// `not(self::a or ...)` / `not(.//name)` / `not(ancestor::name)`.
fn parse_not(atom: &str, preds: &mut Preds) -> Option<()> {
    let inner = atom.strip_prefix("not(")?.strip_suffix(')')?.trim();
    if let Some(name) = inner.strip_prefix(".//") {
        preds.not_desc.push(super::is_name(name).then(|| name.to_owned())?);
    } else if let Some(name) = inner.strip_prefix("ancestor::") {
        preds.not_anc.push(super::is_name(name).then(|| name.to_owned())?);
    } else {
        preds.not_self.push(tag_group(inner)?);
    }
    Some(())
}

type Group = (Vec<u8>, Option<String>, Vec<String>, Vec<Vec<u8>>, Vec<Vec<u8>>, bool);

fn group<'g>(groups: &'g mut Vec<Group>, attr: &[u8], map_key: Option<String>) -> &'g mut Group {
    let i = match groups.iter().position(|g| g.0 == attr && g.1 == map_key) {
        Some(i) => i,
        None => {
            groups.push((attr.to_vec(), map_key, vec![], vec![], vec![], false));
            groups.len() - 1
        }
    };
    &mut groups[i]
}

fn parse_preds(body: &str) -> Option<Preds> {
    let mut groups: Vec<Group> = Vec::new();
    let mut preds = Preds::default();
    for atom in split_top(body, " or ").into_iter().map(str::trim) {
        if atom.starts_with("not(") {
            parse_not(atom, &mut preds)?;
        } else if let Some(inner) = enclosed(atom) {
            parse_conjunction(inner, &mut preds)?;
        } else if let Some(c) = MIN_TEXT.captures(atom) {
            preds.min_text = Some(c[1].parse().ok()?);
        } else if let Some(c) = RE_TEST.captures(atom) {
            preds.unions.push(UnionTest { names: attr_names(&c[1]), kind: regex_kind(&c), guarded: false });
        } else if let Some(c) = STR_FN.captures(atom) {
            let names = attr_names(&c[2]);
            let needle = c[4].as_bytes().to_vec();
            let starts = &c[1] == "starts-with";
            if names.len() > 1 {
                let kind = if starts { UnionKind::StartsWith(needle) } else { UnionKind::Contains(needle) };
                preds.unions.push(UnionTest { names, kind, guarded: false });
            } else if starts {
                group(&mut groups, &names[0], None).3.push(needle);
            } else {
                group(&mut groups, &names[0], None).2.push(c[4].to_owned());
            }
        } else if let Some(c) = TRANSLATE_FN.captures(atom) {
            let g = group(&mut groups, c[2].as_bytes(), Some(format!("{}\0{}", &c[3], &c[4])));
            if &c[1] == "starts-with" {
                g.3.push(c[5].as_bytes().to_vec());
            } else {
                g.2.push(c[5].to_owned());
            }
        } else if let Some(c) = EQUALS.captures(atom) {
            group(&mut groups, c[1].as_bytes(), None).4.push(c[3].as_bytes().to_vec());
        } else if let Some(c) = CHILD_EQUALS.captures(atom) {
            preds.child_equals.push((c[1].as_bytes().to_vec(), c[3].as_bytes().to_vec()));
        } else {
            let c = PRESENT.captures(atom)?;
            group(&mut groups, c[1].as_bytes(), None).5 = true;
        }
    }
    preds.tests = groups
        .into_iter()
        .map(|(name, map_key, contains, starts, equals, present)| {
            let map = map_key.map(|k| {
                let (from, to) = k.split_once('\0').expect("key");
                let mut m: [u8; 256] = std::array::from_fn(|i| i as u8);
                // XPath translate: extra source chars (no target) are deleted; our expressions never have any.
                assert_eq!(from.len(), to.len(), "translate with deletions is not supported");
                for (f, t) in from.bytes().zip(to.bytes()) {
                    m[f as usize] = t;
                }
                m
            });
            let contains = (!contains.is_empty()).then(|| AhoCorasick::new(&contains).expect("patterns"));
            AttrTests { name, map, contains, starts, equals, present }
        })
        .collect();
    Some(preds)
}
