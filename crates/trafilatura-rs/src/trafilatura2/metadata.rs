//! trafilatura 2.4.0 metadata.py `extract_metadata` with the JSON-LD and sitename steps around it.
use super::json_metadata::extract_json;
use super::json_metadata_text::{extract_json_parse_error, normalize_json, normalize_json_values};
use super::meta_regexes::{HOSTNAME_REGEX, JSON_MINIFY, JSON_WRAPPER};
use super::metadata_clean::clean_and_trim;
use super::metadata_fields::{extract_author, extract_catstags, extract_license, extract_title, extract_url};
use super::metadata_lang::extract_language;
use super::metadata_meta::examine_meta;
use super::metadata_title::{examine_title_element, strip_site_suffix, title_from_headline};
use crate::dom::{Ctx, Error, Node, Result};
use crate::htmldate::find_date;
use crate::py::case::{is_cased, title};
use crate::py::json::{loads_with, LoadError};
use crate::py::pyre::group;
use crate::py::value::Value;
use crate::trafilatura::core::Request;
use crate::trafilatura::document::Document;
use crate::trafilatura::links::join;
use crate::trafilatura::meta_regexes::META_URL;
use crate::trafilatura::metadata::{blacklist_author, date_params};
use crate::trafilatura::settings::Options;

/// `json.loads(text, strict=False)`, None for a JSONDecodeError.
fn load_json(text: &str) -> Result<Option<Value>> {
    match loads_with(text, false) {
        Ok(schema) => Ok(Some(schema)),
        Err(LoadError::Decode) => Ok(None),
        Err(LoadError::Other) => Err(Error::Value("json.loads".into())),
        Err(LoadError::Unsupported) => Err(Error::Unsupported("json.loads".into())),
    }
}

