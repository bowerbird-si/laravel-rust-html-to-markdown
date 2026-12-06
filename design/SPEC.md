# `laravel-rust-html-to-markdown` specification

`laravel-rust-html-to-markdown` is a Rust port of [`league/html-to-markdown`](https://github.com/thephpleague/html-to-markdown) (`5.2.4`, commit `18ab72b9c26d25ad43107632e8448a63c67e7483`, MIT), providing HTML-to-Markdown conversion with an extensible element-converter architecture, full configuration parity, pathological-input protection, and Laravel for Rust integration.

## 1. Crate layout

| Crate | Path | Responsibility |
| --- | --- | --- |
| `laravel-rust-html-to-markdown-core` | `crates/core` | Framework-free `html5ever`-backed arena DOM, `Configuration`, `Environment`, `Element` / `ElementMut`, `Converter` trait, all 17 built-in converters, raw-HTML/backtick/link/table rules, and `HtmlConverter` |
| `laravel-rust-html-to-markdown` | `crates/laravel-rust-html-to-markdown` | Public facade crate re-exporting core plus `laravel` (`HtmlToMarkdownServiceProvider` and config loading; port-specific Laravel for Rust integration) |

Both crates enforce `#![forbid(unsafe_code)]`, `#![deny(missing_docs)]`, `clippy::unwrap_used = "deny"`, and `clippy::expect_used = "deny"`.

## 2. DOM and conversion model

The converter parses HTML using `html5ever` (`0.40`, MIT/Apache-2.0) into an arena-backed mutable DOM (`Document` + `NodeId` slots), mirroring `league/html-to-markdown`'s inside-out tree transformation without `unsafe` code or `Rc<RefCell<...>>` cycles:

1. Empty or whitespace-only input returns `Ok(String::new())`.
2. Misplaced top-level comments / processing instructions outside `<html>` are relocated to the beginning of `<body>` (matching `replaceMisplacedComments`). Comment-only or malformed inputs with no `<html>` root are checked against the pinned PHP 8.4 oracle (in PHP libxml, comment-only inputs can raise `InvalidArgumentException('Invalid HTML was provided')` when no `<html>` element is created; HTML5 tree construction always creates `<html>`, so our compatibility rule and any exact output difference are verified and documented against the pinned PHP 8.4 fixtures).
3. Pre-pass inspects table structure (`has_malformed_table`) before any DOM modification and sets internal conversion context flags (`FLATTENS_TABLE_CELLS` when `td` does not use `DefaultConverter`, and `KEEPS_ALL_CODE_AS_HTML` when `FLATTENS_TABLE_CELLS` is true and any table structure is malformed).
   - **HTML5 pre-parse inspection:** Because `html5ever` repairs HTML5 trees during parsing (discarding orphan `<td>`/`<th>`/`<tr>` cells outside `<table>`, foster-parenting misplaced table content, inserting implicit `<tbody>`, turning `<?...?>` processing instructions into bogus comments, and stripping a single leading newline inside `<pre>`), we pair `html5ever` parsing with a lightweight pre-parse token/HTML scanner (or exact documented divergence rules verified against the pinned PHP 8.4 oracle) so:
     - orphan table cells/tags (`<td>`/`<th>`/`<tr>`/`<caption>`/`<colgroup>`/`<thead>`/`<tbody>`/`<tfoot>`/`<col>` outside valid parents, nested tables, or misplaced table children) still trigger `has_malformed_table` reliably;
     - `<pre>` leading-newline handling matches PHP's `PreformattedConverter` (including two leading newlines);
     - processing instructions vs comments and misnested inline tags are verified directly against the pinned PHP 8.4 oracle, with any remaining HTML5 parser differences explicitly documented in `parity.toml` and `README.md`.
4. Inside-out traversal (`convert_children`):
   - Detached nodes (`!element.has_parent()`) are skipped immediately (for example after `EmphasisConverter::pre_convert` detaches a merged sibling).
   - Nodes inside `<pre>` or `<code>` skip conversion unless the node itself is `<code>` (and nested `<code>` inside `<code>` outside `<pre>` where Markdown might not be parsed also returns early).
   - `Converter::pre_convert` runs before inspecting child structure or visiting children.
   - Before visiting children, the converter classifies the node's registered converter using explicit `ConverterKind` metadata (`Default`, `Div`, `Link`, `Standard`) rather than concrete Rust type downcasting, so custom wrappers (such as BookStack's `CustomDivConverter`) inherit `Div` / `Link` / `Default` classification accurately.
   - Tracks `is_after_raw_html`, `is_inside_clean_table`, `is_inside_inline_markdown`, leading blank-line insertion (`get_leading_blank_line`), and container-escape boundaries (`is_outside_of_its_container`).
   - Invokes `Converter::convert` (or returns `Ok(String::new())` when the tag is in `remove_nodes`) and replaces the node with a `#text` node containing the returned Markdown. Errors returned by converters abort conversion cleanly without poisoning subsequent calls on the same `HtmlConverter`.
