//! trafilatura 2.4.0 metadata.py `examine_meta` and `extract_opengraph`: `<meta>` tags.
use super::json_metadata_authors::normalize_authors;
use crate::dom::{Node, Result};
use crate::hooks::Hooks;
use crate::py;
use crate::py::value::Value;
use crate::trafilatura::document::Document;
use crate::trafilatura::filters::py_lower;
use crate::trafilatura::meta_regexes::{CLEAN_META_TAGS, HTML_STRIP_TAGS};
use crate::trafilatura::metadata_meta::{
    is_space_only, keep_or, METANAME_AUTHOR, METANAME_DESCRIPTION, METANAME_IMAGE, METANAME_TAG, METANAME_TITLE,
    OG_AUTHOR, PROPERTY_AUTHOR,
};
use crate::trafilatura::text::trim;
use crate::trafilatura::xml_unescape::unescape;

const METANAME_PUBLISHER: &[&str] = &[
    "article:publisher",
    "citation_journal_title",
    "copyright",
    "dc.publisher",
    "dc:publisher",
    "dcterms.publisher",
    "publisher",
    "sailthru.publisher",
    "rbpubname",
];
/// The keys of `META_FIELDS`, in order.
const META_ATTRS: [&str; 3] = ["property", "name", "itemprop"];
const BACKUP_ORDER: [&str; 2] = ["application-name", "twitter:site"];

#[derive(Clone, Copy)]
enum Field {
    Author,
    Tags,
    Backup,
    Url,
    Title,
    Description,
    Sitename,
    Image,
}

/// `META_FIELDS[attr].get(key)`, with the `twitter:app:name` variants of `examine_meta` (no key is in two sets).
fn meta_field(attr: &str, key: &str) -> Option<Field> {
    Some(match (attr, key) {
        ("property", "article:tag") => Field::Tags,
        ("property", "article:publisher") => Field::Sitename,
        ("property", k) if PROPERTY_AUTHOR.contains(&k) => Field::Author,
        ("property", k) if METANAME_IMAGE.contains(&k) && !k.starts_with("og:") => Field::Image,
        ("name", "twitter:url") => Field::Url,
        ("name", "twitter:site" | "application-name") => Field::Backup,
        ("name", k) if METANAME_TAG.contains(&k) => Field::Tags,
        ("name", k) if METANAME_IMAGE.contains(&k) => Field::Image,
        ("name", k) if METANAME_PUBLISHER.contains(&k) => Field::Sitename,
        ("name", k) if METANAME_DESCRIPTION.contains(&k) => Field::Description,
        ("name", k) if METANAME_TITLE.contains(&k) => Field::Title,
        ("name", k) if METANAME_AUTHOR.contains(&k) => Field::Author,
        ("name", k) if k.contains("twitter:app:name") => Field::Backup,
        ("itemprop", "author") => Field::Author,
        ("itemprop", "description") => Field::Description,
        ("itemprop", "headline") => Field::Title,
        _ => return None,
    })
}

fn author_from(current: &Value, content: &str) -> Result<Value> {
    Ok(normalize_authors(current.as_str(), content)?.map_or(Value::None, Value::Str))
}

/// `normalize_tags`.
fn normalize_tags(tags: &str) -> String {
    CLEAN_META_TAGS.sub(&trim(&unescape(tags)), "")
}

/// `invert_citation_name`: "Last, First" as "First Last", lists of full names are left to the regular splitting.
fn invert_citation_name(name: &str) -> String {
    if let Some((last, first)) = name.split_once(',') {
        let (last, first) = (py::strip(last), py::strip(first));
        let single_name = !first.contains(',') && (!last.contains(' ') || !first.contains(' '));
        if !last.is_empty() && !first.is_empty() && single_name {
            return format!("{first} {last}");
        }
    }
    name.to_owned()
}