/// `extract_meta_json`: may fail half-way with fields already set, like Python. The data is parsed before its
/// strings are normalized; only unparsable text is normalized first, then left to the regexes.
fn extract_meta_json(tree: Node, metadata: &mut Document, backup_sitename: Option<&str>) -> Result<()> {
    let scripts = tree.xpath_nodes(r#".//script[@type="application/ld+json" or @type="application/settings+json"]"#)?;
    for elem in scripts {
        let Some(text) = elem.text().filter(|t| !t.is_empty()) else { continue };
        let unwrapped = JSON_WRAPPER.sub(&text, "");
        let element_text = JSON_MINIFY.sub_with(&unwrapped, 0, |caps| group(caps, 1).unwrap_or("").to_owned());
        let schema = match load_json(&element_text)? {
            Some(schema) => normalize_json_values(schema),
            None => {
                let element_text = normalize_json(&element_text);
                match load_json(&element_text)? {
                    Some(schema) => schema,
                    None => {
                        extract_json_parse_error(&element_text, metadata)?;
                        continue;
                    }
                }
            }
        };
        extract_json(&schema, metadata, backup_sitename)?;
    }
    Ok(())
}

/// `str.islower()`.
fn is_lower(s: &str) -> bool {
    let mut cased = false;
    for c in s.chars() {
        if is_cased(c) && !c.is_lowercase() {
            return false;
        }
        cased |= c.is_lowercase();
    }
    cased
}

/// The sitename steps of `extract_metadata`: URLs dropped, a host name of the `<title>` segments, '@' prefix,
/// capitalization, then the host of the URL.
fn fix_sitename(tree: Node, metadata: &mut Document) -> Result<()> {
    let is_url = |s: &str| {
        let lowered = s.to_lowercase();
        ["http://", "https://", "www."].iter().any(|prefix| lowered.starts_with(prefix))
    };
    let mut sitename = match &metadata.sitename {
        Value::Str(s) if !s.is_empty() && !is_url(s) => Some(s.clone()),
        // not a str: an uncaught AttributeError, left to the Python fallback to raise identically
        other if other.truthy() && other.as_str().is_none() => {
            return Err(Error::Unsupported("uncaught exception in sitename fix-up".into()));
        }
        _ => None,
    };
    if sitename.is_none() {
        let (_, parts) = examine_title_element(tree)?;
        let (first, second) = parts.unzip();
        let is_host = |p: &String| !p.is_empty() && HOSTNAME_REGEX.fullmatch(p).is_some();
        sitename = [first, second].into_iter().flatten().find(is_host);
    }
    metadata.sitename = match sitename {
        Some(s) => {
            let s = s.trim_start_matches('@');
            if !s.contains('.') && is_lower(s) {
                Value::Str(title(s).ok_or_else(|| Error::Unsupported("str.title() with a capital sigma".into()))?)
            } else {
                Value::str(s)
            }
        }
        None => {
            let host = metadata.url.as_str().and_then(|u| META_URL.match_(u));
            as_value(host.and_then(|m| group(&m, 1).map(str::to_owned)))
        }
    };
    Ok(())
}

fn as_value(s: Option<String>) -> Value {
    s.map_or(Value::None, Value::Str)
}

fn str_list(items: Vec<String>) -> Value {
    Value::List(items.into_iter().map(Value::Str).collect())
}

/// The steps of `extract_metadata` after `clean_and_trim`: the page's own headline as title, else the title
/// without a site name suffix, and a relative image made absolute.
fn finish_title_and_image(ctx: &Ctx, tree: Node, metadata: &mut Document, req: &Request) -> Result<()> {
    if let Some(current) = metadata.title.as_str().filter(|t| !t.is_empty()) {
        let (sitename, hostname) = (metadata.sitename.as_str(), metadata.hostname.as_str());
        let new_title = match title_from_headline(ctx, current, tree, sitename)? {
            Some(headline) if headline != current => headline,
            _ => strip_site_suffix(current, sitename, hostname, req.hooks)?,
        };
        metadata.title = Value::Str(new_title);
    }
    let image = metadata.image.as_str().filter(|i| !i.is_empty());
    let url = metadata.url.as_str().filter(|u| !u.is_empty());
    if let (Some(image), Some(url)) = (image, url) {
        // a dot in the first segment means a host or junk, e.g. 'cdn.org/i.jpg'
        let first_segment = image.split('/').next().unwrap_or_default().trim_matches('.');
        if !image.starts_with("http://") && !image.starts_with("https://") && !first_segment.contains('.') {
            metadata.image = Value::Str(join(req.hooks, url, image)?);
        }
    }
    Ok(())
}

/// `extract_metadata(tree, url, date_params, author_blacklist)`.
pub fn extract_metadata(ctx: &Ctx, tree: Node, req: &Request, opts: &Options) -> Result<Document> {
    let hooks = req.hooks;
    let max_date = req.max_date.ok_or_else(|| Error::Unsupported("max_date not given".into()))?;
    let (mut metadata, backup_sitename) = examine_meta(tree, hooks)?;
    // JSON-LD comes next, py3langid has the last word in bare_extraction()
    metadata.language = as_value(extract_language(tree));
    // tag links come before JSON-LD keywords
    if !metadata.tags.truthy() {
        metadata.tags = str_list(extract_catstags(ctx, "tag", tree)?);
    }
    if metadata.author.as_str().is_some_and(|a| !a.is_empty() && !a.contains(' ')) {
        metadata.author = Value::None;
    }
    // Python swallows any exception here (bugs in json_metadata.py), keeping what was set before it
    if let Err(e @ Error::Unsupported(_)) = extract_meta_json(tree, &mut metadata, backup_sitename.as_deref()) {
        return Err(e);
    }
    // Twitter and app names rank below meta tags and JSON-LD, above a WebPage name
    if !metadata.sitename.truthy() {
        metadata.sitename = as_value(backup_sitename);
    }
    if !metadata.title.truthy() {
        metadata.title = as_value(extract_title(ctx, tree)?);
    }
    blacklist_author(&mut metadata.author, &opts.author_blacklist)?;
    if !metadata.author.truthy() {
        metadata.author = as_value(extract_author(ctx, tree)?);
    }
    blacklist_author(&mut metadata.author, &opts.author_blacklist)?;
    if !metadata.url.truthy() {
        metadata.url = as_value(extract_url(tree, req.url, hooks)?);
    }
    if let Some(url) = metadata.url.as_str().filter(|u| !u.is_empty()) {
        metadata.hostname = as_value(hooks.extract_domain(url)?);
    }
    metadata.date = as_value(find_date(ctx, tree, metadata.url.as_str(), &date_params(opts, max_date), hooks)?);
    fix_sitename(tree, &mut metadata)?;
    if !metadata.categories.truthy() {
        metadata.categories = str_list(extract_catstags(ctx, "category", tree)?);
    }
    metadata.license = as_value(extract_license(ctx, tree)?);
    metadata.filedate = Value::str(max_date);
    clean_and_trim(&mut metadata)?;
    finish_title_and_image(ctx, tree, &mut metadata, req)?;
    Ok(metadata)
}
