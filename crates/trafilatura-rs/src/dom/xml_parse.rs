//! `etree.fromstring(text, XMLParser(remove_blank_text=True))` (trafilatura's CONTROL_PARSER) for str input.
use super::parse::{init_sax_document, intern_names};
use super::{Ctx, Error, Node, Result};
use libxml2_sys as ffi;
use std::os::raw::{c_char, c_int, c_void};
use std::ptr;

/// lxml's `_XML_DEFAULT_PARSE_OPTIONS` plus `remove_blank_text`.
const OPTIONS: c_int = (ffi::xmlParserOption_XML_PARSE_NOENT
    | ffi::xmlParserOption_XML_PARSE_NOCDATA
    | ffi::xmlParserOption_XML_PARSE_NONET
    | ffi::xmlParserOption_XML_PARSE_COMPACT
    | ffi::xmlParserOption_XML_PARSE_BIG_LINES
    | ffi::xmlParserOption_XML_PARSE_NOBLANKS) as c_int;

/// lxml's parser error log as `_raiseParseError` reads it: the exception describes the first entry of level
/// error or above, not libxml2's last error.
#[derive(Default)]
struct ErrorLog {
    entries: usize,
    first_error: Option<String>,
}

unsafe extern "C" fn log_error(log: *mut c_void, error: *const ffi::xmlError) {
    let log = &mut *(log as *mut ErrorLog);
    log.entries += 1;
    if log.first_error.is_none() && (*error).level >= ffi::xmlErrorLevel_XML_ERR_ERROR {
        log.first_error = syntax_error_args(&*error);
    }
}

/// code, line, column, message: lxml.etree.XMLSyntaxError's arguments (see trafilatura-rs-py).
unsafe fn syntax_error_args(err: &ffi::xmlError) -> Option<String> {
    (!err.message.is_null()).then(|| {
        let msg = std::ffi::CStr::from_ptr(err.message).to_string_lossy();
        format!(
            "{}\x1f{}\x1f{}\x1f{}, line {}, column {}",
            err.code,
            err.line,
            err.int2,
            msg.trim_end(),
            err.line,
            err.int2
        )
    })
}

impl Ctx {
    /// The root element; `Err(Error::Syntax)` where lxml raises XMLSyntaxError. The text carries no encoding
    /// declaration, so its UTF-8 bytes parse as lxml's PEP-393 buffer does.
    pub fn parse_xml_noblanks(&self, text: &str) -> Result<Node> {
        unsafe {
            let ctxt = ffi::xmlNewParserCtxt();
            assert!(!ctxt.is_null(), "out of memory");
            let mut log = ErrorLog::default();
            ffi::xmlCtxtSetErrorHandler(ctxt, Some(log_error), &mut log as *mut ErrorLog as *mut c_void);
            (*(*ctxt).sax).startDocument = Some(init_sax_document);
            if (*ctxt).dict != self.dict {
                ffi::xmlDictFree((*ctxt).dict);
                (*ctxt).dict = self.dict;
                ffi::xmlDictReference(self.dict);
            }
            (*ctxt).dictNames = 1;
            let doc = ffi::xmlCtxtReadMemory(
                ctxt,
                text.as_ptr() as *const c_char,
                text.len() as c_int,
                ptr::null(),
                c"UTF-8".as_ptr(),
                OPTIONS,
            );
            // lxml's _handleParseResult: errors such as an undeclared namespace prefix leave wellFormed set
            let err = &(*ctxt).lastError;
            let well_formed = (*ctxt).wellFormed != 0 && err.level < ffi::xmlErrorLevel_XML_ERR_ERROR;
            let message = match log.first_error.take() {
                Some(first) => Some(first),
                None if log.entries > 0 => Some("1\x1f0\x1f0\x1fDocument is not well formed".to_owned()),
                None => syntax_error_args(err),
            };
            if !(*ctxt).myDoc.is_null() && (*ctxt).myDoc != doc {
                ffi::xmlFreeDoc((*ctxt).myDoc);
            }
            (*ctxt).myDoc = ptr::null_mut();
            ffi::xmlFreeParserCtxt(ctxt);
            if doc.is_null() || !well_formed {
                return Err(Error::Runtime(format!("XMLSyntaxError: {}", message.unwrap_or_default())));
            }
            self.adopt_doc(doc);
            intern_names(self.dict, doc);
            Node::from_raw(ffi::xmlDocGetRootElement(doc)).ok_or_else(|| Error::Syntax("no root element".into()))
        }
    }
}
