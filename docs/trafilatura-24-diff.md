# trafilatura 2.3.1 → 2.4.0: semantic diff of the extract() path

Scope as in [trafilatura-23-diff.md](trafilatura-23-diff.md), widened to everything [coverage.md](coverage.md) lists
(txt, markdown, json, xml, html, csv, metadata, links, images, comments, dedup, trees, `baseline`, `html2txt`,
`extract_metadata`, `bare_extraction`). Source: `diff -u` of the two unpacked wheels, file by file. "same" = pure
refactor. "(inferred)" = read off the code, not run. Rust names are in `crates/trafilatura-rs/src/trafilatura2/`
unless a path is given; `trafilatura/…` is 1.11 code that the 2.x engine shares. The port now tracks 2.4.0 only
(`Engine::V2_4`, `crates/trafilatura-rs-py/src/lib.rs`); 2.3.1 is no longer reproduced.

Environment: 2.4.0 requires lxml>=6.1.3 (same), htmldate>=1.11.0 (same), charset_normalizer>=3.5.3 (was 3.5.2),
courlan>=1.5.0 (was 1.4.0), urllib3>=2.8.0,<3 (same), certifi; **justext is no longer a dependency** (only
`justext==3.0.2` in the `eval` extra). Requires-Python >=3.10 in both. The audit directory holds courlan 1.5.0 and
dateparser 1.5.1 next to 2.4.0 (`REPRODUCES_DATES` pins dateparser 1.5.0).

## 1. Summary

Changed: input loading (invalid char refs, mis-nested `<head>`, tree input cleaning), tree cleaning, tag conversion,
main extractor (titles, code, quotes, wrapper divs, wild-text lists, comments), **the jusText stage (replaced by
`justext_lite.py`, no stopwords, structured output)**, cascade order and gates (escalation, baseline with comments,
deferred lists), dedup counting, txt/markdown serializer (entities, quotes, list indent, tails, code language), xml /
html / csv / json / YAML-header outputs, metadata (meta tags, JSON-LD, title, sitename, tags, language, image),
link/image URL resolution (`<base href>`, full page URL as base), language filter, text sanitizing (ZWJ/ZWNJ).

Not changed: readability fork (scores cached only), `_prefer_readability`, `compare_extraction`'s decision logic,
`baseline` / `html2txt` algorithms (one regex, one guard, tree-input copy), `prune_html`, `prune_unwanted_nodes`,
`delete_by_link_density`, lists and tables in the main extractor, `content_fingerprint` hashing, htmldate
(still 1.11.0), settings.cfg extraction values, MANUALLY_CLEANED / MANUALLY_STRIPPED / CUT_EMPTY_ELEMS / TAG_CATALOG.

## 2. Per file

### core.py
- `_prepare_tree(tree, options, url)` returns only the converted tree (was `(converted, backup)`); the pre-conversion
  backup no longer exists. Rust: `core.rs::prepare_tree`.
- `_extract_and_compare(cleaned_tree, tree, options)` (was 4 args) calls `compare_extraction(tree, body, text,
  options)`; the copies are made inside (see external.py). Rust: `core.rs::extract_and_compare`.
- `trafilatura_sequence`:
  - forum with captured comments: `cleaned_tree = _prepare_tree(tree, …)` (clean + convert the raw tree again) instead
    of `convert_tags(copy(backup))`. Same input unless `tree` changed in between (it does not, inferred).
  - baseline rescue: when comments were captured (`temp_comments` non-empty) the baseline runs on
    `prune_unwanted_nodes(copy(tree), REMOVE_COMMENTS_AND_LISTS_XPATH)`, else on `tree` as before.
    Rust: `core.rs::baseline_rescue`.
  - escalation gate: `focus != "precision" and (focus == "balanced" or not fast)` (was `focus == "balanced"`): recall
    without fast now escalates. Rust: `core.rs::escalation_due` and the `due` test in `trafilatura_sequence`.
  - escalation body: jusText first, on `esc_tree` itself (no copy, the walker is read-only; was `copy(esc_tree)`),
    not wrapped in try; accepted when `len(j_text) > 2.0 * len_text` (the `j_len > r_len` condition is gone). Only
    if rejected and `focus != "recall"`: the recall retry (still in try/except), accepted as before
    (`>= min_extracted_size` and `> 1.5 * len_text`). 2.3.1 always ran the retry first. With dedup on, a retry that no
    longer runs no longer touches the LRU. Rust: `core.rs::escalate`.
  - **new** after escalation: direct children `list[@deferred]` of the final body lose the attribute and
    `temp_text = " ".join(postbody.itertext()).strip()` is recomputed (see main_extractor, DEFERRED_ATTR).
- `bare_extraction`:
  - `url` argument: when truthy and different from `options.url`, options are copied, `options.url = url`, and
    `options.source` follows unless the caller set another source. 2.3.1 ignored `url` when `options=` was given.
    `extract()` now forwards `url=url` to `bare_extraction`. Python glue: `_options.py::_translate` (`spec["url"]`).
  - `options.dedup` truthy → options copied with `dedup_seen = set()` (see deduplication.py).
  - tree input: `copy_clean_tree(tree)` instead of `copy(tree)` (comments, PIs, invalid XML chars removed).
    Rust: `core.rs::extract_tree` / `dom/copy.rs::copy_foreign`.
  - `extract_metadata(tree, url, …)` gets the effective url (same value as `options.url` after the copy above).
  - url blacklist: `{url, document.url} & options.url_blacklist` (was `document.url in …`): the given URL is tested
    too. Rust: `trafilatura/filters.rs::check_metadata`.
  - **new** `base_url = document_base_url(tree, url or document.url)`; `options.url = base_url` on a copy and
    `trafilatura_sequence(tree, options, base_url)`. So `<base href>` now drives link conversion, `handle_image` and
    `convert_markup`. Rust: `core.rs::bare_extraction_tree` (`Urls { page, convert }`).
  - **new** `elif options.with_metadata and LANGID_FLAG: document.language = language_classifier(text, comments)`
    when no target language is set: metadata output now carries a detected language whenever py3langid is installed.
    Rust: `trafilatura/language.rs::language_filter` + hook `language_classifier`.
- `determine_returnstring`: YAML header iterates `xml.META_ATTRIBUTES` (was `_YAML_FIELDS`): same first 12 fields in
  the same order, **plus language, image, pagetype, filedate**. Rust: `output.rs::determine_returnstring`,
  `trafilatura/document.rs::header_fields`.
- No behaviour change: docstrings (`Raises: ValueError: Unknown output format`), comment edits, constants
  (ESCALATION_* values same).

