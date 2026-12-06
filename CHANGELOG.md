# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.1.0] - 2026-12-06

### Added

- Core `laravel-rust-html-to-markdown-core` crate porting `league/html-to-markdown` `5.2.4` with all 17 built-in converters (`DefaultConverter`, `BlockquoteConverter`, `CodeConverter`, `CommentConverter`, `DivConverter`, `EmphasisConverter`, `HardBreakConverter`, `HeaderConverter`, `HorizontalRuleConverter`, `ImageConverter`, `LinkConverter`, `ListBlockConverter`, `ListItemConverter`, `ParagraphConverter`, `PreformattedConverter`, `TextConverter`, and opt-in `TableConverter`).
- Extensible `Converter` trait with `ConverterKind` classification inheritance, fallible conversion, `Element` / `ElementMut` pre-conversion hooks, and BookStack custom converter compatibility.
- Full `Configuration` options, `RawHtml`, `Backticks`, `LinkSyntax`, `NoBreakSpaces`, `PrecedingMarkdown`, and `sanitize()` parity verified against pinned PHP 8.4 fixtures.
- `laravel-rust-html-to-markdown` facade crate with `HtmlToMarkdownServiceProvider` for Laravel for Rust.
- Input byte and nesting depth limits, incremental reclamation of detached conversion buffers, and a `cargo-fuzz` target (`fuzz/fuzz_targets/convert_html.rs`) with seed corpus.
- Documented intentional differences from PHP (`list_item_style_alternate` per-call reset for thread-safe `&self` conversion, HTML5 parser behavior without global `libxml` warning state, and deferred standalone CLI).
