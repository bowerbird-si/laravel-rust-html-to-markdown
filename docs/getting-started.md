# Getting started

Install the crate, convert a short article, then register a shared converter if your code runs inside a Laravel for Rust application.

Use the Rust version in the [compatibility table](../README.md#compatibility).

```shellscript
cargo add laravel-rust-html-to-markdown --git https://github.com/bowerbird-si/laravel-rust-html-to-markdown
```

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
The same instance serves subsequent calls. It does not retain per-document table or list state.

## Convert a table without Laravel

Register `TableConverter` before converting. Leave it out to keep tables as HTML.

```rust
use laravel_rust_html_to_markdown::{HtmlConverter, converters::TableConverter};

let mut converter = HtmlConverter::new();
converter.environment_mut().add_converter(TableConverter);
let table = converter.convert("<table><tr><th>Page</th></tr><tr><td>Oak</td></tr></table>")?;
assert_eq!(table, "| Page |\n|---|\n| Oak |");
# Ok::<(), laravel_rust_html_to_markdown::HtmlToMarkdownError>(())
```

## Next

See the [migration guide](migrating-from-php.md) for configuration and converter API mappings.
Read [Security](security.md) before rendering Markdown produced from user-supplied HTML.
