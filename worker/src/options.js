// Query string -> trafilatura.extract keyword arguments (names as in docs/wasm.md).
const FLAGS = [
  "favor_precision",
  "favor_recall",
  "fast",
  "include_comments",
  "include_tables",
  "include_links",
  "include_images",
  "include_formatting",
];

export const CONTENT_TYPES = {
  txt: "text/plain; charset=utf-8",
  markdown: "text/markdown; charset=utf-8",
  json: "application/json; charset=utf-8",
  xml: "application/xml; charset=utf-8",
  html: "text/html; charset=utf-8",
  csv: "text/csv; charset=utf-8",
};

export class OptionError extends Error {}

function flag(name, value) {
  if (value === "1" || value === "true") return true;
  if (value === "0" || value === "false") return false;
  throw new OptionError(`${name} must be true or false`);
}

export function optionsFromQuery(params) {
  const options = { output_format: params.get("output_format") ?? "txt" };
  if (!(options.output_format in CONTENT_TYPES)) {
    throw new OptionError(`output_format must be one of ${Object.keys(CONTENT_TYPES).join(", ")}`);
  }
  for (const [name, value] of params) {
    if (FLAGS.includes(name)) options[name] = flag(name, value);
    else if (name !== "output_format" && name !== "url") throw new OptionError(`unknown option ${name}`);
  }
  return options;
}
