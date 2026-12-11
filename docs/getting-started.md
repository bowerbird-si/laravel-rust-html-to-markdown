# Getting started

Install the crate, convert a short article, then register a shared converter if your code runs inside a Laravel for Rust application.

The adapter requires Laravel for Rust 0.3. Check the supported Rust version in the [compatibility table](https://github.com/bowerbird-si/laravel-rust-html-to-markdown#compatibility).

```sh
cargo add laravel-rust-html-to-markdown@0.2
```

For standalone Rust code without Laravel for Rust, depend on the framework-free core crate instead:

```sh
cargo add laravel-rust-html-to-markdown-core@0.2
```

`laravel-rust-html-to-markdown` re-exports everything from `laravel-rust-html-to-markdown-core`.

```rust
use laravel_rust_html_to_markdown::{HtmlConverter, HtmlToMarkdownError};

fn main() -> Result<(), HtmlToMarkdownError> {
    let html = "<h1>Field notes</h1><p>Bring a <strong>pencil</strong>.</p>";
    let markdown = HtmlConverter::new().convert(html)?;
    println!("{markdown}");
    Ok(())
}
```

The first line becomes a setext heading. The second paragraph reads `Bring a **pencil**.`.

## Configure options and limits

Use `Configuration` for typed options and explicit input bounds, then pass it to `Environment::create_default`:

```rust
use laravel_rust_html_to_markdown::{Configuration, Environment, HeaderStyle, HtmlConverter};

let mut config = Configuration::default();
config.set_header_style(HeaderStyle::Atx);
config.max_input_bytes = Some(256 * 1024);
config.max_depth = 256;

let converter = HtmlConverter::with_environment(Environment::create_default(config));
let markdown = converter.convert("<h1>Field notes</h1>")?;
assert_eq!(markdown, "# Field notes");
```

## Register the Laravel service

Register the service provider in your application builder. Set the typed `html-to-markdown` section in your application's configuration.

```rust
use laravel::Application;
use laravel_rust_html_to_markdown::{
    HeaderStyle, HtmlToMarkdownConfig, HtmlToMarkdownServiceProvider,
};

let app = Application::configure()
    .with_providers(|providers| {
        providers.add(HtmlToMarkdownServiceProvider);
    })
    .with_config(|config, _| {
        let section = config.section_mut::<HtmlToMarkdownConfig>();
        section.options.set_header_style(HeaderStyle::Atx);
        section.tables = true;
    })
    .create();
```

Resolve `HtmlConverter` from the application with `app.resolve::<HtmlConverter>().await`.
The same instance serves subsequent calls. It is `Send + Sync` and does not retain per-document table or list state.

## Convert a table without Laravel

Register `TableConverter` before converting. Leave it out to keep tables as HTML.

```rust
use laravel_rust_html_to_markdown::{HtmlConverter, converters::TableConverter};

let mut converter = HtmlConverter::new();
converter.environment_mut().add_converter(TableConverter);
let table = converter.convert("<table><tr><th>Page</th></tr><tr><td>Oak</td></tr></table>")?;
assert_eq!(table, "| Page |\n|---|\n| Oak |");
```

## Next steps

- [Cookbook](cookbook.md) — tested recipes for Laravel singletons, limits, concurrency, and custom converters.
- [Migrating from PHP](migrating-from-php.md) — `league/html-to-markdown` API, option, and converter mappings.
- [Security](security.md) — raw HTML trust boundaries and input/depth limits before rendering user-supplied Markdown.
- [Troubleshooting](troubleshooting.md) — `HtmlToMarkdownError` variants, opt-in tables, and parser differences.
