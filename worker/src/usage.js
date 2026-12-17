export const USAGE = `trafilatura-rs on Cloudflare Workers
Main-text extraction with the same output as Python trafilatura 2.3.1 on the same decoded page.

  GET  /extract?url=https://example.org/article&output_format=markdown
  POST /extract?output_format=json&include_links=1      (HTML as the request body)

Options (trafilatura.extract names): output_format=txt|markdown|json|xml|html|csv, favor_precision, favor_recall,
fast, include_comments, include_tables, include_links, include_images, include_formatting.

Source: https://github.com/Hexay/trafilatura-rs`;