5. **Exact `sanitize()` sequence** (matching `HtmlConverter::sanitize`):
   1. Decode HTML entities once with `ENT_QUOTES` and UTF-8.
   2. Remove one leading anchored `<!DOCTYPE [^>]+>` declaration.
   3. Trim standard whitespace (`" \t\n\r\0\x0B"`) from both ends.
   4. In exact order `["<html>", "</html>", "<body>", "</body>", "<head>", "</head>", "&#xD;"]`: for opening tags (no `/`), strip once if at start; for closing tags (or `&#xD;` — wait: `&#xD;` contains no `/`, handled at start per PHP loop!), strip once if at the matching edge. Note that an attributed opening tag such as `<body class="x">` survives while its closing `</body>` is stripped.
   5. Final trim strips **only** `['\n', '\r', '\0', '\x0B']` (preserving significant leading/trailing spaces).

## 3. Configuration (`Configuration`)

Matches all 14 user-facing options and defaults in `League\HTMLToMarkdown\HtmlConverter` + `ListItemConverter`:

| Option | Rust type | Default | Behaviour |
| --- | --- | --- | --- |
| `header_style` | `HeaderStyle` | `Setext` | `Setext` (`===`/`---` for H1/H2, ATX for H3–H6) or `Atx` (`#`..`######`) |
| `suppress_errors` | `bool` | `true` | In PHP controls libxml warning visibility; accepted for API parity (`html5ever` never emits process-global warnings or mutates global state) |
| `strip_tags` | `bool` | `false` | Strip tags without Markdown equivalents while keeping their text content |
| `strip_placeholder_links` | `bool` | `false` | Strip `<a>` tags lacking an `href` attribute instead of preserving them as raw HTML |
| `bold_style` | `String` | `"**"` | Delimiter for `<strong>`/`<b>` (`"**"` or `"__"`) |
| `italic_style` | `String` | `"*"` | Delimiter for `<em>`/`<i>` (`"*"` or `"_"`) |
| `remove_nodes` | `String` | `""` | Space-separated list of tag names whose subtrees are removed completely |
| `hard_break` | `bool` | `false` | When `true`, `<br>` converts to `"\n"` instead of `"  \n"` |
| `list_item_style` | `String` | `"-"` | Bullet marker for unordered list items (`"-"`, `"*"`, `"+"`) |
| `list_item_style_alternate` | `String` | `""` | Optional alternating bullet marker toggled for `<ul>` items when non-empty |
| `preserve_comments` | `PreserveComments` | `PreserveComments::None` | `None` (`false`), `All` (`true`), or `Selected(Vec<String>)` (matching trimmed comment body) |
| `use_autolinks` | `bool` | `true` | Use `<url>` autolink syntax when decoded link text matches `href` (with `mailto:` exceptions), otherwise `[text](url)` |
| `table_pipe_escape` | `String` | `"\\|"` | Replacement string for `|` inside Markdown table cells (accounting for odd/even preceding backslashes) |
| `table_caption_side` | `Option<TableCaptionSide>` | `Some(Top)` | `Some(Top)`, `Some(Bottom)`, or `None` to suppress `<caption>` (including caption `"0"`) |

`Configuration` also supports arbitrary custom key/value options (`set_option`, `get_option`, `merge` recursive, `replace`), `HtmlConverter::set_options` (chainable), and coercion rules matching `Coerce::toString` (returning typed error on uncoercible values).

Additional safety bounds:
- `max_depth: usize` (default `512`): caps DOM recursion depth to prevent stack overflow.
- `max_input_bytes: Option<usize>`: optional input byte cap returning `HtmlToMarkdownError::InputTooLarge`.

### Converter state lifetime (concurrent Rust design)

- **Within a single `convert()` call** (`ConversionContext` passed alongside `Configuration` or stored in per-call state):
  - `TableConverter` tracks caption text and first-row column alignments (`td` and `th`) per table across its `caption`/`tr`/`th`/`td`/`table` callbacks, supporting multiple tables per document cleanly.
  - `ListItemConverter` alternates `list_item_style` / `list_item_style_alternate` across `<ul>` items within a conversion.