### external.py
- Imports: no `justext`, no `JT_STOPLIST`, `jt_stoplist_init`, `JUSTEXT_LANGUAGES`; `target_language` no longer
  selects a stoplist. Rust: `trafilatura/language.rs::justext_stoplist`, hook `justext_stoplist`
  (`crates/trafilatura-rs-py/src/langid.rs` reads `external.JUSTEXT_LANGUAGES` / `get_stoplist`: absent in 2.4.0).
- `compare_extraction(tree, body, text, options)` (was `(cleaned_tree, raw_tree, body, text, options)`):
  `raw_tree = copy(tree)` inside; jusText input is `tree_cleaning(copy(tree), options)` computed on demand (was the
  shared backup, which `basic_cleaning` then mutated). Rust: `external.rs::compare_extraction`.
- `try_justext(tree, url, *, options=None)` (was `(tree, url, target_language)`): **rewritten**, see section 3.
  Returns `html.Element("body")` holding `p`, `head[@rend=hN]`, `quote`, `code` and `list[@rend=ol|ul]/item` with
  inline markup, already passed through `convert_markup`. Any exception → empty body. Rust: `external.rs::try_justext`.
- `justext_rescue(tree, options)`: no `basic_cleaning` (the walker skips the same nodes without deleting); text is
  `trim(" ".join("".join(block.itertext()) for block in _blocks(body)))`, i.e. blocks (list items individually)
  joined by a space, inline markup joined without one. Rust: `external.rs::justext_rescue`.
- **new** `convert_markup(tree, options)` = the conversion half of the old `sanitize_tree` (strip span / a, then
  `convert_tags(tree, options, options.url)`, graphics via `handle_image`, th-row roles, tr/td/th renames, strip
  non-TEI tags). `sanitize_tree` = `convert_markup(tree_cleaning(tree, options), options)` + text: same result.
  It is now also applied to the jusText body. Rust: `external.rs::sanitize_tree` (split it).
- No behaviour change: the `accept` expression was rewritten but is logically equivalent (when unclean and
  `len_text2 > len_text`, `len_text <= 3 * len_text2` already holds); `try_readability`, `_prefer_readability`,
  SANITIZED_XPATH, JUSTEXT_OVERRIDE_RATIO same.

### htmlprocessing.py
- `tree_cleaning` (Rust: `htmlprocessing.rs::tree_cleaning`):
  - tables on: every `tfoot` whose parent is a `table` is moved to the end of that table (`parent.append`); every
    `.//thead/tr/td` becomes `th`. Both before `thead`/`tfoot` are stripped.
  - images on and `noscript` in the cleaning list: for each `noscript`, its `img` descendants with a truthy
    `image_src`, not already present among the parent's images outside any noscript (compared by `image_src`),
    and `width != "1"`, are moved before the noscript with `tail = None`. The seen-set is per parent and updated.
  - `template` elements without `shadowrootmode` / `shadowroot` attribute are deleted (`delete_element`, tail kept);
    the others are stripped as before.
  - deletions: `strip_elements(tree, *cleaning_list, with_tail=False)` in one pass (was `for tag: for element in
    tree.iter(tag): delete_element(element)`). Not the same when a cleaned element holds another of the same tag:
    see Open questions 1.
  - undo: the copy is now taken in every focus when no `p` (outside `noscript`/`fencedframe`, ALTERNATE_CONTENT)
    can survive; it is restored when `focus == "recall"` **or** the remaining text has fewer than
    UNDO_MAX_WORDS = 50 `str.split()` words of `" ".join(tree.itertext())`. 2.3.1: recall only, restored when no `p`
    was left. A page without any `p` outside alternate content never triggers the copy (`next(survives, True)`).
    After an undo outside recall with tables off: `strip_tags(tree, "table", "tr", "td", "th")`.
  - **new** tags containing `:` (`<o:p>`, `<fb:like>`) are stripped (text kept) before the form handling.
- `link_density_test`: in the short-element branch the second alternative gains `and linklen > elemlen * 0.02`.
  Rust: `htmlprocessing.rs::link_density_test`.
- `convert_quotes` (Rust: `htmlprocessing_convert.rs::convert_quotes`): `blockquote` loses its `lang` attribute; a
  `pre` that is not code becomes `quote` with `rend="pre"`. `q` is no longer in CONVERSIONS.
- `convert_tags` (Rust: `htmlprocessing_convert.rs::convert_tags`):
  - first: in every h1–h6, `a` descendants with `href` starting with `#` (length > 1) and a class token `headerlink`
    or `doc-anchor` are deleted (tail kept); then each emptied wrapper (no text, no children) up to the heading.
  - links on: `convert_link(elem, url)` gets the page/base URL itself, not `safe_base_url(url)`; targets resolve
    with `safe_relative_url(url, target) or target` (path-relative links now resolve against the page path).
    Rust: `trafilatura/htmlprocessing_convert.rs::convert_link`, `trafilatura/links.rs`.
  - `strip_tags(tree, "q")` after the formatting step, before CONVERSIONS (2.3.1 turned `q` into `quote`).
  - images on: an `img` without `image_src` copies `srcset` / `data-srcset` from the nearest `source` ancestor, else
    the nearest preceding `source` sibling, before becoming `graphic`.
  - links and images on: graphics inside a `ref` move **before** the ref in document order (`addprevious`), their
    tail first appended to the previous sibling's tail or the parent's text (was `addnext` in reverse order).
    Rust: `htmlprocessing_convert.rs::move_graphics_out_of_links`.
- `build_html_output` / HTML_CONVERSIONS (Rust: `trafilatura/html_output.rs::html_output`, `convert_to_html`):
  `list[@rend="ol"]` → `ol` (was always `ul`); works on deep copies passed through `remove_empty_elements`; a
  non-empty comments body is appended to the body as `<section class="comments">`.
- No behaviour change: `findall(".//ref")` → `iterdescendants("ref")`, `find(".//graphic")` → `iterdescendants`,
  `trim(x or "")`, set-typed cleaning lists (order does not matter to `strip_tags` / `strip_elements`), typing.

### main_extractor.py
- `handle_titles`: in the copied title, each `graphic` with a non-None `handle_image` result gets that result's
  attributes (others keep theirs). Rust: `main_extractor.rs::handle_titles`.
- `is_code_block_element`: parent class containing `codehilite` also counts (was only `highlight`).
- **new** `code_block_language(element)`: candidates = element, then its first `.//code`; hints = `language-*` class
  tokens of both (in that order), then both `lang` attributes; first hint fully matching CODE_LANGUAGE.
  `handle_code_blocks`: language read before the copy; every `code` in the copy (the root included) has its
  attributes cleared and gets `rend=<language>` if any. 2.3.1 kept the source attributes. Rust:
  `main_extractor.rs::is_code_block_element`, `handle_code_blocks`.
