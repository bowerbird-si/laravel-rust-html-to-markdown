# Troubleshooting

Look up every `HtmlToMarkdownError` variant and resolve common issues with tables, heading styles, raw HTML, limits, and HTML5 parsing differences.

## Error reference

`HtmlConverter::convert` returns `Result<String, HtmlToMarkdownError>`. The enum is `#[non_exhaustive]`, and a converter remains reusable after returning an error.

| Variant | Message | Cause | Fix |
| --- | --- | --- | --- |
| `InvalidHtml` | `Invalid HTML was provided` | Non-whitespace input parsed to zero content elements or lacked an HTML root. | Check that the input contains HTML markup or text (empty/whitespace-only input returns `Ok("")`). |
| `Coercion` | `Cannot coerce this value to string` | An option expecting a scalar string (such as `remove_nodes`, `header_style`, or `list_item_style`) was passed a JSON array or object. | Supply a scalar string or use the typed setters on `Configuration`. |
| `InputTooLarge { limit, actual }` | `HTML input has <actual> bytes, above the <limit>-byte limit` | `html.len()` (UTF-8 byte length) exceeded `Configuration::max_input_bytes` (or `"max_input_bytes"`). | Reject oversized payloads upstream or raise `max_input_bytes`. |
| `DepthLimit { limit }` | `HTML nesting exceeds depth limit <limit>` | Parsed DOM nesting exceeded `Configuration::max_depth` (default `512`). | Reject deeply nested untrusted input or raise `max_depth` if trusted documents require it. |
| `Converter(message)` | `<message>` | A custom `Converter::pre_convert` or `Converter::convert` returned an error. | Inspect the custom converter's validation logic and `ConversionContext::config()`. |

## Tables stay raw HTML instead of Markdown

**Symptom:** `<table>...</table>` passes through unchanged as HTML instead of converting to Markdown pipes.

**Cause:** Matching `league/html-to-markdown`, Markdown table conversion is opt-in. In addition, nested tables or malformed table markup (such as a `<div>` directly inside `<table>`, a `<col>` outside `<colgroup>`, or a stray `<tbody>`) intentionally fall back to HTML.

**Fix:** Register `TableConverter` via `converter.environment_mut().add_converter(TableConverter)` (or set `section.tables = true` on `HtmlToMarkdownConfig` in Laravel), and normalize malformed or nested HTML tables before conversion if you need Markdown pipes.

## Headings use underlines instead of `#` prefixes

**Symptom:** `<h1>Title</h1>` converts to `Title\n=====` instead of `# Title`.

**Cause:** League's default `header_style` is `setext`, which underlines `<h1>` and `<h2>`.

**Fix:** Call `config.set_header_style(HeaderStyle::Atx)` (or pass `"header_style": "atx"` in `Options`).

## Raw HTML or unsafe links survive in the Markdown output

**Symptom:** `<script>`, `<iframe>`, inline event attributes, or `javascript:` links still appear in the output or after Markdown rendering.

**Cause:** HTML to Markdown conversion preserves unsupported raw HTML by default and is **not** an HTML sanitizer. Setting `strip_tags` or `remove_nodes` changes formatting output without establishing a security boundary.

**Fix:** Configure your Markdown renderer to disallow raw HTML and restrict URL schemes, or sanitize HTML with [`laravel-rust-purifier`](https://oss.bowerbird.si/purifier/) before or after rendering. See [Security](security.md).

## `InputTooLarge` or `DepthLimit` errors on user HTML

**Symptom:** `convert()` fails with `HtmlToMarkdownError::InputTooLarge` or `HtmlToMarkdownError::DepthLimit`.

**Cause:** `max_input_bytes` checks the UTF-8 byte count (not character count) and defaults to `None` (no cap unless you configure one). `max_depth` defaults to `512` levels below the document root, including text nodes.

**Fix:** Always set an explicit `max_input_bytes` for untrusted HTTP input, handle `InputTooLarge` / `DepthLimit` as client errors (`422` or `413`), and reuse the `HtmlConverter` instance safely on subsequent requests.

## Misnested tags differ from PHP `libxml` output

**Symptom:** Malformed input such as `<strong><em>x</strong> y` produces slightly different emphasis boundaries than PHP `league/html-to-markdown`, or `suppress_errors` appears to have no effect.

**Cause:** Rust parses with an HTML5 parser rather than PHP's `libxml` DOM loader, so active formatting elements are reconstructed according to HTML5 rules and `suppress_errors` is accepted for configuration compatibility only.

**Fix:** Review the parser-sensitive cases in the [parity matrix](https://github.com/bowerbird-si/laravel-rust-html-to-markdown/blob/main/parity.toml) and normalize broken HTML upstream if exact `libxml` recovery matters.

## Alternate list markers reset between calls

**Symptom:** Calling `convert()` twice with `list_item_style_alternate` starts both documents with `list_item_style` instead of carrying the toggled marker across calls.

**Cause:** Unlike PHP's stateful converter instance, Rust resets list alternation state on every `convert()` call so a shared `Send + Sync` converter produces deterministic output across concurrent requests.

**Fix:** Rely on per-document determinism; do not depend on cross-call mutation of shared converter state.

## Custom converter breaks inline Markdown inside wrapped elements

**Symptom:** Wrapping or overriding a built-in default, `div`, or `a` converter causes surrounding code or Markdown syntax to stay raw HTML.

**Cause:** The engine inspects `Converter::kind()` (`ConverterKind`) to decide when raw HTML output suppresses Markdown syntax recognition.

**Fix:** Return the wrapped converter's `ConverterKind` from your custom `Converter` implementation.

## Next steps

- [Getting started](getting-started.md) — install the adapter or core crate, configure options, and register `TableConverter`.
- [Cookbook](cookbook.md) — tested recipes for Laravel services, limits, concurrency, and custom converters.
- [Migrating from PHP](migrating-from-php.md) — full `league/html-to-markdown` API and option table.
- [Security](security.md) — trust boundaries, raw HTML handling, and input/depth limits.
