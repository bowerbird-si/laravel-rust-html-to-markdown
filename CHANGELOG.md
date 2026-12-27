# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.5.0] - 2026-12-27

Requires `laravel-rust` 0.7 (was 0.5).

### Changed

- **Breaking:** requires `laravel-rust` 0.7 (was 0.5).

### Migration from 0.4
Update both dependencies if you use the Laravel adapter.
Before:

```toml
[dependencies]
laravel-rust = "0.5"
laravel-rust-html-to-markdown = "0.4"
```

After:

```toml
[dependencies]
laravel-rust = "0.7"
laravel-rust-html-to-markdown = "0.5"
```

If you use only `laravel-rust-html-to-markdown-core`, update it to `"0.5"`. The core crate remains independent of Laravel.

## [0.4.0] - 2026-12-23

Requires `laravel-rust` 0.5 (was 0.4).

### Changed

- **Breaking:** requires `laravel-rust` 0.5 (was 0.4).

### Added

- A Discord community badge, a "Questions and help" contact in the issue chooser and `SUPPORT.md`.

### Fixed

- The install commands and requirement lines in the README and the guides name the current versions.

### Migration from 0.3

Update both dependencies if you use the Laravel adapter.

Before:

```toml
[dependencies]
laravel-rust = "0.4"
laravel-rust-html-to-markdown = "0.3"
```

After:

```toml
[dependencies]
laravel-rust = "0.5"
laravel-rust-html-to-markdown = "0.4"
```

If you use only `laravel-rust-html-to-markdown-core`, update it to `"0.4"`. The core crate remains independent of Laravel.

## [0.3.0] - 2026-12-17

Requires `laravel-rust` 0.4 (was 0.3).

### Changed

- **Breaking:** requires `laravel-rust` 0.4 (was 0.3).

### Migration from 0.2

Update both dependencies if you use the Laravel adapter.

Before:

```toml
[dependencies]
laravel-rust = "0.3"
laravel-rust-html-to-markdown = "0.2"
```

After:

```toml
[dependencies]
laravel-rust = "0.4"
laravel-rust-html-to-markdown = "0.3"
```

If you use only `laravel-rust-html-to-markdown-core`, update it to `"0.3"`. The core crate remains independent of Laravel.

## [0.2.0] - 2026-12-11

Requires `laravel-rust` 0.3 (was 0.2).

### Changed

- **Breaking:** requires `laravel-rust` 0.3 (was 0.2).

### Migration from 0.1

Update both dependencies in `Cargo.toml`.

Before

```toml
[dependencies]
laravel-rust = "0.2"
laravel-rust-html-to-markdown = "0.1"
```

After

```toml
[dependencies]
laravel-rust = "0.3"
laravel-rust-html-to-markdown = "0.2"
```

If you use the standalone `laravel-rust-html-to-markdown-core` crate, bump it to 0.2. It still does not require the framework.

## [0.1.0] - 2026-12-06

### Added

- Core `laravel-rust-html-to-markdown-core` crate porting `league/html-to-markdown` `5.2.4` with all 17 built-in converters (`DefaultConverter`, `BlockquoteConverter`, `CodeConverter`, `CommentConverter`, `DivConverter`, `EmphasisConverter`, `HardBreakConverter`, `HeaderConverter`, `HorizontalRuleConverter`, `ImageConverter`, `LinkConverter`, `ListBlockConverter`, `ListItemConverter`, `ParagraphConverter`, `PreformattedConverter`, `TextConverter`, and opt-in `TableConverter`).
- Extensible `Converter` trait with `ConverterKind` classification inheritance, fallible conversion, `Element` / `ElementMut` pre-conversion hooks, and BookStack custom converter compatibility.
- Full `Configuration` options, `RawHtml`, `Backticks`, `LinkSyntax`, `NoBreakSpaces`, `PrecedingMarkdown`, and `sanitize()` parity verified against pinned PHP 8.4 fixtures.
- `laravel-rust-html-to-markdown` facade crate with `HtmlToMarkdownServiceProvider` for Laravel for Rust.
- Input byte and nesting depth limits, incremental reclamation of detached conversion buffers, and a `cargo-fuzz` target (`fuzz/fuzz_targets/convert_html.rs`) with seed corpus.
- Documented intentional differences from PHP (`list_item_style_alternate` per-call reset for thread-safe `&self` conversion, HTML5 parser behavior without global `libxml` warning state, and deferred standalone CLI).
