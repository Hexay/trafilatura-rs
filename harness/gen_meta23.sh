#!/usr/bin/env bash
# Regenerate the trafilatura 2.4.0 metadata tables from the 2.x venv ($PY23): XPaths, the regexes changed since
# 1.11.0 (the others are shared with crates/trafilatura-rs/src/trafilatura/meta_regexes.rs) and the
# str.isalpha/punctuation tables.
set -euo pipefail
. "$(dirname "$0")/../tools/env.sh"
SRC=$ROOT/crates/trafilatura-rs/src
"$PY23" "$ROOT/harness/gen_meta_xpaths.py" > "$SRC/trafilatura2/metadata_xpaths.rs"
"$PY23" "$ROOT/harness/gen_unicode_tables.py" meta > "$SRC/py/tables_meta.rs"
"$PY23" "$ROOT/harness/gen_py_regexes.py" \
  "trafilatura 2.4.0 metadata.py, json_metadata.py and xpaths.py (author callables) patterns changed since 1.11.0 (harness/gen_meta23.sh)" \
  JSON_MINIFY=trafilatura.metadata:JSON_MINIFY \
  JSON_WRAPPER=trafilatura.metadata:JSON_WRAPPER \
  TITLE_SPLIT=trafilatura.metadata:TITLE_SPLIT \
  NON_WORD=trafilatura.metadata:NON_WORD \
  HOSTNAME_REGEX=trafilatura.metadata:HOSTNAME_REGEX \
  TITLE_AFTER_HEADLINE=trafilatura.metadata:TITLE_AFTER_HEADLINE \
  TITLE_BEFORE_HEADLINE=trafilatura.metadata:TITLE_BEFORE_HEADLINE \
  JSON_TYPE=trafilatura.json_metadata:JSON_TYPE \
  JSON_CATEGORY=trafilatura.json_metadata:JSON_CATEGORY \
  JSON_STRING=trafilatura.json_metadata:JSON_STRING \
  JSON_SCHEMA_ORG=trafilatura.json_metadata:JSON_SCHEMA_ORG \
  AUTHOR_PREFIX=trafilatura.json_metadata:AUTHOR_PREFIX \
  AUTHOR_REMOVE_NUMBERS=trafilatura.json_metadata:AUTHOR_REMOVE_NUMBERS \
  AUTHOR_EMAIL=trafilatura.json_metadata:AUTHOR_EMAIL \
  AUTHOR_SPLIT=trafilatura.json_metadata:AUTHOR_SPLIT \
  AUTHOR_DATELINE=trafilatura.json_metadata:AUTHOR_DATELINE \
  AUTHOR_DISCARD_ID=trafilatura.xpaths:AUTHOR_DISCARD_ID \
  AUTHOR_DISCARD_CLASS=trafilatura.xpaths:AUTHOR_DISCARD_CLASS \
  AUTHOR_CLASS_SPECIFIC=trafilatura.xpaths:AUTHOR_CLASS_SPECIFIC \
  AUTHOR_ID_GENERIC=trafilatura.xpaths:AUTHOR_ID_GENERIC \
  AUTHOR_CLASS_GENERIC=trafilatura.xpaths:AUTHOR_CLASS_GENERIC \
  AUTHOR_ID_ANY=trafilatura.xpaths:AUTHOR_ID_ANY \
  AUTHOR_CLASS_ANY=trafilatura.xpaths:AUTHOR_CLASS_ANY \
  'CATEGORY_HREF=@:/categor(?:y|ies|s)?/' \
  'TAG_HREF=@:/tag(?:y|ies|s)?/' \
  > "$SRC/trafilatura2/meta_regexes.rs"
