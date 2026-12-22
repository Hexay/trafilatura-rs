# What runs in Rust

Every call below gives the same result as the installed trafilatura (1.11.0 or 2.4.0) on all 10,666 pages of the
parity corpus, with and without comments, unless stated otherwise. Anything else runs the installed Python function.
`trafilatura_rs.supports(**kwargs)` and the `supports_*()` predicates say which path a call takes. Single documents
the port declines inside a covered call rerun in Python; see
[metadata-formats-scope.md](metadata-formats-scope.md#not-covered-stays-on-python).

## extract()

Input is a str, or bytes decoded by the installed trafilatura's own `decode_file` (as its `load_html` does). That
includes the trafilatura command line, which passes file contents as bytes with `options=Extractor(...)`.

With 2.4.0, an `lxml.html.HtmlElement` also runs in Rust (`extract` and `bare_extraction`, the same configurations).
2.4.0 extracts from `copy(tree)`, so Rust copies the libxml2 nodes the same way lxml's `copy()` does (the
document's properties, the element subtree and its tail text, no doctype; no reserialising) and the caller's tree is left
untouched, as in Python. Verified on the 10,562 to 10,620 corpus pages each builder parses, for trees from
`lxml.html.fromstring`, `document_fromstring` and `trafilatura.load_html`: outputs and the caller's tree after the
call (`etree.tostring`) equal Python's (`tools/parity.sh trees2:<cfg>:<source>`). 1.11.0 cleans the caller's tree in
place (changed on 10,549 of 10,562 pages), so 1.11.0 trees run in Python. Other trees (`etree._Element` from
`etree.HTMLParser`, `_ElementTree`) run in Python, where `load_html` rejects them and `extract` returns None.

Plain text (`trafilatura_rs.VERIFIED`):

| Configuration | Arguments |
|---|---|
| Default | |
| Precision | `favor_precision=True` |
| datatrove / FineWeb | `favor_precision=True, deduplicate=True` |
| Recall | `favor_recall=True` |
| Fast | `no_fallback=True` (2.4.0: also `fast=True`) |
| No tables | `include_tables=False` |

`favor_precision=True, favor_recall=True` is the recall call (trafilatura gives recall precedence).

Other outputs (`trafilatura_rs.verified_outputs()`):

| Output | Arguments | Focus |
|---|---|---|
| Markdown | `output_format="markdown"` (or `include_formatting=True` with txt) | default, precision, recall, fast |
| Text with metadata | `with_metadata=True` | default, precision, recall, fast |
| JSON, with or without metadata | `output_format="json"` | default, precision, recall, fast |
| Markdown with metadata | `output_format="markdown", with_metadata=True` | default |
| XML, HTML, CSV, with or without metadata | `output_format="xml"` / `"html"` / `"csv"` | default |
| Links | `include_links=True` with txt, markdown, JSON or XML, with or without metadata | default |
| Images | `include_images=True`, the same outputs | default |
| Links and images | both, with txt, and with JSON with metadata | default |
| Target language | `target_language="en"` (any str) with txt, and with JSON with metadata | default, precision, recall, fast |

Relative link targets and image sources are resolved as courlan and `urllib.parse` do: natively for the common URL
shapes with the courlan each engine follows (1.4.0 for trafilatura 1.11.0, 1.5.0 for 2.4.0), through Python for the
rest and with any other courlan (1.5.0 resolves scheme-less links to other hosts differently).

With `target_language`, the `<meta>` language check, jusText's language stoplist and the language filter run in Rust.
Detection is py3langid 0.4.0's `classify`, ported: the port scores in f64 and bounds the float32 rounding numpy's
BLAS can add in any summation order, and answers only when the winner is ahead of every other language by more than
that bound. Otherwise, or with another py3langid, a patched `language_classifier` or a non-default identifier, the
installed py3langid decides. Checked on the corpus (`lang_*` configs: English over every focus, German and French) and
on 117k texts, prefixes and upper-cased variants (`harness/diff_langid.py`): no mismatch, 10 texts deferred to Python.

These options combine with any configuration above:

- `url`, `record_id`
- `deduplicate=True`, with or without metadata (checked with precision and recall, and with metadata for every
  output format and with links and images). See [Deduplication](#deduplication).
- `options=Extractor(...)`, `config=` / `settingsfile=` (settings.cfg sizes, `MAX_TREE_SIZE` in 2.4.0,
  `EXTENSIVE_DATE_SEARCH`), `max_tree_size=` (1.11.0)
- `url_blacklist`, `author_blacklist`, `only_with_metadata`
- `prune_xpath` with a str or a list of str, whatever the expressions select: elements are pruned; text,
  attribute and namespace nodes, strings and numbers return None or raise exactly as trafilatura does (its loop
  reads `.tail` / `.getparent()` from them), and so do XPath syntax and evaluation errors (`XPathSyntaxError`,
  `XPathEvalError`, with lxml's message)
- `date_extraction_params` with `max_date` and optionally `original_date`, `extensive_search`
  (and `outputformat="%Y-%m-%d"`)

## Metadata

Title, author, date, sitename, categories, tags, license and JSON-LD run in Rust, including a port of htmldate
1.11.0's `find_date`. courlan's URL helpers are called in Python. htmldate's dateutil and dateparser calls are
answered by native ports at the `REPRODUCES_DATES` versions, except for rare strings, which run in Python; at other
versions they all run in Python. Details: [metadata-formats-scope.md](metadata-formats-scope.md).

Metadata needs trafilatura installed, Python 3.11+ and htmldate 1.11.0 (`REPRODUCES_METADATA`); otherwise the
call runs in Python. As in trafilatura, the date search is bounded by today's date.

## Other functions

```python
from trafilatura_rs import bare_extraction, baseline, extract_metadata, find_date, html2txt
```

`install()` and `TRAFILATURA_RS=1` swap these too, including the references trafilatura uses internally. Those
internal calls pass lxml trees, so they run in Python.

| Function | Runs in Rust | Predicate |
|---|---|---|
| `html2txt(content, clean=True)` | every call on str/bytes | `supports_html2txt` |
| `baseline(filecontent)` | every call on str/bytes | `supports_baseline` |
| `extract_metadata(filecontent, default_url, date_config, extensive, author_blacklist)` | `date_config` as `extract`'s `date_extraction_params` | `supports_extract_metadata` |
| `bare_extraction(filecontent, ...)` | `output_format="python"` (the default), the configurations in `VERIFIED_BARE`, with or without metadata; `include_links` / `include_images` in `VERIFIED_BARE_FEATURES` (default focus); `deduplicate`; plus the options above | `supports_bare_extraction` |
| `htmldate.find_date(htmlobject, ...)` | `extensive_search`, `original_date`, `url`, `max_date` as str | `supports_find_date` |

`bare_extraction` returns trafilatura's own `Document` (1.11.0: its dict, as `as_dict=True` does by default) with
every slot filled from Rust. `body` and `commentsbody` are lxml trees rebuilt element by element from the Rust trees,
then checked: `etree.tostring` of each must equal the Rust tree's, or the call reruns in Python. The elements are
plain `etree._Element`s, where Python's trees hold some `lxml.html.HtmlElement` proxies. Pages with tag names lxml's
API refuses (`<ahref="x">` parses as a tag), and 1.11.0's errors on unparseable pages, rerun in Python: 27 to 75 of
the 10,666 pages per configuration.

`extract_metadata`, `bare_extraction` with metadata and `find_date` need the same versions as metadata in `extract`.

## Deduplication

trafilatura keeps one process-global LRU (`trafilatura.deduplication.LRU_TEST`), so with `deduplicate=True` a
page's output depends on every page deduplicated before it. trafilatura-rs keeps that cache in Rust and makes it the
only one its calls use, so `extract` and `bare_extraction` give trafilatura's output for any sequence of calls:

- A call or document that runs in Python (not covered, or a page the port declines) runs with trafilatura's
  `LRU_TEST` pointed at the Rust cache, so it sees and updates the same state.
- A Rust call whose result is discarded for such a rerun first undoes its own cache updates (the core journals them
  per call), so no page is counted twice.
- Deduplicating calls are serialized by a lock, as the cache's updates are in Python.

`trafilatura_rs.reset_caches()` clears it. Calls made to Python trafilatura directly, not through trafilatura_rs or
`install()`, keep using trafilatura's own cache.

## Runs in Python

- `target_language` with other outputs, with `include_links` / `include_images`, or a non-str value, and
  `bare_extraction` with `target_language`
- lxml trees with 1.11.0, trees other than `lxml.html.HtmlElement`, and trees for functions other than `extract`
  and `bare_extraction`
- responses and other non-str/bytes input
- `bare_extraction` results holding a comment or processing instruction (trees from `lxml.html.fromstring` keep
  them): about 1% of pages
- 2.4.0's `deduplicate` given a scoped `LRUCache` (trafilatura updates the caller's object)
- metadata on Python 3.10, whose `datetime.fromisoformat` (called by htmldate) accepts far less than 3.11's
- `find_date` with URLs to download, `min_date`, another `outputformat` or `deferred_url_extractor`
- every call, when the installed versions are not ones trafilatura-rs reproduces (see the README, Exactness)

The full list, including single documents the port declines:
[metadata-formats-scope.md](metadata-formats-scope.md#not-covered-stays-on-python).
