//! Port of trafilatura 2.4.0 (github.com/adbar/trafilatura, tag v2.4.0), one Rust module per Python module (large
//! ones split as `<module>_<part>`). Code whose behaviour is unchanged since 1.11 is called from
//! `crate::trafilatura`; see docs/trafilatura-2x-diff.md, docs/trafilatura-23-diff.md and
//! docs/trafilatura-24-diff.md for what changed.
pub mod baseline;
mod baseline_json;
pub mod core;
mod core_cascade;
pub mod deduplication;
pub mod external;
pub mod htmlprocessing;
mod htmlprocessing_clean;
pub mod htmlprocessing_convert;
mod json;
mod justext_lite;
mod justext_lite_build;
mod justext_lite_classify;
mod language;
pub mod main_extractor;
pub mod main_extractor_comments;
pub mod main_extractor_extract;
mod main_extractor_lists;
pub mod main_extractor_table;
#[rustfmt::skip]
mod meta_regexes;
pub mod json_metadata;
mod json_metadata_authors;
mod json_metadata_text;
pub mod metadata;
mod metadata_authors;
pub mod metadata_clean;
mod metadata_fields;
mod metadata_lang;
mod metadata_meta;
mod metadata_title;
#[rustfmt::skip]
mod metadata_xpaths;
#[cfg(test)]
mod metadata_xpaths_test {
    #[test]
    fn metadata_xpaths_take_the_fast_path() {
        use super::metadata_xpaths::*;
        crate::dom::fastpath::assert_planned(
            [&TITLE_XPATHS[..], &AUTHOR_DISCARD_XPATHS, &CATEGORIES_XPATHS, &TAGS_XPATHS].concat(),
        );
    }
}
#[cfg(test)]
mod xpaths_test {
    /// A 2.x release that rewrites its expressions must not silently drop them onto libxml2 (2.5x the instructions).
    #[test]
    fn extraction_xpaths_take_the_fast_path() {
        use super::xpaths::*;
        use crate::dom::fastpath::{assert_planned, assert_planned_first};
        assert_planned_first(BODY_XPATH.to_vec());
        assert_planned(
            [
                &COMMENTS_XPATH[..],
                &COMMENTS_DISCARD_XPATH,
                &REMOVE_COMMENTS_XPATH,
                &REMOVE_COMMENTS_AND_LISTS_XPATH,
                &RAW_TREE_PRUNE_XPATH,
                &OVERALL_DISCARD_XPATH,
                &TEASER_DISCARD_XPATH,
                &PRECISION_DISCARD_XPATH,
                &DISCARD_IMAGE_ELEMENTS,
                &[COMMENTS_DIV_TEXT_XPATH, BASIC_CLEAN_XPATH, SANITIZED_XPATH],
            ]
            .concat(),
        );
    }
}
pub mod output;
pub mod settings;
pub mod text;
pub mod utils;
mod utils_tree;
pub mod xml;
mod xml_math;
mod xml_md;
mod xml_output;
mod xml_text;
pub mod xpaths;
