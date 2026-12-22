"""The native str.casefold() (trafilatura2/metadata_clean.rs) against the running interpreter's, per code point.
  target/iter/harness casefold native.jsonl && python3.X harness/diff_casefold.py native.jsonl
Run it under every supported Python: each ships its own Unicode tables."""
import json
import sys
import unicodedata

covered, bad = 0, []
with open(sys.argv[1], encoding="utf-8") as f:
    for line in f:
        code, native = json.loads(line)
        covered += 1
        if chr(code).casefold() != native:
            bad.append(f"U+{code:04X}")
print(f"Python {sys.version.split()[0]} (Unicode {unicodedata.unidata_version}): {covered} covered natively, "
      f"{len(bad)} differ {bad[:20]}")