- `handle_quotes`: `update_elem_rendition(element, processed_element)` (carries `rend="pre"`).
- `handle_other_elements`: a div with children and no text of its own (`not text_chars_test(element.text)`) returns
  None **before** `handle_textnode`, so its text is no longer fed to `duplicate_test` (LRU state changes with dedup).
- `recover_wild_text` (Rust: `main_extractor_extract.rs::recover_wild_text`): balanced focus adds to the search
  expression lists whose previous sibling is a `p` ending in `:` (XPath in section 5); in balanced focus every
  recovered `list` gets `deferred="1"`.
- `_extract`: `_has_enough_paragraph_text(subtree, min_extracted_size * factor)` replaces `len("".join(
  subtree.xpath("//p//text()")))`: same sum over the whole document (outermost `p`, `itertext`), stops early.
  Listed as same (inferred; comment/PI tails differ but the parser drops those nodes).
- `extract_content`: after `recover_wild_text`, if the body has direct `list[@deferred]` children: text of a deep
  copy without them; if `len >= min_extracted_size` the returned `temp_text` is that shorter text (the lists stay in
  the body, flagged), else the flags are removed. Rust: `main_extractor_extract.rs::extract_content`.
- `extract_comments` (Rust: `main_extractor_comments.rs::extract_comments`): after stripping ref/span,
  COMMENTS_DIV_TEXT_XPATH matches become `p`; elements already under `comments_body` are skipped; a `p` with
  children goes through `handle_paragraphs(elem, potential_tags, options)` (tail copied from the source), others
  through `handle_textnode(comments_fix=True)` as before; finally `comments_body = utils.sanitize_tree(comments_body)`
  and `xml._strip_block_whitespace(comments_body)` in every output format.
- No behaviour change: `_log_event` typing, `tostring(…, encoding="unicode")` in a debug call, comments.

### justext_lite.py
New, see section 3.

### utils.py
- `repair_faulty_html`: also removes numeric character references to invalid XML characters (INVALID_XML_CHARREFS),
  after the raw characters. The ASCII pre-scan is an optimisation. Rust: `utils.rs::repair_faulty_html`.
- `load_html`: **new** `_relocate_head_content(tree)` on every parsed tree: element children of `head` whose tag is
  not in HEAD_CONTENT_TAGS move to the front of `body` (created if missing) in order, with tails; an existing
  `body.text` is appended to the last moved element's tail. Rust: `utils.rs::load_html`.
- Parser: `get_html_parser()` builds a parser per call with one element class for all tags. Same tree (inferred).
- **new** `copy_clean_tree`, `document_base_url` (first `base` with an `href`: `safe_relative_url(url, href.strip())`,
  or the stripped href without url; kept only if `urlsplit` gives http/https and a netloc, else `url`).
- `safe_base_url` **removed** (hook `safe_base_url` in `crates/trafilatura-rs-py/src/hooks.rs` looks it up in
  `trafilatura.metadata`: gone).
- `return_printables_and_spaces` / `remove_control_characters`: U+200C and U+200D are kept (2.3.1 dropped them).
  `line_processing`: a line that is empty once U+200C/U+200D are removed and stripped → None; LINES_TRIMMING removed
  (same result: `trim` already folds newlines). `text_chars_test`: ignores U+200C/U+200D. Rust:
  `trafilatura/text.rs::remove_control_characters`, `line_processing`, `text_chars_test`.
- `image_src` **rewritten**: `data-src`, `data-lazy-src`, `data-original`, `src` (values stripped); a `src` whose
  file name (after the last `/`, before `?`, lower-cased) starts with a PLACEHOLDER_IMAGES word is kept only as a
  last resort; then `data-src*` attributes without `srcset` in the name, then URLs of `data-srcset`, `srcset`, other
  `*srcset*` attributes (split on whitespace, trailing commas removed). Rust: `utils.rs::image_src`.
