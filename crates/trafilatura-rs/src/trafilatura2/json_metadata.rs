//! trafilatura 2.4.0 json_metadata.py: JSON-LD metadata from parsed data (`extract_json`, `process_parent`); the
//! text side (`normalize_json`, `extract_json_parse_error`) is in json_metadata_text. Malformed items are skipped
//! since 2.4.0; what still raises is swallowed by `extract_metadata`, keeping the fields already set.
use super::json_metadata_authors::normalize_authors;
use super::meta_regexes::JSON_SCHEMA_ORG;
use super::metadata_lang::language_code;
use crate::dom::{Error, Result};
use crate::py;
use crate::py::json::{loads, LoadError};
use crate::py::value::Value;
use crate::trafilatura::document::Document;
use crate::trafilatura::json_metadata::{is_plausible_sitename, JSON_OGTYPE_SCHEMA};

const JSON_ARTICLE_SCHEMA: &[&str] = &[
    "advertisercontentarticle",
    "analysisnewsarticle",
    "article",
    "askpublicnewsarticle",
    "backgroundnewsarticle",
    "blogposting",
    "discussionforumposting",
    "medicalscholarlyarticle",
    "newsarticle",
    "opinionnewsarticle",
    "report",
    "reportagenewsarticle",
    "reviewnewsarticle",
    "satiricalarticle",
    "scholarlyarticle",
    "socialmediaposting",
    "liveblogposting",
    "techarticle",
];
const JSON_PUBLISHER_SCHEMA: &[&str] = &[
    "educationalorganization",
    "governmentorganization",
    "newsmediaorganization",
    "ngo",
    "organization",
    "researchorganization",
    "webpage",
    "website",
];
const AUTHOR_ATTRS: [&str; 3] = ["givenName", "additionalName", "familyName"];
const MAX_KEYWORDS: usize = 50;

/// `JSON_SCHEMA_TYPES`.
fn is_schema_type(t: &str) -> bool {
    JSON_OGTYPE_SCHEMA.contains(&t) || JSON_PUBLISHER_SCHEMA.contains(&t) || t == "person"
}

/// `utils.as_list`, a missing key counting as None.
fn as_list(v: Option<&Value>) -> &[Value] {
    match v {
        None | Some(Value::None) => &[],
        Some(Value::List(items)) => items,
        Some(other) => std::slice::from_ref(other),
    }
}

fn truthy_get<'a>(item: &'a Value, key: &str) -> Option<&'a Value> {
    item.get(key).filter(|v| v.truthy())
}

fn set_author(metadata: &mut Document, author_string: &str) -> Result<()> {
    let current = metadata.author.as_str().map(str::to_owned);
    metadata.author = normalize_authors(current.as_deref(), author_string)?.map_or(Value::None, Value::Str);
    Ok(())
}

/// `_json_author_name`.
fn json_author_name(author: &Value) -> Option<String> {
    if let Value::Str(name) = author {
        return Some(name.clone());
    }
    if !matches!(author, Value::Dict(_)) {
        return None;
    }
    if let Some(types) = author.get("@type") {
        if !as_list(Some(types)).iter().filter_map(Value::as_str).any(|t| t.to_lowercase() == "person") {
            return None;
        }
    }
    match author.get("name") {
        Some(Value::List(names)) => {
            let joined = names.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("; ");
            Some(joined.trim_matches([';', ' ']).to_owned())
        }
        Some(name @ Value::Dict(_)) => name.get("name").and_then(Value::as_str).map(str::to_owned),
        Some(name) => name.as_str().map(str::to_owned),
        None if author.get("givenName").is_some() && author.get("familyName").is_some() => {
            let parts: Vec<&str> = AUTHOR_ATTRS.iter().filter_map(|x| author.get(x).and_then(Value::as_str)).collect();
            Some(parts.join(" "))
        }
        None => None,
    }
}

/// `_json_keywords`.
fn json_keywords(value: &Value) -> Vec<Value> {
    let items: Vec<&str> = match value {
        Value::Str(s) => s.split(',').collect(),
        other => as_list(Some(other)).iter().filter_map(Value::as_str).collect(),
    };
    let keywords: Vec<Value> = items
        .into_iter()
        .map(py::strip)
        .filter(|kw| !kw.is_empty() && !kw.starts_with("http://") && !kw.starts_with("https://"))
        .map(Value::str)
        .collect();
    if keywords.len() <= MAX_KEYWORDS {
        keywords
    } else {
        Vec::new()
    }
}

/// The author loop of `process_parent` for article types.
fn process_authors(content: &Value, metadata: &mut Document) -> Result<()> {
    let parsed;
    let mut authors = content.get("author");
    if let Some(Value::Str(s)) = authors {
        match loads(s) {
            Ok(v) => {
                parsed = v;
                authors = Some(&parsed);
            }
            Err(LoadError::Decode) => {}
            Err(LoadError::Other) => return Err(Error::Value("json.loads".into())),
            Err(LoadError::Unsupported) => return Err(Error::Unsupported("json.loads".into())),
        }
    }
    for author in as_list(authors) {
        if let Some(name) = json_author_name(author) {
            set_author(metadata, &name)?;
        }
    }
    Ok(())
}

