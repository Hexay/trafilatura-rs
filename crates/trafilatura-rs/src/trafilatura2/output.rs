//! trafilatura 2.4.0 core.py `determine_returnstring` (with `_yaml_scalar`), xml.py `build_json_output` and
//! `xmltocsv`, htmlprocessing.py `build_html_output`.
use super::xml::xmltotxt;
use super::xml_output::{meta_fields, meta_items, remove_empty_elements, xml_output};
use crate::dom::{Ctx, Error, Node, Result};
use crate::py;
use crate::py::value::{dump_str, Value};
use crate::trafilatura::csv_output;
use crate::trafilatura::document::Document;
use crate::trafilatura::html_output::html_document;
use crate::trafilatura::settings::{Format, Options};
use crate::trafilatura::text::normalize_unicode;

const YAML_RESERVED: &[&str] = &["true", "false", "yes", "no", "on", "off", "y", "n", "null", "none", "~"];

/// `_yaml_scalar`: plain when unambiguous, else the JSON string (a valid YAML double-quoted scalar).
fn yaml_scalar(value: &str) -> String {
    let plain = !value.is_empty()
        && value == py::strip(value)
        && value.chars().next().is_some_and(py::is_alpha)
        && !value.contains(": ")
        && !value.contains(" #")
        && !value.ends_with(':')
        && !YAML_RESERVED.contains(&value.to_lowercase().as_str())
        && value.chars().all(|c| c >= ' ' && c != '\x7f');
    if plain {
        return value.to_owned();
    }
    let mut out = String::new();
    dump_str(value, &mut out);
    out
}

fn text_of(ctx: &Ctx, node: Option<Node>, formatting: bool) -> Result<String> {
    node.map_or(Ok(String::new()), |n| xmltotxt(ctx, n, formatting))
}

/// `";".join(v or [])`; a TypeError there escapes `extract()`, so it goes to the Python fallback to raise identically.
fn join_semicolon(v: &Value) -> Result<String> {
    let uncaught = || Error::Unsupported("uncaught TypeError in ';'.join".into());
    let items = match v {
        Value::List(items) => items.as_slice(),
        other if !other.truthy() => &[],
        _ => return Err(uncaught()),
    };
    let strs: Option<Vec<&str>> = items.iter().map(Value::as_str).collect();
    strs.map(|s| s.join(";")).ok_or_else(uncaught)
}

fn build_json_output(ctx: &Ctx, doc: &Document, with_metadata: bool) -> Result<String> {
    let text = Value::Str(text_of(ctx, doc.body, false)?);
    let comments = Value::Str(text_of(ctx, doc.commentsbody, false)?);
    let fields: Vec<(&str, Value)> = if with_metadata {
        // Document slot order; `text` and `comments` keep their slots
        vec![
            ("title", doc.title.clone()),
            ("author", doc.author.clone()),
            ("hostname", doc.hostname.clone()),
            ("date", doc.date.clone()),
            ("fingerprint", doc.fingerprint.clone()),
            ("id", doc.id.clone()),
            ("license", doc.license.clone()),
            ("comments", comments),
            ("text", text),
            ("language", doc.language.clone()),
            ("image", doc.image.clone()),
            ("pagetype", doc.pagetype.clone()),
            ("filedate", doc.filedate.clone()),
            ("source", doc.url.clone()),
            ("source-hostname", doc.sitename.clone()),
            ("excerpt", doc.description.clone()),
            ("categories", Value::Str(join_semicolon(&doc.categories)?)),
            ("tags", Value::Str(join_semicolon(&doc.tags)?)),
        ]
    } else {
        vec![("text", text), ("comments", comments)]
    };
    let mut out = String::from("{");
    for (i, (k, v)) in fields.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        dump_str(k, &mut out);
        out.push_str(": ");
        v.dump(&mut out);
    }
    out.push('}');
    Ok(out)
}

/// `xmltocsv`.
fn xmltocsv(ctx: &Ctx, doc: &Document, formatting: bool) -> Result<String> {
    let posttext = text_of(ctx, doc.body, formatting)?;
    let commentstext = text_of(ctx, doc.commentsbody, formatting)?;
    let mut fields = csv_output::csv_fields(doc, &posttext, &commentstext)?;
    fields.extend([
        csv_output::field(&doc.author)?,
        csv_output::field(&doc.description)?,
        csv_output::field(&doc.sitename)?,
        csv_output::text(&join_semicolon(&doc.categories)?),
        csv_output::text(&join_semicolon(&doc.tags)?),
        csv_output::field(&doc.language)?,
        csv_output::field(&doc.filedate)?,
    ]);
    csv_output::writerow(&fields)
}

/// `build_html_output`: the comments follow the body as a `section`.
fn build_html_output(ctx: &Ctx, doc: &Document, with_metadata: bool) -> Result<String> {
    let cleaned_copy = |node: Option<Node>| -> Result<Node> {
        let copy = node.expect("extracted body").deep_copy(ctx);
        remove_empty_elements(ctx, copy)?;
        Ok(copy)
    };
    let (body, comments) = (cleaned_copy(doc.body)?, cleaned_copy(doc.commentsbody)?);
    if !comments.is_empty() || !py::strip(&comments.text().unwrap_or_default()).is_empty() {
        comments.set_tag("section")?;
        comments.set("class", Some("comments"))?;
        body.append(comments)?;
    }
    let meta = if with_metadata { Some(meta_items(doc)?) } else { None };
    html_document(ctx, body, meta.as_deref(), true)
}

/// `determine_returnstring`: the output string, NFC-normalized.
pub fn determine_returnstring(ctx: &Ctx, doc: &Document, opts: &Options) -> Result<String> {
    let out = match opts.format {
        Format::Json => build_json_output(ctx, doc, opts.with_metadata)?,
        Format::Xml => xml_output(ctx, doc)?,
        Format::Html => build_html_output(ctx, doc, opts.with_metadata)?,
        Format::Csv => xmltocsv(ctx, doc, opts.formatting)?,
        Format::Txt | Format::Markdown => {
            let mut out = String::new();
            if opts.with_metadata {
                out.push_str("---\n");
                for (name, value) in meta_fields(doc) {
                    if value.truthy() {
                        let rendered = value.as_str().map_or_else(|| value.to_py_str(), yaml_scalar);
                        out.push_str(&format!("{name}: {rendered}\n"));
                    }
                }
                out.push_str("---\n");
            }
            out.push_str(&text_of(ctx, doc.body, opts.formatting)?);
            let comments = text_of(ctx, doc.commentsbody, opts.formatting)?;
            py::strip(&format!("{out}\n{comments}")).to_owned()
        }
    };
    Ok(normalize_unicode(&out))
}
