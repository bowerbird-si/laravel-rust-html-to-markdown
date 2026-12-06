# ADR 0001: Arena-backed `html5ever` DOM, `ConverterKind`, and per-call conversion context

- **Date:** 2026-12-06
- **Status:** Accepted

## Context

`league/html-to-markdown` mutates a PHP `DOMDocument` in place from the inside out, stores transient conversion flags on `HtmlConverter` (plus mutable state on `TableConverter` for caption/column alignments and on `ListItemConverter` for `list_item_style_alternate`), classifies converters via `instanceof DefaultConverter` / `DivConverter` / `LinkConverter`, and lets `EmphasisConverter` and `TableConverter` mutate the DOM in `preConvert()`.

In Rust we want:
- `#![forbid(unsafe_code)]`, zero `Rc<RefCell<...>>` reference cycles, and thread-safe `Send + Sync` `HtmlConverter` instances suitable for concurrent web servers.
- Exact parity with `league/html-to-markdown` `5.2.4` (`RawHtml`, `Backticks`, `LinkSyntax`, `NoBreakSpaces`, `PrecedingMarkdown`, `TableConverter`, `Element::getChildrenAsString()` C14N vs `getValue()`, and both `PreConverter` hooks).
- Clean composition for downstream custom converters (such as BookStack's `CustomDivConverter`, which extends `DivConverter` and must keep `Div` classification for `isKeptAsHtml` and `followsBlankLine`!).

## Decision

1. Parse HTML via `html5ever = "0.40"` (paired with a lightweight pre-parse structural check for HTML5-repaired malformed tables / `<pre>` leading newlines) into an index-addressed `ArenaDom` (`Vec<NodeData>` with stable `NodeId` handles) built per `convert()` call.
2. Keep `HtmlConverter` and `Environment` immutable and `Send + Sync`. Pass a mutable per-call `ConversionContext<'_>` into `Converter::convert` and `Converter::pre_convert` to hold:
   - traversal state (`is_after_raw_html`, `is_inside_clean_table`, `is_inside_inline_markdown`, internal flags `FLATTENS_TABLE_CELLS` / `KEEPS_ALL_CODE_AS_HTML`);
   - table scratch state (pending caption & first-row column alignments per active table);
   - list-item alternation state (`list_item_style_alternate` toggle within a single conversion; reset per call for deterministic concurrent execution);
   - live sibling-position cache invalidated whenever pre-conversion mutates children.
3. Add `fn kind(&self) -> ConverterKind` (`Standard`, `Default`, `Div`, `Link`) on `Converter` so wrapper converters delegating to `DivConverter`, `LinkConverter`, or `DefaultConverter` preserve upstream's `instanceof` classification cleanly.
4. Make `Converter::convert` and `Converter::pre_convert` return `Result<..., HtmlToMarkdownError>` so converter errors abort cleanly without leaving poisoned state on `HtmlConverter`.
5. Expose explicit `ElementMut<'_>` handle operations (snapshot children, reparent, move children in order, detach, replace text) to support both `EmphasisConverter` and `TableConverter` pre-converters without borrow-checker conflicts.

## Consequences

- `HtmlConverter` is `Send + Sync` and safe to share in `Arc<HtmlConverter>` across async workers.
- Failed conversions never poison subsequent calls.
- All 17 built-in converters and all 5 BookStack custom converters work cleanly without workarounds.
- The single intentional difference in cross-call `list_item_style_alternate` persistence is explicitly documented and tested against the PHP oracle.