/// `process_parent`.
fn process_parent(parents: &[&Value], metadata: &mut Document, backup_sitename: Option<&str>) -> Result<()> {
    let mut webpage_name = Value::None;
    for content in parents.iter().filter(|c| matches!(c, Value::Dict(_))) {
        if let Some(publisher @ Value::Dict(_)) = content.get("publisher") {
            let name = publisher.get("name").cloned().unwrap_or_default();
            if is_plausible_sitename(metadata, &name, None)? {
                metadata.sitename = name;
            }
        }
        if !metadata.language.truthy() {
            let code = content.get("inLanguage").and_then(Value::as_str).and_then(language_code);
            metadata.language = code.map_or(Value::None, Value::Str);
        }
        let Some(types) = truthy_get(content, "@type") else { continue };
        let content_types = as_list(Some(types));
        let recognized = content_types.iter().filter_map(Value::as_str).find(|t| is_schema_type(&t.to_lowercase()));
        let content_type = recognized.map_or_else(|| content_types[0].to_py_str(), str::to_owned).to_lowercase();
        let ct = content_type.as_str();
        if JSON_OGTYPE_SCHEMA.contains(&ct) && !metadata.pagetype.truthy() {
            metadata.pagetype = Value::str(ct);
        }
        if JSON_PUBLISHER_SCHEMA.contains(&ct) {
            let candidate = ["name", "legalName", "alternateName"].into_iter().find_map(|k| truthy_get(content, k));
            // a WebPage name is usually the page title: last resort only
            if ct == "webpage" {
                if let Some(name @ Value::Str(_)) = candidate.filter(|_| !webpage_name.truthy()) {
                    webpage_name = name.clone();
                }
            } else if let Some(candidate) = candidate {
                if is_plausible_sitename(metadata, candidate, Some(ct))? {
                    metadata.sitename = candidate.clone();
                }
            }
        } else if ct == "person" {
            if let Some(name) = content.get("name").and_then(Value::as_str).filter(|n| !n.starts_with("http")) {
                set_author(metadata, name)?;
            }
        } else if JSON_ARTICLE_SCHEMA.contains(&ct) {
            process_authors(content, metadata)?;
            if let Some(sections) = content.get("articleSection").filter(|_| !metadata.categories.truthy()) {
                let sections = as_list(Some(sections)).iter().filter(|s| s.as_str().is_some_and(|s| !s.is_empty()));
                metadata.categories = Value::List(sections.cloned().collect());
            }
            if let Some(keywords) = content.get("keywords").filter(|_| !metadata.tags.truthy()) {
                metadata.tags = Value::List(json_keywords(keywords));
            }
            if !metadata.title.truthy() {
                if let Some(name) = content.get("name").filter(|_| ct == "article") {
                    metadata.title = name.clone();
                } else if let Some(headline) = content.get("headline") {
                    metadata.title = headline.clone();
                }
            }
        }
    }
    if backup_sitename.is_none_or(str::is_empty) && is_plausible_sitename(metadata, &webpage_name, Some("webpage"))? {
        metadata.sitename = webpage_name;
    }
    Ok(())
}

/// `is_schema_org_context`: a string, an object with a schema.org `@vocab`, or a list containing one of these.
fn is_schema_org_context(context: Option<&Value>) -> bool {
    match context {
        Some(Value::Str(s)) => JSON_SCHEMA_ORG.match_(s).is_some(),
        Some(object @ Value::Dict(_)) => is_schema_org_context(object.get("@vocab")),
        Some(Value::List(items)) => items.iter().any(|item| is_schema_org_context(Some(item))),
        _ => false,
    }
}

/// `extract_json_image`; `parents` stands for the `references` dict (a later node with the same `@id` wins).
fn extract_json_image<'a>(value: Option<&'a Value>, parents: &[&'a Value]) -> Option<String> {
    for mut item in as_list(value) {
        if matches!(item, Value::Dict(_)) {
            if truthy_get(item, "url").is_none() && truthy_get(item, "contentUrl").is_none() {
                if let Some(reference) = item.get("@id").and_then(Value::as_str) {
                    let is_referred = |node: &&&Value| node.get("@id").and_then(Value::as_str) == Some(reference);
                    if let Some(node) = parents.iter().rev().find(is_referred) {
                        item = *node;
                    }
                }
            }
            let url = match truthy_get(item, "url") {
                Some(url) => Some(url),
                None => item.get("contentUrl"),
            };
            let Some(url) = url else { continue };
            item = url;
        }
        if let Some(url) = item.as_str().map(py::strip).filter(|url| !url.is_empty()) {
            return Some(url.to_owned());
        }
    }
    None
}

/// `extract_json`: the schema.org blocks are collected first, then processed once.
pub fn extract_json(schema: &Value, metadata: &mut Document, backup_sitename: Option<&str>) -> Result<()> {
    let mut parents: Vec<&Value> = Vec::new();
    for parent in as_list(Some(schema)).iter().filter(|p| matches!(p, Value::Dict(_))) {
        if !is_schema_org_context(parent.get("@context")) {
            continue;
        }
        let is_liveblog = |t: &&str| t.to_lowercase().contains("liveblogposting");
        let updates = parent.get("@type").and_then(Value::as_str).filter(is_liveblog).and(parent.get("liveBlogUpdate"));
        if let Some(graph) = parent.get("@graph") {
            parents.extend(as_list(Some(graph)));
        } else if let Some(updates) = updates {
            parents.extend(as_list(Some(updates)));
        } else {
            parents.push(parent);
        }
    }
    if !metadata.image.truthy() {
        for node in parents.iter().filter(|n| matches!(n, Value::Dict(_))) {
            let mut kinds = as_list(node.get("@type")).iter().filter_map(Value::as_str);
            if kinds.any(|kind| JSON_ARTICLE_SCHEMA.contains(&kind.to_lowercase().as_str())) {
                metadata.image = extract_json_image(node.get("image"), &parents).map_or(Value::None, Value::Str);
                if metadata.image.truthy() {
                    break;
                }
            }
        }
    }
    process_parent(&parents, metadata, backup_sitename)
}
