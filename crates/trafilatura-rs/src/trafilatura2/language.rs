//! trafilatura 2.4.0 utils.py `language_filter` and the detection `bare_extraction` runs for the metadata.
use super::settings::Options;
use crate::dom::{Error, Result};
use crate::hooks::Hooks;
use crate::py::value::Value;
use crate::trafilatura::document::Document;

/// `detectable_languages()` with py3langid 0.4.0 (`_versions.REPRODUCES_LANGID`).
#[rustfmt::skip]
const DETECTABLE: &[&str] = &[
    "ace", "af", "am", "an", "ar", "ary", "arz", "as", "az", "ba", "bcl", "be", "bg", "bn", "br", "bs", "ca", "crh",
    "cs", "cy", "da", "de", "dz", "el", "en", "eo", "es", "et", "eu", "ext", "fa", "fi", "fo", "fr", "fuv", "fy",
    "ga", "gcf", "gcr", "gd", "gl", "gom", "grc", "gu", "gug", "guw", "ha", "hbo", "he", "hi", "hr", "ht", "hu",
    "hy", "id", "ig", "is", "it", "ja", "jv", "ka", "kab", "kik", "kk", "km", "kn", "ko", "ku", "ky", "la", "lb",
    "lg", "lij", "ln", "lo", "lt", "ltg", "lv", "mg", "mk", "ml", "mn", "mr", "ms", "mt", "my", "ne", "nl", "nn",
    "no", "nso", "oc", "om", "or", "pa", "pcm", "pl", "ps", "pt", "qu", "ro", "ru", "rw", "sa", "sdh", "se", "si",
    "sk", "sl", "sn", "so", "sq", "sr", "st", "sv", "sw", "ta", "te", "tg", "th", "tk", "tl", "tr", "tt", "ug",
    "uk", "ur", "uz", "uzs", "vec", "vi", "vo", "wa", "wuu", "xh", "yo", "yue", "zh", "zu", "zxx",
];

/// The end of `bare_extraction`'s try block: `language_filter` and its ValueError with a target language, else
/// the detected language passed along with the metadata.
pub fn detect_language(
    doc: &mut Document,
    text: &str,
    comments: &str,
    opts: &Options,
    hooks: &dyn Hooks,
) -> Result<()> {
    let Some(target) = opts.lang.as_deref() else {
        if opts.with_metadata && opts.langid {
            doc.language = hooks.language_classifier(text, comments)?.map_or(Value::None, Value::Str);
        }
        return Ok(());
    };
    let detected = hooks.language_classifier(text, comments)?;
    if let Some(lang) = detected.as_ref().filter(|l| !l.is_empty()) {
        doc.language = Value::Str(lang.clone());
    }
    // the detector can never return this language: no filter
    if opts.langid && !DETECTABLE.contains(&target) {
        return Ok(());
    }
    match detected {
        Some(lang) if lang != target => Err(Error::Value("wrong language".into())),
        _ => Ok(()),
    }
}
