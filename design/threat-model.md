# Threat model

`laravel-rust-html-to-markdown` (`security_sensitive = true`) parses untrusted HTML into an arena DOM and emits Markdown (potentially containing preserved raw HTML segments). Because converted Markdown is commonly fed back into a Markdown renderer or stored in editors, both parser DoS resilience and raw-HTML / delimiter escape integrity are security-critical.

## 1. Assets and security goals

- **Availability (CPU / stack / memory DoS):** Adversarial or pathological HTML (deeply nested tags, thousands of siblings, malformed nested tables, huge backtick sequences, or multi-megabyte inputs) must not panic, overflow the thread stack, or trigger quadratic (`O(n^2)`) CPU blowups.
- **Output boundary integrity (XSS / injection breakout prevention):**
  - Inline code spans (`<code>`) and fenced code blocks (`<pre>`) must never break out of Markdown delimiters into raw HTML or executable constructs (matching `league/html-to-markdown` `5.2.x` security hardening for code inside raw HTML blocks, malformed tables, and backtick fencing).
  - Preserved HTML attributes and raw HTML fallbacks must keep attribute values properly escaped and never decode attacker-controlled entities into unescaped tag/attribute delimiters.
  - Comments that browsers would terminate early (`--!>`, nested `<!--`, or `-->` inside comment body) must never be preserved unsafely when `preserve_comments` is enabled.
  - `remove_nodes` (e.g., `script style`) must remove matching subtrees completely without leaving residual executable content or confusing `is_after_raw_html` tracking.

## 2. Trust boundaries and entry points

1. **Untrusted HTML strings** passed to `HtmlConverter::convert`.
2. **Configuration options** (`remove_nodes`, `strip_tags`, `preserve_comments`, `max_depth`, `max_input_bytes`).
3. **Custom `Converter` implementations** registered by host applications on `Environment`.

## 3. Threats and mitigations

### T1. Stack overflow and quadratic blowup on pathological HTML

- **Risk:** Thousands of nested `<div>` / `<blockquote>` / `<ul><li>` elements can overflow the stack during recursive DOM conversion; naïve sibling-position or XPath-style malformed-table checks can become quadratic (`O(n^2)`) on wide documents or deep tables.
- **Mitigation:**
  - `html5ever` parses iteratively; arena DOM cleanup is flat (`Vec` drop, no recursive `Drop` stack overflow!).
  - Recursive conversion checks an explicit `max_depth` limit (default `512`) and returns `Err(HtmlToMarkdownError::NestingLimitExceeded)` (or safe truncation per spec) rather than overflowing the stack.
  - Optional `max_input_bytes` cap returns `Err(HtmlToMarkdownError::InputTooLarge)`.
  - Sibling positions are computed once per parent in `O(children)` and cached; malformed-table detection runs in a single linear `O(nodes)` pass over the arena.
  - Dedicated `fuzz/` target (`cargo-fuzz` / libFuzzer) fuzzes `HtmlConverter::convert` across default, `TableConverter`, `strip_tags`, `remove_nodes = "script style"`, and `preserve_comments` configurations.

### T2. Markdown/raw-HTML breakout (code spans, links, comments, attributes)

- **Risk:** Crafted HTML such as `<div><code>` after raw HTML, `<a>` with newlines/quotes in `href`/`title`, `<pre><code class="language-foo\n<script>">`, or malformed comments could break out of Markdown syntax so downstream Markdown parsers execute injected HTML.
- **Mitigation:**
  - Faithfully port `league/html-to-markdown` `5.2.4`'s `RawHtml`, `Backticks`, `LinkSyntax`, and `PrecedingMarkdown` invariants:
    - Code inside raw HTML blocks or malformed tables stays safely HTML-encoded (`RawHtml::from_code`).
    - Backtick fence/span lengths always exceed the longest contiguous backtick run in content; un-fenceable `<pre>` blocks fall back to encoded raw HTML.
    - Code block info-string languages reject characters that could terminate the fence line or inject new lines.
    - Link/image destinations and titles are escaped/delimited so attributes stay inside Markdown syntax.
    - Comments that browsers would close prematurely are dropped even when `preserve_comments` is enabled.
    - Raw HTML fallback serialization preserves attribute encoding (`RawHtml::from_element`) and strips unreadable/invalid attributes.

### T3. Unsafe residual raw HTML in Markdown output

- **Risk:** By design (`strip_tags = false`), unknown HTML tags pass through as raw HTML in the produced Markdown. If rendered directly by a Markdown renderer with `html_input = Allow`, unsafe tags (e.g., `<script>`, `<svg onload=...>`) could execute.
- **Mitigation:**
  - Support `remove_nodes` (e.g., `"script style iframe"`) and `strip_tags = true`.
  - Document clearly in README and docs that `laravel-rust-html-to-markdown` is a **converter, not an HTML sanitizer**: applications rendering converted Markdown back to HTML must either sanitize the input/output with `laravel-rust-purifier` or render Markdown with `html_input = Strip`/`Escape`.

## 4. Residual risks

- Custom `Converter` implementations registered by the host application are trusted code; if a custom converter emits raw HTML (e.g., BookStack's `CustomDivConverter` or `CustomParagraphConverter`), it is responsible for escaping interpolated attribute values.