- `language_filter`: `docmeta.language = detected or docmeta.language`; returns False when the target language is
  not in `detectable_languages()` (py3langid's label set); rejects only on a detected, different language.
  Rust: `trafilatura/language.rs::language_filter`. **new** `language_code`.
- `is_acceptable_length(my_len, options, url=None)`: logging only.
- No behaviour change: IMAGE_EXTENSION (`[^\s]+\.` → `\S\.`, same under `search`), `trim` (no trailing `.strip()`),
  INVALID_XML_CHARS built differently (same class), `lru_cache` typing shim.

### deduplication.py
- `sample_tokens`: a token also counts when it is non-ASCII and `_is_word_with_marks` (every char alnum or category
  M*, at least one alnum); both in the main pass and the punctuation fallback. Rust: `deduplication.rs::sample_tokens`.
- `duplicate_test`: with `options.dedup_seen` set, a text already seen in this extraction is not counted again:
  `previous = lru.get(teststring) - 1`. Rust: `trafilatura/deduplication.rs::duplicate_test` (and its journal).

### xml.py
- `xmltotxt` (Rust: `xml.rs::xmltotxt`): always works on a deep copy; **entities are decoded per text node before
  rendering** (`_unescape_text` on every `.text`, `.tail`, and `graphic` `title`/`alt`), and the final
  `unescape(...)` over the whole output is gone. Only complete entities decode (`&name;` found in `html.entities.html5`
  with its `;`, `&#N;`, `&#xN;`); `&region=us`, `&copy` without `;`, link targets and image sources stay literal.
  Rust: `trafilatura/xml_unescape.rs::unescape`.
- `process_element` (Rust: `xml.rs::process_element`):
  - markdown only: a `quote` outside cells/items, not `rend="pre"`, goes to **new** `_process_quote`: rendered apart,
    each non-empty line prefixed `> `, lines made only of `␤` become a bare `>` (no doubles, none trailing), then
    `\n␤\n`, then the tail.
  - a textless non-block element other than cell/item now appends its tail when `in_cell` or
    `text_chars_test(tail)` (2.3.1: only in cells, so the tail was dropped elsewhere). Affects txt.
- `_list_marker(item, include_formatting, list_positions)` (Rust: `xml_text.rs::list_marker`): inside an item the
  indent is `" " * len(marker of the enclosing item)` (was 2 spaces per list level); ordered numbers count preceding
  `item` siblings via a cache (same numbers); in `list[@rend="dl"]`, items whose `rend` starts with `dd-` get
  `indent + "  "` and no bullet. `_append_tail` passes the cache through (Rust: `xml_text.rs::append_tail`).
- `replace_element_text`: fenced code opens with `` fence + (rend or "") `` (Rust: `xml_text.rs::markdown_text`).
- `_escape_and_convert_math`: `$$…$$` and `$…$` spans (_DOLLAR_MATH) are now protected from inline escaping
  (Rust: `xml_md.rs::escape_and_convert_math`, `block_math_at` / `inline_math_at`).
- `clean_attributes` (xml output): WITH_ATTRIBUTES elements keep only XML_VALID_ATTRS; `code` keeps `rend`; others
  cleared as before. Rust: `trafilatura/xml_output.rs::clean_attributes`.
- META_ATTRIBUTES reordered and extended (section 4): attribute order of the xml `<doc>` element and of html
  `<meta>` tags changes, and both gain image, pagetype, filedate. Rust: `trafilatura/xml_output.rs::meta_items`.
- `build_json_output`: `raw_text` is no longer emitted with metadata. Rust: `output.rs::build_json_output`.
- `xmltocsv`: 7 more columns after pagetype: author, description, sitename, `;`-joined categories, `;`-joined tags,
  language, filedate. Rust: `trafilatura/csv_output.rs::csv_output`.
- TEI only (not covered): TEI_VALID_ATTRS + `url`, `graphic@src` → `url`, publisher string, header notes,
  `langUsage`, one `term` per category/tag.
- No behaviour change: early returns in `_escape_and_convert_math` and `_escape_block_start` (necessary conditions
  of the patterns), `tag` local, CONTROL_PARSER inlined.

### xpaths.py
- Every `re:test(@x, …)` is guarded as `(@x and re:test(@x, …))`. Same result as long as no pattern matches the
  empty string (lxml's `re:test` reads a missing attribute as `""`); assert that in the generator.
- REMOVE_COMMENTS_AND_LISTS_XPATH: + final predicate `[not(.//h1)]`.
- RAW_TREE_PRUNE_XPATH[0]: an infinite-scroll container is kept if it holds an h1, or, when the document has no h1,
  the document's first h2; mvp-post-add boxes always go.
- **new** COMMENTS_DIV_TEXT_XPATH.
- AUTHOR_XPATHS / AUTHOR_DISCARD_XPATHS[0] are now Python functions over `tree.iter(...)` with compiled regexes:
  `rel='me'` (a child-element test) dropped; class regex `author[- ]?name|AuthorName|authorName` (space allowed);
  discard: `@id='comments'`/`@class='comments'` folded into the regexes; document-level siblings of the root are
  not visited. `extract_metainfo` / `prune_unwanted_nodes` accept callables. Rust: `metadata_xpaths.rs` (generated)
  and `metadata_fields.rs::extract_author`; the fast paths in `dom/fastpath/` keyed on the old strings go stale.
- CATEGORIES_XPATHS / TAGS_XPATHS: `//a[@href]` → `/descendant::a[@href]` (same node-set).
- TITLE_XPATHS, BODY_XPATH, OVERALL/TEASER/PRECISION discard, COMMENTS_XPATH, COMMENTS_DISCARD_XPATH: guards only.

### settings.py / settings.cfg
- BASIC_CLEAN_XPATH: guards only. Also consumed by `justext_lite`.
- `Extractor`: + slot `dedup_seen` (None); unknown `output_format` raises **ValueError** (was AttributeError);
  `date_params = {**set_date_params(EXTENSIVE_DATE_SEARCH), **(date_params or {})}` (a partial dict is completed;
  2.3.1 used it as is). **new** `sanitize_source`. `args_to_extractor(args)` lost `url`.
- `Document.clean_and_trim` **rewritten**: str, list and dict slots all go through `as_list` → `_trim_value`
  (non-str → dropped; 10000-char cap; `unescape` except for url/image/hostname; `line_processing`) → order-preserving
  dedup; categories/tags additionally dedup by `casefold()` keeping the first spelling; a list-valued author is
  re-folded through `normalize_authors`; other slots take the first value or None.
  Rust: `trafilatura/metadata.rs::clean_and_trim`.
- JUSTEXT_LANGUAGES removed. `use_config` reads utf-8 (user file: utf-8-sig).
- settings.cfg: + `COOKIE_FILE`, − `EXTRACTION_TIMEOUT` (network/CLI only); USER_AGENTS comment.

### baseline.py
- `_HTML_MARKUP` changed (section 5): an opening tag with attributes needs `=` and now a closing `>`.
  Rust: `baseline_json.rs` (counterpart regex not located by name).
- `_discourse_texts`: `posts` must be a list. Rust: `baseline_json.rs::discourse_texts`.
- `baseline` / `html2txt` on a tree: `copy_clean_tree` instead of `copy`. Rust: `baseline.rs::baseline`, `html2txt`.

### readability_lxml.py
- No behaviour change: `class_weight` sums a cached `_attribute_weight` (same ±25 per class/id value).

### metadata.py
- `extract_opengraph` (Rust: `metadata_meta.rs::extract_opengraph`): `og:type` → `pagetype = content.lower()` (no
  longer in OG_PROPERTIES); `og:description` has tags removed (HTML_STRIP_TAGS); `og:url` only fills an empty url
  (first valid wins, was last).
- `examine_meta` **rewritten**, returns `(Document, backup_sitename)` (Rust: `metadata_meta.rs::examine_meta`):
  - table-driven (`META_FIELDS`), same attribute precedence property > name > itemprop and same key precedence.
  - `twitter:site` is no longer a publisher name: it is a backup with `application-name` and `*twitter:app:name*`.
    Backup = first value per key; priority application-name, twitter:site, then the others in document order
    (2.3.1: last one seen). The backup is applied **after** JSON-LD (`metadata.sitename or backup`).
  - `citation_author`: `invert_citation_name` ("Last, First" → "First Last" when one side is a single word).
  - tags: `name` keyword metas are split on `,`; `article:tag` values kept whole, except a single one with more
    than one comma, split too; `normalize_tags` no longer re-joins on `", "`; blank tags dropped.
- `extract_meta_json(tree, metadata, backup_sitename)`: JSON_WRAPPER (CDATA / comment wrappers) removed, minified,
  **parsed first**, then `normalize_json_values` on the parsed value; only on JSONDecodeError the old
  `normalize_json` on the text and a second parse, then `extract_json_parse_error`. Rust:
  `metadata.rs::extract_meta_json`.
- `examine_title_element`: `split_title` (last TITLE_SPLIT run, must not end the title) replaces HTMLTITLE_REGEX.
  Rust: `trafilatura/metadata_fields.rs::examine_title_element`.
- `extract_url`: `get_base_url(content)` called directly (was `safe_base_url`). `extract_sitename` removed.
- `extract_catstags`: returns the raw list (dedup and `line_processing` moved to `clean_and_trim`); **new** fallback
  when empty: `.//a[@rel][@href]` whose lower-cased rel tokens hold the metatype (`tag` only without `category`),
  text via `block_text`. Rust: `metadata_fields.rs::extract_catstags`.
- `extract_metadata` (Rust: `metadata.rs::extract_metadata`, `extract_sitename`, `fix_sitename`):
  - `date_config = {**set_date_params(extensive), **(date_config or {})}`.
  - `metadata.language = extract_language(tree)` (`html@lang`, content-language metas, og:locale, via `language_code`).
  - tag links (`extract_catstags("tag")`) now run **before** JSON-LD; JSON-LD keywords fill tags only if still empty.
  - sitename: a value starting with http://, https:// or www. (case-insensitive) is dropped; title-part fallback
    requires HOSTNAME_REGEX.fullmatch (was: contains a dot); capitalised with `.title()` only if no dot and
    `islower()` (was: first char not upper).
  - after `clean_and_trim`: title = `title_from_headline(title, tree, sitename)`; if unchanged,
    `strip_site_suffix(title, sitename, hostname)` (uses courlan `extract_domain("http://" + host)`).
  - image: a non-http(s) image whose first path segment has no dot is `urljoin(metadata.url, image)`.
- No behaviour change: `extract_metainfo` typing.

### json_metadata.py
- Type sets: JSON_ARTICLE_SCHEMA + 9 types, JSON_PUBLISHER_SCHEMA + 4; JSON_SCHEMA_TYPES no longer contains the
  article types (changes which `@type` of a list wins).
- `process_parent(parent, metadata, backup_sitename)` (Rust: `json_metadata.rs::process_parent`): non-dict items
  skipped (was: only falsy ones; others raised into `extract_metadata`'s broad except); `inLanguage` → language if unset; pagetype not passed through
  `normalize_json`; a `webpage` name is only a last resort (used at the end if no backup sitename and plausible);
  authors via `_json_author_name` (type match is case-insensitive `person`; non-str name parts ignored); categories
  = non-empty strings of `as_list(articleSection)`; **new** tags from `keywords` (`_json_keywords`, ≤ 50, no URLs).
- `extract_json`: non-dict blocks skipped; `@context` may be a string, a dict with `@vocab`, or a list of those;
  `www.schema.org` accepted; **new** image from the first article node (`extract_json_image`, resolves `@id`).
  Rust: `json_metadata.rs::extract_json`.
- `extract_json_parse_error`: JSON_TYPE also reads a list of types, first known wins; JSON_CATEGORY reads a string
  or a list. Rust: `json_metadata.rs::extract_json_parse_error`.
- `normalize_authors` (Rust: `json_metadata_authors.rs::normalize_authors`): early return on `http` or `www.`
  prefix only (an e-mail no longer rejects the string; AUTHOR_EMAIL matches are removed instead); AUTHOR_DATELINE
  removed before splitting; AUTHOR_PREFIX and AUTHOR_REMOVE_NUMBERS changed.
- **new** `normalize_json_values`, `unescape_json_string`; `is_plausible_sitename` same.

### meta.py, cli*.py, downloads.py, feeds.py, sitemaps.py, spider.py
- `meta.reset_caches`: no `define_stoplist.cache_clear()`; clears `_attribute_weight` and `_load_cookie_file`.
- Nothing else reaches `extract` / `bare_extraction` / `baseline` / `html2txt` / `extract_metadata`. Signature
  changes there: `extract_robots_sitemaps(..., config)`, `refresh_detection`, `SitemapObject.handle_link(...,
  is_sitemap=)`, `process_result(..., url=None)`, `file_processing` (counter/options required).

## 3. justext_lite.py (to port from scratch)

`extract_paragraphs(root) -> [(text, kind, list_id, block)]`, good blocks only, in document order.

Walk: `iterwalk(root, events=("start", "end", "comment", "pi"))`, read-only. Tag = local name
(`str(tag).rpartition("}")[2]`). State: `nodes` (strings, inline elements opening, `None` closing), `inline` (open
inline elements), `opened` (those open when the block started), `stack` (open PARAGRAPH_TAGS only), `lists` (numbers
of open ol/ul/dl, numbered in document order from 1), `link_chars`, `links`.
- start, element not root and (in `set(BASIC_CLEAN_XPATH(root))` or `_skip`): append `" "`, skip the subtree; its
  end event only contributes its tail. Skipping is tested before the block-tag test, so a skipped block does not
  close the running block.
- `_skip`: tag in SKIP {head, marquee, textarea, iframe, noembed, noframes, dialog}; `noscript` without children
  whose text, left-stripped, starts with `<`; never html/body (by role/style; they can still be BASIC_CLEAN hits);
  `role` lower-cased in {dialog, alertdialog}; `style` matching HIDDEN unless `f"{class} {id}"` matches KEEP_HIDDEN.
- start of a PARAGRAPH_TAGS element: `close()`, push; ol/ul/dl take the next list number. `br`: `"\n"` if `pre` is on
  the stack else `" "`. INLINE tag: node + push, `a` sets `links = 1`.
- end: PARAGRAPH_TAGS → `close()`, pop; INLINE → `None`, pop, `a` sets `links = 0`. Comment and PI events only
  contribute their tail.
- text (element text on start, tail otherwise): whitespace-only and no `pre` on the stack → `" "`; else appended
  as is, and `link_chars += len(_normalize(text))` while `links`.
- `close()`: text = concatenation of the string nodes; kind = `_kind(stack)`; code: `text.lstrip("\r\n").rstrip()`,
  else `_normalize(text.strip())`; non-empty → block `(text, kind, lists[0] if lists else 0, [*opened, *nodes])`
  and its class; then `nodes` cleared, `link_chars = 0`, `opened = inline.copy()`.
- `_kind`: direct parent block is h1–h6 → that tag; any `pre` → `code`; any li/dd/dt → the **first** (outermost)
  ol/ul on the stack, else `ul`; any `blockquote` → `quote`; else `p`.
- `_classify(text, link_chars, in_select)`: `link_chars / len(text) > 0.25` or `"select" in stack` or `©` in text →
  bad; `len < 50` → bad if `link_chars` else short; `len > 150` → good; else neargood.
- `_revise`: short blocks take the class both nearest good/bad neighbours share (missing neighbour = bad); with one
  bad side, good iff the nearest non-short block on the bad side is neargood, else bad; then neargood → bad iff both
  nearest non-neargood neighbours are bad, else good. All neighbour arrays are computed before each pass.
- `_build`: `lxml.html.Element("p")`; code: text only; else replays the nodes (text appended to the last child's tail
  or the current text; elements as `SubElement(current, tag, attrs)` keeping non-empty `href` for `a` and
  `src, alt, title, width, height, data-src*` for `img`); INVALID_XML_CHARS removed from text and values.
- Constants: LENGTH_LOW 50, LENGTH_HIGH 150, MAX_LINK_DENSITY 0.25; PARAGRAPH_TAGS, INLINE: section 5.

`try_justext` then: consecutive ol/ul blocks with the same `list_id` share one `list[@rend=kind]` (block → `item`);
headings → `head[@rend=hN]`; others renamed to their kind; `convert_markup(result_body, options)`; `tidy_spacing` on
every non-code block.

`tidy_spacing(block)`: `iterwalk` start → `.text`, end → `.tail` (the block's own tail included). Each non-empty
value is `_normalize`d; if the previous kept value ended in whitespace (or none yet): when the value starts with
`"\n"` and the previous ends with `" "`, the previous is right-stripped of spaces, else the value is left-stripped.
The value is written back (possibly `""`); the last non-empty one is right-stripped.

Differences from jusText 3.0.2 as ported in `crates/trafilatura-rs/src/justext/`:
- Input: jusText SAX-walked a tree that `basic_cleaning` had mutated (`justext/sax.rs`, `maker.rs`); the new walk
  skips instead, and additionally skips hidden/overlay/raw-text elements.
- PARAGRAPH_TAGS: + ol, select, hr and HTML5 sectioning tags; − textarea (`maker.rs::PARAGRAPH_TAGS`).
- `<br><br>` no longer starts a paragraph; `tags_count`, `dom_path`, `xpath` are gone.
- Whitespace-only text nodes become a space (jusText dropped them: `maker.rs::characters`), so words split by markup
  only are now separated.
- Classification has no stopword counts and no `&copy` test (`classify.rs::classify_paragraphs`); the select test
  is stack membership, not a substring of the dotted path. No stoplists, no heading passes
  (`classify.rs::revise_paragraph_classification`: the short and neargood passes are equivalent, inferred).
- Output is typed blocks with inline elements, not `<p>` with plain text; the reported text length changes too
  (inline markup now joined without spaces after `convert_markup` + `tidy_spacing`).

Python-semantics traps:
- `\s` / `\S` in NEWLINES, SPACES, HIDDEN are Unicode (`str` patterns); `[^\S\n]` = Unicode whitespace minus LF.
  `str.strip()`, `lstrip()`, `rstrip()`, `isspace()` use `str.isspace`, a separate table from `re`'s `\s` (use the
  two tables in `py/`, do not assume they agree); `lstrip("\r\n")` and `rstrip(" ")` are literal sets.
- `len()` in code points for the length and link density; the density is a float division and may exceed 1
  (link text is measured per node before the block is stripped).
- `"\xa9" in text` is tested on the normalised text.
- `.text` / `.tail` are `None` when absent; the `noscript` test reads `.text` of a childless element (markup that
  libxml2 left as text, per the upstream comment). `tidy_spacing` can assign `""` (Open questions 8).
- `elem in dropped`: set membership of lxml proxies (identity of the node).
- `iterwalk` + `skip_subtree()` still delivers the end event of the skipped element; only the last skipped element
  is remembered (`elem is not skipped`).
- `node.attrib.items()` order = source attribute order; `SubElement(parent, tag, dict)` attribute order: Open
  questions 6.
- `zip(blocks, classes, strict=True)`; `lists[0]` is the outermost open list, `next(t for t in stack …)` the
  outermost ol/ul, so nested lists flatten into the outer one with the outer kind.
- BASIC_CLEAN_XPATH uses EXSLT `re:test` with flag `i` on @class and @id separately.

## 4. Public API, options, dependencies

- `extract`, `bare_extraction`, `baseline`, `html2txt`, `extract_metadata`: parameter lists and defaults unchanged.
- Semantics: `url` honoured with `options=`; partial `date_extraction_params` / `date_config` merged over defaults
  (`original_date=True`, `extensive_search` from config, `max_date` today), so `_options.py::_dates` must stop
  applying find_date's own defaults and stop requiring `max_date` for 2.4.0; unknown output format → ValueError.
- `try_justext(tree, url, *, options=None)`, `compare_extraction(tree, body, text, options)`,
  `extract_meta_json(..., backup_sitename)`, `examine_meta` → tuple, `process_parent` / `extract_json` (+
  `backup_sitename`), `is_acceptable_length(..., url)`: changed signatures. Removed: `jt_stoplist_init`,
  `JT_STOPLIST`, `JUSTEXT_LANGUAGES`, `safe_base_url`, `extract_sitename`, `HTML_PARSER`, `LINES_TRIMMING`,
  `HTMLTITLE_REGEX`, `TWITTER_ATTRS`, `CONTROL_PARSER`, `core._YAML_FIELDS`.
- `Extractor`: + `dedup_seen`. `_options.py::_EXTRACTOR_FIELDS` needs no new entry (set internally).
- META_ATTRIBUTES: title, author, url, hostname, description, sitename, date, categories, tags, fingerprint, id,
  license, language, image, pagetype, filedate (2.3.1: sitename, title, author, date, url, hostname, description,
  categories, tags, license, id, fingerprint, language). `Document.__slots__` unchanged.
- `_versions.py`: add 2.4.0 to REPRODUCES; skip the REPRODUCES_JUSTEXT check for it (`_pair_mismatch` would report
  justext as mismatched when it is not installed); courlan stays called, not pinned.
- courlan 1.5.0 (called through hooks, but `trafilatura/links.rs::fix_natively` ports it): `fix_relative_urls` gives
  a scheme-less foreign-host link the base's scheme (was always `http`); `extract_domain` ignores `fast` and uses
  its own public-suffix data; `get_base_url` same.

## 5. Regexes and XPaths, verbatim

Content XPaths (`harness/gen_xpaths2.py`; add COMMENTS_DIV_TEXT_XPATH and the inline recover expression):
```
COMMENTS_DIV_TEXT_XPATH  .//div[not(.//div or .//p or .//list)][string-length(normalize-space()) >= 80]
recover_wild_text (balanced)
  |.//list[preceding-sibling::*[1][self::p][substring(normalize-space(), string-length(normalize-space()))=':']]
REMOVE_COMMENTS_AND_LISTS_XPATH  + [not(.//h1)]
RAW_TREE_PRUNE_XPATH[0]
  .//*[self::div or self::section or self::aside][
  (@id and re:test(@id, 'mvp-post-add-(?:box|wrap)|infinite-?scroll')) or
  (@class and re:test(@class, 'mvp-post-add-(?:box|wrap)|infinite-?scroll'))][
  (@id and re:test(@id, 'mvp-post-add-(?:box|wrap)')) or
  (@class and re:test(@class, 'mvp-post-add-(?:box|wrap)')) or
  (not(.//h1) and not(.//h2[not(//h1) and not(preceding::h2)]))]
BASIC_CLEAN_XPATH  …|.//*[(@class and re:test(@class, RE, 'i')) or (@id and re:test(@id, RE, 'i'))]
  RE = cookie[-_]?(?:banner|bar|consent|law|notice|policy|description)|notice[-_]{0,2}cookie
       |consent[-_]?(?:banner|manager|sdk)|borlabs|cookiebot|cmplz|onetrust|moove[-_]?gdpr      (unchanged)
all other lists: `re:test(@x, …)` → `(@x and re:test(@x, …))`, `re:test(@a|@b, …)` → `((@a or @b) and …)`
```
Metadata XPaths (`harness/gen_meta_xpaths.py`; it reads `.path`, which the author callables do not have):
```
HEADLINE_CONTENT  //@itemprop[.="headline"]/../@content            (metadata.py)
CATEGORIES_XPATHS / TAGS_XPATHS  …//a[@href] → …/descendant::a[@href]
extract_catstags fallback  .//a[@rel][@href]                        (iterfind)
AUTHOR_DISCARD_XPATHS[1]  //time|//figure                           (unchanged)
```
Author patterns, now `re` objects in xpaths.py (`harness/gen_py_regexes.py` via `gen_meta23.sh`; all `search`):
```
AUTHOR_DISCARD_ID      ^comments|comment-?list|ProductReviews
AUTHOR_DISCARD_CLASS   ^[Cc]omments|commentlist|comments-list|sidebar|is-hidden|quote|embedly-instagram|article-(?:share|support)|print|category|meta-date|meta-reviewer
AUTHOR_CLASS_SPECIFIC  author[- ]?name|AuthorName|authorName
AUTHOR_ID_GENERIC      author|zuozhe|bianji|xiaobian
AUTHOR_CLASS_GENERIC   author|channel-name|zuozhe|bianji|xiaobian|submitted-by|posted-by|journalist-name
AUTHOR_ID_ANY          [Aa]uthor
AUTHOR_CLASS_ANY       [Aa]uthor|screenname|writer|[Bb]yline
```
metadata.py / json_metadata.py (`gen_py_regexes.py` via `gen_meta23.sh`; a 2.4 list is needed):
```
JSON_WRAPPER           ^\s*(?:(?://|/\*)\s*)?(?:<!\[CDATA\[|<!--)(?:\s*\*/)?|(?:(?://|/\*)\s*)?(?:\]\]>|--!?>)(?:\s*\*/)?\s*$
TITLE_SEPARATORS       –•·—|⁄*⋆~‹«<›»>:-
TITLE_SPLIT            (?:\s+[–•·—|⁄*⋆~‹«<›»>:-])+\s+
NON_WORD               \W+
HOSTNAME_REGEX         (?:[\w-]+\.)+(?:[^\W\d_]{2,}|xn--[a-z\d-]+)
TITLE_AFTER_HEADLINE   \s*(?:[|–—•·~»›«‹-]|\s:)(?:\s+|$)
TITLE_BEFORE_HEADLINE  (?:\s[|–—•·~:»›/-]|:)\s*$
TITLE_TYPOGRAPHY       „“”«» → "   ‘’‚ → '   –— → -   U+00AD → deleted      (str.translate)
JSON_TYPE              "@type"\s*:\s*(?:"([^"]*)"|\[([^\]]*)\])            (DOTALL dropped)
JSON_CATEGORY          "articleSection"\s*:\s*(?:"([^"\\]+)|\[([^\]]*)\])  (DOTALL dropped)
JSON_STRING            "([^"\\]+)"
JSON_SCHEMA_ORG        ^https?://(?:www\.)?schema\.org                      (IGNORECASE)
AUTHOR_PREFIX          ^(?:(?:[\wäöüß]+\s+){0,4}?by(?:\s+|$)|([a-zäöüß]+(ed|t))? ?(written by|words by|words|by|von|from|por|par|door) )   (IGNORECASE)
AUTHOR_REMOVE_NUMBERS  (?:\b\d.|\d+\s).*$
AUTHOR_DATELINE        \s+(?:in|reporting\s+from)\s+[A-ZÀ-Þ][^,;|/&]*?(?:,\s*[A-ZÀ-Þ][^\s,;|/&]*)?(?=\s+(?:and|with)\s+|\s*[,;|/&]|$)
language_code          [\s,;]+  and  [-_]                                    (re.split, utils.py)
```
Removed: HTMLTITLE_REGEX. Unchanged but newly used: HTML_STRIP_TAGS on og:description and in `normalize_json_values`.

Pipeline regexes (hand-ported so far; no generator covers them):
```
utils.INVALID_XML_CHARREFS   &#(?:0*(?:[0-8]|1[124-9]|2[0-9]|3[01]|6553[45])(?![0-9])|[xX]0*(?:[0-8bBcCeEfF]|1[0-9a-fA-F]|[fF]{3}[eEfF])(?![0-9a-fA-F]));?
utils.IMAGE_EXTENSION        \S\.(avif|bmp|gif|hei[cf]|jpe?g|png|webp)(\b|$)                (IGNORECASE)
utils.PLACEHOLDER_IMAGES     blank dummy spacer placeholder pixel 1x1 transparent           (str.startswith)
utils.HEAD_CONTENT_TAGS      base link meta noscript script style template title
main_extractor.CODE_LANGUAGE [\w+#.-]+                                                       (fullmatch)
htmlprocessing.PERMALINK_CLASSES  headerlink doc-anchor
baseline._HTML_MARKUP        </(NAMES)>|<(NAMES)(?:/?>|\s[^<>=]*=[^<>]*>)                    (IGNORECASE; NAMES unchanged)
xml._DOLLAR_MATH             (?<![\\$])\$\$[^$]+?\$\$|(?<![\\$])\$(?=[^\s$])[^$\n]*?(?<=[^\s\\])\$(?![\w({])
xml._MATH_SPAN_RE            ((?s:(?<!\S)\\\[.+?\\\])|\\\(.+?\\\)|<_DOLLAR_MATH>)
xml._HTML_ENTITY_RE          &(#(?:[0-9]+|[xX][0-9a-fA-F]+);|[A-Za-z][A-Za-z0-9]+;)
justext_lite.HIDDEN          display\s*:\s*none                                              (IGNORECASE)
justext_lite.KEEP_HIDDEN     faq|accordion|collaps                                           (IGNORECASE)
justext_lite.NEWLINES        \s*[\n\r]\s*
justext_lite.SPACES          [^\S\n]+
justext_lite.PARAGRAPH_TAGS  body blockquote caption center col colgroup dd div dl dt fieldset form legend optgroup
                             option p pre select table td tfoot th thead tr ol ul li h1 h2 h3 h4 h5 h6 address article
                             aside details dialog dir figcaption figure footer header hgroup hr main menu nav section summary
justext_lite.INLINE          a b strong i em u kbd samp tt var sub sup code del s strike img
```
`_HTML_ENTITY_RE` named entities look up `html.entities.html5` with the trailing `;`
(`harness/gen_trafilatura_tables.py` already emits html.unescape's tables).

## 6. Suggested porting order

Stage names are those of `harness/ref2_stages.py`. Hooks that break against 2.4.0:
- `core._prepare_tree` returns one tree: the `clean` stage must call `tree_cleaning(copy(tree), options)` itself.
- `compare_extraction(cleaned_tree_backup, copy(tree), *result, options)` → `compare_extraction(tree, *result, options)`.
- `escalate`: the replayed order and gate are 2.3.1's (retry first, `j_len > r_len`, balanced only).
- `stoplist` mode imports `justext.core.define_stoplist` and `external.jt_stoplist_init`: both gone.
- No stage covers the deferred-list recount; `content` now serializes `deferred="1"` and may return the gated text.
- `harness/ref_justext.py` dumps jusText `Paragraph` fields: needs an `extract_paragraphs` dump instead.
- `harness/gen_meta_xpaths.py` fails on the author callables; `gen_xpaths2.py` misses COMMENTS_DIV_TEXT_XPATH.
- Hooks `safe_base_url` and `justext_stoplist` resolve names that no longer exist.

Order:
1. Plumbing: `.venv-t24`, `Engine::V2_4`, `_versions.py`, a 2.4 copy of `ref2_stages.py`, regenerated XPaths.
2. `utils.py` loading (`INVALID_XML_CHARREFS`, `_relocate_head_content`) and text helpers (ZWJ) → `load`.
3. XPaths → `forum`, `prune_raw`.
4. `tree_cleaning` → `clean`; `convert_tags`, `convert_quotes` → `convert`, `prune_comments`.
5. Main extractor (titles, code, quotes, divs, deferred lists) → `content`; txt serializer → `txt_content`.
6. `baseline.py` → `baseline_raw`, `html2txt`.
7. `justext_lite` + `try_justext` + `convert_markup` → a new `justext` stage (blocks and body), then `compare`.
8. Cascade (`baseline` with comments, escalation, deferred recount) → `baseline`, `escalate`, `txt`.
9. `final` for the six text configs, then comments on (`extract_comments`), dedup (`dedup_seen`), tree input.
10. Markdown (`_process_quote`, list indent, fences, `$` math), then xml / html / csv / json.
11. Metadata (`meta2`-style jobs), links and images (`document_base_url`, `image_src`), language, `funcs`, `trees`.

## 7. Open questions (need a run against Python 2.4.0)

1. `tree_cleaning` deletions: 2.3.1 deleted inside `tree.iter(tag)`; lxml's iterator precomputes the next match, so
   after deleting an element that contains another of the same tag the walk continues in the detached subtree and
   ends there, leaving later elements of that tag in place (inferred from lxml's iterator, not run).
   `strip_elements` removes all of them. Confirm on pages with nested svg / nav / aside, and check that the Rust
   2.3.1 path reproduces the early stop before sharing code. Also: `strip_elements(with_tail=False)` leaves the tail
   as its own libxml2 text node where `delete_element` concatenated strings; equal through lxml, not node for node.
2. `document_base_url` and `extract_url` call `urlsplit` / courlan `get_base_url` without a guard inside
   `bare_extraction`'s `try`; a ValueError (e.g. a bracketed netloc in `<base href>` or an og: content) would
   discard the document (inferred). `extract_metadata()` called directly would raise instead.
3. `handle_image` uses `urljoin(options.url, link)` with the base URL; which links stay on the native
   `py/urllib.rs` path with a full page URL as base (query, fragment, `..`), and `fix_natively` against courlan 1.5.0.
4. Language with metadata: `language_classifier` runs on every metadata call when py3langid is installed; whether
   the native langid port may answer here, and what `detectable_languages()` returns for a patched identifier.
5. Guarded `re:test`: confirm no pattern matches `""` (generator assert), and that `preceding::h2`, `//@itemprop[…]/../
   @content` and the `substring(normalize-space(), …)` predicate evaluate identically in `dom/xpath.rs`
   (XPath whitespace and `string-length` vs Python's).
6. `SubElement(parent, tag, attrs_dict)` attribute order in lxml 6.1.3 (insertion order or sorted) for `img` built by
   `_build`; visible only if a graphic survives without `handle_image` rewriting it.
7. jusText body through `convert_tags`: the link-density container pass (`div|li|p` with links off), Yoast `strong`
   → `head`, empty `sub`/`sup` removal and formatting conversion now act on jusText output; confirm on the corpus
   which of them fire, and that `head`/`item`/`quote` blocks built by `lxml.html.Element` behave like the
   `etree.Element` ones elsewhere (`HtmlElement` proxies, `text_content`).
8. `tidy_spacing` writes `""` into `.text` / `.tail`; whether a later `if elem.text` / serializer / `xmlAddChild`
   merge sees a difference from `None` in the Rust DOM.
9. `clean_and_trim` on JSON-LD lists/dicts in str slots (sitename, title): 2.3.1 raised for a non-str sitename
   (rerun in Python); 2.4.0 coerces. Which former `Unsupported` cases become ordinary outputs.
10. `_relocate_head_content` runs for `load_html` inputs only, not for caller trees (`copy_clean_tree`); and whether
    htmldate / metadata, which read `.//head/meta`, see moved elements differently.
11. Dedup: with `dedup_seen`, `handle_textnode` and the body-level `duplicate_test` share one set per extraction;
    the Rust journal (undo on Python rerun) must replay `lru.get(...) - 1` without an increment.
12. dateparser 1.5.1 sits next to 2.4.0 in the audit tree: the native date shortcuts are generated for 1.5.0.