- **Across calls on the same `HtmlConverter`:** Because Rust `HtmlConverter::convert(&self, html)` is `Send + Sync` and deterministic per call, `ListItemConverter` alternation resets on each `convert()` call rather than carrying hidden cross-call mutable state (documented explicitly as a deliberate thread-safety divergence from PHP's stateful `ListItemConverter::$listItemStyle`; repeat-call fixtures document both PHP's stateful toggling and Rust's stateless determinism).

## 4. Built-in converters, `Element`, `ElementMut`, and extensibility

### All 17 built-in converters

| Converter | Supported tags | `ConverterKind` | Implements `pre_convert` | In `create_default` |
| --- | --- | --- | --- | --- |
| `DefaultConverter` | `_default` | `Default` | No | Yes (always fallback) |
| `BlockquoteConverter` | `blockquote` | `Standard` | No | Yes |
| `CodeConverter` | `code` | `Standard` | No | Yes |
| `CommentConverter` | `#comment` | `Standard` | No | Yes |
| `DivConverter` | `div` | `Div` | No | Yes |
| `EmphasisConverter` | `em`, `i`, `strong`, `b` | `Standard` | **Yes** | Yes |
| `HardBreakConverter` | `br` | `Standard` | No | Yes |
| `HeaderConverter` | `h1`..`h6` | `Standard` | No | Yes |
| `HorizontalRuleConverter` | `hr` | `Standard` | No | Yes |
| `ImageConverter` | `img` | `Standard` | No | Yes |
| `LinkConverter` | `a` | `Link` | No | Yes |
| `ListBlockConverter` | `ol`, `ul` | `Standard` | No | Yes |
| `ListItemConverter` | `li` | `Standard` | No | Yes |
| `ParagraphConverter` | `p` | `Standard` | No | Yes |
| `PreformattedConverter` | `pre` | `Standard` | No | Yes |
| `TextConverter` | `#text` | `Standard` | No | Yes |
| `TableConverter` | `table`, `tr`, `th`, `td`, `thead`, `tbody`, `tfoot`, `colgroup`, `col`, `caption` | `Standard` | **Yes** | **No** (opt-in) |

Last registration wins when multiple converters claim the same tag (`Environment::add_converter`).

### `Converter` trait and `ConverterKind`

```rust
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ConverterKind {
    #[default]
    Standard,
    Default,
    Div,
    Link,
}

pub trait Converter: Send + Sync {
    fn convert(
        &self,
        element: &Element<'_>,
        ctx: &mut ConversionContext<'_>,
    ) -> Result<String, HtmlToMarkdownError>;

    fn supported_tags(&self) -> &[&str];

    fn kind(&self) -> ConverterKind {
        ConverterKind::Standard
    }

    fn pre_convert(
        &self,
        _element: &mut ElementMut<'_>,
        _ctx: &mut ConversionContext<'_>,
    ) -> Result<(), HtmlToMarkdownError> {
        Ok(())
    }
}
```

### `Element<'_>` read contract

Matches `League\HTMLToMarkdown\ElementInterface`:
- `tag_name(&self) -> &str` (lowercase tag name, `"#text"`, `"#comment"`, `"#document"`, etc.)
- `attribute(&self, name: &str) -> Option<&str>` AND `attribute_or_empty(&self, name: &str) -> &str` (distinguishing missing attributes from empty string `""` as needed by `checked` vs `checked=""`!)
- `has_attributes(&self) -> bool`, `attributes(&self) -> impl Iterator<Item = (&str, &str)>`
- `value(&self) -> String` — equivalent to PHP DOM `nodeValue` (text concatenation including Markdown already substituted into converted children)
- `children_as_string(&self) -> String` — equivalent to PHP `DOMNode::C14N()` on the **whole current node** (canonical XML/HTML serialization: opening and closing tags including `<br></br>`, attributes sorted lexicographically by name, text and attribute values escaped, comments omitted). Distinct from `value()`!
- `parent(&self) -> Option<Element<'_>>` (preserving the `#document` parent of `<html>`), `has_parent(&self) -> bool`
- `children(&self) -> Vec<Element<'_>>`, `has_children(&self) -> bool`
- `next_sibling(&self) -> Option<Element<'_>>`, `previous_sibling(&self) -> Option<Element<'_>>` (matching PHP's creation-time captured previous sibling semantics when needed, while `PrecedingMarkdown` reads **live** current converted sibling values!)
- `next(&self) -> Option<Element<'_>>` (document-order next node matching `Element::getNext()`)
- `is_text(&self) -> bool`, `is_block(&self) -> bool`, `is_whitespace(&self) -> bool`
- `is_descendant_of(&self, tags: &[&str]) -> bool` (strictly ancestors only, never matching self)
- `sibling_position(&self) -> usize` (1-based position among non-whitespace siblings, `0` when detached / no parent, recalculated dynamically after earlier nodes become empty or are detached, matching `ElementTest::testSiblingPositionIgnoresWhitespaceInAnyOrderOfAsking`)
- `equals(&self, other: &Element<'_>) -> bool` (concrete `NodeId` identity)
- `list_item_level(&self) -> usize`

### `ElementMut<'_>` pre-converter contract

Supports both built-in pre-converters cleanly with stable `NodeId` handles:
- `EmphasisConverter::pre_convert`: inspect adjacent `i`/`em` or `b`/`strong` siblings, handle `remove_nodes` interaction (reparenting/detaching removed siblings cleanly), move surviving siblings' children in order into the target element, and detach merged sibling parents so later traversal skips detached handles.
- `TableConverter::pre_convert`: on all table tags except `th`, `td`, and `caption`, replace each direct `#text` child with an empty text node (removing stray whitespace/text between rows).
- Operations on `ElementMut<'_>`: `node_id()`, `as_element()`, `snapshot_children() -> Vec<NodeId>`, `next_sibling_id()`, `reparent_children_from(source: NodeId)`, `reparent_node_into(node: NodeId, new_parent: NodeId)`, `detach(node: NodeId)`, `replace_text(node: NodeId, text: &str)`.

### Raw HTML, backticks, links, whitespace, and tables acceptance criteria

- **Raw HTML (`RawHtml`)**: encoded outer attributes around converted children; raw-code ASCII punctuation entity encoding; inline vs preformatted newlines; raw-code override inside raw HTML / malformed tables even when a custom `code` converter is registered; `RawHtml::from_element` canonical tag/attribute preservation.
- **Backticks (`Backticks`)**: inline code spans pick the **shortest absent** backtick-run length with conditional space padding; fenced code blocks pick `max(3, longest_run + 1)` and fall back to raw HTML when unfenceable; code language info strings reject characters that could break out of the fence line.
- **Preceding Markdown (`PrecedingMarkdown`)**: scans across sibling and ancestor boundaries for odd trailing backslash runs and applies the exact **100-sibling cutoff** for blank-line and content lookups.
- **Links & Images (`LinkSyntax`)**: balanced parentheses in URLs through depth 3 and percent-encoding beyond depth 3; decoded URL comparison for autolinks; `mailto:` autolink exceptions; `href="0"`; titled images with empty destination.
- **Whitespace (`NoBreakSpaces`)**: preserves all three no-break spaces (`U+00A0`, `U+2007`, `U+202F`) distinctly across text collapsing, emphasis edge trimming, table cell trimming, and leading caption whitespace; `<br>` inside setext headings, list markers, and headings inside blockquotes.
- **Tables (`TableConverter`)**: first-row alignment derived from both `td` and `th`, caption `"0"` at `top` / `bottom` / `None`, multiple tables per document, cell newline flattening, and odd/even backslash runs before `|` with custom `table_pipe_escape`.
- **BookStack's 5 custom converters verified end-to-end**: `CheckboxConverter` (`<input type="checkbox" checked="checked">` -> `" [x] "` vs `checked=""` -> `" [ ] "`), `CustomDivConverter` (delegating to `DivConverter` with `ConverterKind::Div` preserved!), `CustomImageConverter` (checking parent `drawio-diagram` attr, delegating to `ImageConverter`), `CustomParagraphConverter` (keeping `.callout` paragraphs as raw HTML, delegating to `ParagraphConverter`), and `SpacedTagFallbackConverter` (`summary`, `iframe` using `children_as_string()` decoded once + `"\n\n"`), registered in BookStack's exact order with BookStack's `<pre>` preprocessing!

## 5. Intentional divergences from PHP

1. **Thread-safe `&self` conversion & `list_item_style_alternate` lifetime**: `HtmlConverter` is `Send + Sync`; per-conversion state resets between `convert()` calls rather than mutating converter-level fields across calls.
2. **HTML5 parser (`html5ever`) vs PHP `DOMDocument` (`libxml`)**: `suppress_errors` never mutates process-global state; any HTML5 tree-repair differences remaining after compatibility guards are explicitly tested and documented against the pinned PHP 8.4 oracle.
3. **Standalone CLI (`bin/html-to-markdown`)**: Deferred (`diverged` in `parity.toml`); this crate is library-first for Laravel for Rust and Rust applications.

## 6. Conformance oracle (planned)

`conformance/php/` will pin `league/html-to-markdown` `5.2.4` in the pinned FrankenPHP 8.4 Docker image (`parity.toml`) and generate deterministic JSON fixtures covering every ability in `parity.toml`, including upstream's 9-case pathological test suite and BookStack's 5-converter integration suite.
