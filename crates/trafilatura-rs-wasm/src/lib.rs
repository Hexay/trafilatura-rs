//! C-ABI exports for WebAssembly hosts; the calling protocol and option names are in docs/wasm.md.
use serde_json::{Map, Value};
use std::cell::RefCell;
use trafilatura_rs::dom::Error;
use trafilatura_rs::trafilatura::core::Request;
use trafilatura_rs::trafilatura::deduplication::Lru;
use trafilatura_rs::trafilatura::settings::{Focus, Format, Options};
use trafilatura_rs::trafilatura2::core::extract;

pub const OK: i32 = 0;
pub const NO_CONTENT: i32 = 1;
pub const BAD_REQUEST: i32 = 2;
pub const EXTRACTION_ERROR: i32 = 3;
pub const UNSUPPORTED: i32 = 4;

thread_local! {
    static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct Call {
    opts: Options,
    url: Option<String>,
    max_date: Option<String>,
}

fn format(name: &str) -> Result<Format, String> {
    match name {
        "txt" => Ok(Format::Txt),
        "markdown" => Ok(Format::Markdown),
        "json" => Ok(Format::Json),
        "xml" => Ok(Format::Xml),
        "html" => Ok(Format::Html),
        "csv" => Ok(Format::Csv),
        other => Err(format!("output_format {other:?} is not supported")),
    }
}

fn flag(key: &str, value: &Value) -> Result<bool, String> {
    value.as_bool().ok_or_else(|| format!("{key} must be true or false"))
}

fn text(key: &str, value: &Value) -> Result<String, String> {
    value.as_str().map(str::to_owned).ok_or_else(|| format!("{key} must be a string"))
}

/// `trafilatura.extract` keyword arguments as a JSON object; unknown names are rejected.
fn parse_call(json: &str) -> Result<Call, String> {
    let args: Map<String, Value> = serde_json::from_str(json).map_err(|e| format!("options: {e}"))?;
    let mut call = Call::default();
    let mut output_format = Format::Txt;
    let (mut precision, mut recall) = (false, false);
    for (key, value) in &args {
        let opts = &mut call.opts;
        match key.as_str() {
            "output_format" => output_format = format(&text(key, value)?)?,
            "favor_precision" => precision = flag(key, value)?,
            "favor_recall" => recall = flag(key, value)?,
            "fast" => opts.fast = flag(key, value)?,
            "include_comments" => opts.comments = flag(key, value)?,
            "include_tables" => opts.tables = flag(key, value)?,
            "include_links" => opts.links = flag(key, value)?,
            "include_images" => opts.images = flag(key, value)?,
            "include_formatting" => opts.formatting = flag(key, value)?,
            "with_metadata" => opts.with_metadata = flag(key, value)?,
            "url" => call.url = Some(text(key, value)?),
            "max_date" => call.max_date = Some(text(key, value)?),
            other => return Err(format!("unknown option {other:?}")),
        }
    }
    if recall {
        call.opts.focus = Focus::Recall;
    } else if precision {
        call.opts.focus = Focus::Precision;
    }
    call.opts = call.opts.with_format(output_format);
    Ok(call)
}

fn run(html: &[u8], options: &[u8]) -> (i32, String) {
    let (Ok(html), Ok(options)) = (std::str::from_utf8(html), std::str::from_utf8(options)) else {
        return (BAD_REQUEST, "input is not UTF-8".into());
    };
    let call = match parse_call(options) {
        Ok(call) => call,
        Err(message) => return (BAD_REQUEST, message),
    };
    let req = Request { url: call.url.as_deref(), max_date: call.max_date.as_deref(), ..Request::default() };
    match extract(html, &call.opts, &req, &mut Lru::default()) {
        Ok(Some(output)) => (OK, output),
        Ok(None) => (NO_CONTENT, String::new()),
        Err(Error::Unsupported(what)) => (UNSUPPORTED, what),
        Err(e) => (EXTRACTION_ERROR, e.to_string()),
    }
}

#[no_mangle]
pub extern "C" fn trs_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` must come from `trs_alloc(len)` and not have been freed.
#[no_mangle]
pub unsafe extern "C" fn trs_free(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len));
}

/// # Safety
/// Both pointer/length pairs must be readable; they are only borrowed.
#[no_mangle]
pub unsafe extern "C" fn trs_extract(html: *const u8, html_len: usize, options: *const u8, options_len: usize) -> i32 {
    let (status, output) =
        run(std::slice::from_raw_parts(html, html_len), std::slice::from_raw_parts(options, options_len));
    RESULT.with(|r| *r.borrow_mut() = output.into_bytes());
    status
}

/// The last `trs_extract` output (or error message), valid until the next call.
#[no_mangle]
pub extern "C" fn trs_result_ptr() -> *const u8 {
    RESULT.with(|r| r.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn trs_result_len() -> usize {
    RESULT.with(|r| r.borrow().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "<html><body><article><h1>Title</h1><p>A first paragraph that is long enough to be kept by the \
        extractor as the main text of this page.</p><p>A second paragraph with a <a href=\"/x\">link</a> in it, so \
        that the output has more than one block.</p></article></body></html>";

    #[test]
    fn extracts_markdown() {
        let (status, out) = run(PAGE.as_bytes(), br#"{"output_format":"markdown"}"#);
        assert_eq!(status, OK);
        assert!(out.starts_with("# Title"), "{out}");
    }

    #[test]
    fn rejects_unknown_options() {
        assert_eq!(run(PAGE.as_bytes(), br#"{"nope":true}"#).0, BAD_REQUEST);
    }
}