/// `extract_opengraph`, as the Document `examine_meta` starts from.
fn extract_opengraph(tree: Node, hooks: &dyn Hooks) -> Result<Document> {
    let mut doc = Document::default();
    for elem in tree.xpath_nodes(r#".//head/meta[starts-with(@property, "og:")]"#)? {
        let (property, content) = (elem.get("property").unwrap_or_default(), elem.get("content"));
        let Some(content) = content.filter(|c| !c.is_empty() && !is_space_only(c)) else { continue };
        match property.as_str() {
            "og:type" => doc.pagetype = Value::Str(py_lower(&content)?),
            "og:description" => doc.description = Value::Str(HTML_STRIP_TAGS.sub(&content, "")),
            "og:title" => doc.title = Value::Str(content),
            "og:site_name" => doc.sitename = Value::Str(content),
            "og:image" | "og:image:url" | "og:image:secure_url" => doc.image = Value::Str(content),
            "og:url" => {
                if !doc.url.truthy() && hooks.is_valid_url(&content)? {
                    doc.url = Value::Str(content);
                }
            }
            p if OG_AUTHOR.contains(&p) => doc.author = author_from(&Value::None, &content)?,
            _ => {}
        }
    }
    Ok(doc)
}

/// `examine_meta`: the Document and the backup sitename (Twitter and app names).
pub fn examine_meta(tree: Node, hooks: &dyn Hooks) -> Result<(Document, Option<String>)> {
    let mut m = extract_opengraph(tree, hooks)?;
    let mut tags: Vec<String> = Vec::new();
    let mut article_tags: Vec<usize> = Vec::new();
    let mut backups: Vec<(String, String)> = Vec::new();
    for elem in tree.xpath_nodes(".//head/meta[@content]")? {
        let content = py::strip(&HTML_STRIP_TAGS.sub(&elem.get("content").unwrap_or_default(), "")).to_owned();
        let Some(attr) = META_ATTRS.into_iter().find(|a| elem.has_attr(a)) else { continue };
        if content.is_empty() {
            continue;
        }
        let key = elem.get(attr).unwrap_or_default().to_lowercase();
        match meta_field(attr, &key) {
            Some(Field::Author) if key == "citation_author" => {
                m.author = author_from(&m.author, &invert_citation_name(&content))?;
            }
            Some(Field::Author) => m.author = author_from(&m.author, &content)?,
            // keyword lists hold several tags, article:tag usually one
            Some(Field::Tags) if attr == "name" => {
                tags.extend(normalize_tags(&content).split(',').map(str::to_owned));
            }
            Some(Field::Tags) => {
                article_tags.push(tags.len());
                tags.push(normalize_tags(&content));
            }
            Some(Field::Backup) => {
                if !backups.iter().any(|(k, _)| *k == key) {
                    backups.push((key, content));
                }
            }
            Some(Field::Url) => {
                if !m.url.truthy() && hooks.is_valid_url(&content)? {
                    m.url = Value::Str(content);
                }
            }
            Some(Field::Title) => keep_or(&mut m.title, &content),
            Some(Field::Description) => keep_or(&mut m.description, &content),
            Some(Field::Sitename) => keep_or(&mut m.sitename, &content),
            Some(Field::Image) => keep_or(&mut m.image, &content),
            None => {}
        }
    }
    // a single article:tag may hold the whole list, two parts can be a name ("Smith, John")
    if let [pos] = article_tags[..] {
        if tags[pos].matches(',').count() > 1 {
            let parts: Vec<String> = tags[pos].split(',').map(str::to_owned).collect();
            drop(tags.splice(pos..=pos, parts));
        }
    }
    m.tags = Value::List(tags.into_iter().filter(|tag| !py::strip(tag).is_empty()).map(Value::Str).collect());
    // twitter:app:name variants come last, in document order
    let preferred = BACKUP_ORDER.iter().find_map(|name| backups.iter().find(|(key, _)| key == name));
    Ok((m, preferred.or(backups.first()).map(|(_, content)| content.clone())))
}
