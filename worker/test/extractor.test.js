import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { Extractor, Status } from "../src/extractor.js";
import { OptionError, optionsFromQuery } from "../src/options.js";
import { decodeHtml, parseTarget } from "../src/page.js";

const module = new WebAssembly.Module(readFileSync(new URL("../build/trafilatura_rs.wasm", import.meta.url)));
const PAGE = `<html><head><title>Example title</title></head><body><nav>Home | About</nav><article><h1>Example title</h1>
<p>A first paragraph that is long enough to be kept by the extractor as the main text of this page.</p>
<p>A second paragraph with a <a href="/x">link</a> in it, so that the output has more than one block.</p>
</article><footer>Copyright</footer></body></html>`;

test("extracts markdown without the boilerplate", () => {
  const { status, text } = new Extractor(module).extract(PAGE, { output_format: "markdown" });
  assert.equal(status, Status.OK);
  assert.match(text, /^# Example title\n/);
  assert.doesNotMatch(text, /Copyright|Home \| About/);
});

test("one instance serves many calls", () => {
  const extractor = new Extractor(module);
  const first = extractor.extract(PAGE).text;
  for (let i = 0; i < 50; i++) assert.equal(extractor.extract(PAGE).text, first);
});

test("json with metadata carries the title and the date limit", () => {
  const options = { output_format: "json", with_metadata: true, max_date: "2026-12-16" };
  const { status, text } = new Extractor(module).extract(PAGE, options);
  assert.equal(status, Status.OK);
  assert.equal(JSON.parse(text).title, "Example title");
});

test("reports pages without content and bad options", () => {
  const extractor = new Extractor(module);
  assert.equal(extractor.extract("<html><body></body></html>").status, Status.NO_CONTENT);
  assert.equal(extractor.extract(PAGE, { nope: true }).status, Status.BAD_REQUEST);
});

test("query options are validated", () => {
  assert.deepEqual(optionsFromQuery(new URLSearchParams("favor_precision=1&include_tables=false")), {
    output_format: "txt",
    favor_precision: true,
    include_tables: false,
  });
  assert.throws(() => optionsFromQuery(new URLSearchParams("output_format=pdf")), OptionError);
  assert.throws(() => optionsFromQuery(new URLSearchParams("fast=yes")), OptionError);
  assert.throws(() => optionsFromQuery(new URLSearchParams("with_metadata=1")), /unknown option/);
});

test("pages are decoded with the declared charset", () => {
  const latin1 = Uint8Array.from([0x3c, 0x70, 0x3e, 0xe9, 0x3c, 0x2f, 0x70, 0x3e]);
  assert.equal(decodeHtml(latin1, "text/html; charset=ISO-8859-1"), "<p>é</p>");
  const meta = new TextEncoder().encode('<meta charset="windows-1251"><p>');
  assert.equal(decodeHtml(Uint8Array.from([...meta, 0xe9]), "text/html"), '<meta charset="windows-1251"><p>й');
  assert.throws(() => parseTarget("file:///etc/passwd"), /http or https/);
});
