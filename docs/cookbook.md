# Cookbook

Test-backed recipes for converting articles, sharing a Laravel singleton with tables, enforcing input limits, and writing custom element converters.

Every recipe below follows the compiled tests in [`examples/quickstart.rs`](https://github.com/bowerbird-si/laravel-rust-html-to-markdown/blob/main/crates/laravel-rust-html-to-markdown/examples/quickstart.rs), [`tests/service.rs`](https://github.com/bowerbird-si/laravel-rust-html-to-markdown/blob/main/crates/laravel-rust-html-to-markdown/tests/service.rs), and [`crates/core/tests/contracts.rs`](https://github.com/bowerbird-si/laravel-rust-html-to-markdown/blob/main/crates/core/tests/contracts.rs).

## Convert an article with League defaults {#article-defaults}

Construct an `HtmlConverter` and pass a UTF-8 HTML fragment. Setext headings and `**` / `*` emphasis match `league/html-to-markdown` out of the box:

```rust
use laravel_rust_html_to_markdown::{HtmlConverter, HtmlToMarkdownError};

fn main() -> Result<(), HtmlToMarkdownError> {
    let html = "<h1>Field notes</h1><p>Bring a <strong>pencil</strong>.</p>";
    let markdown = HtmlConverter::new().convert(html)?;
    assert_eq!(markdown, "Field notes\n===========\n\nBring a **pencil**.");
    Ok(())
}
```

## Share a Laravel service with ATX headings and tables {#laravel-service}

Register `HtmlToMarkdownServiceProvider`, configure `HtmlToMarkdownConfig` once at boot, and resolve the same `HtmlConverter` singleton in handlers or jobs:

```rust
use laravel::Application;
use laravel_rust_html_to_markdown::{
    HeaderStyle, HtmlConverter, HtmlToMarkdownConfig, HtmlToMarkdownError,
    HtmlToMarkdownServiceProvider,
};

async fn convert_in_laravel() -> Result<String, HtmlToMarkdownError> {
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

    let service = app.resolve::<HtmlConverter>().await;
    let markdown = service.convert("<h1>Oak</h1><table><tr><th>Age</th></tr></table>")?;
    assert_eq!(markdown, "# Oak\n\n| Age |\n|---|");
    Ok(markdown)
}
```

## Share one converter safely across threads {#concurrent-threads}

`HtmlConverter` is `Send + Sync` and resets per-document state (such as `list_item_style_alternate`) on every call, so concurrent requests always produce identical output for identical input:

```rust
use laravel_rust_html_to_markdown::{HtmlConverter, HtmlToMarkdownError};

fn convert_in_parallel() -> Result<(), HtmlToMarkdownError> {
    let converter = HtmlConverter::with_options(
        [("list_item_style_alternate".into(), "*".into())]
            .into_iter()
            .collect(),
    );

    std::thread::scope(|scope| {
        let jobs: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| converter.convert("<ul><li>A</li></ul>")))
            .collect();

        for job in jobs {
            let markdown = job
                .join()
                .map_err(|_| HtmlToMarkdownError::Converter("thread failed".into()))??;
            assert_eq!(markdown, "- A");
        }
        Ok(())
    })
}
```

## Cap input bytes and nesting depth on untrusted HTML {#enforce-limits}

Set `max_input_bytes` (UTF-8 byte length) and `max_depth` on `Configuration` before converting untrusted documents. Limit errors leave the converter reusable for subsequent calls:

```rust
use laravel_rust_html_to_markdown::{HtmlConverter, HtmlToMarkdownError};

fn convert_with_bounds() -> Result<(), HtmlToMarkdownError> {
    let mut converter = HtmlConverter::new();
    let config = converter.environment_mut().config_mut();
    config.max_input_bytes = Some(8);

    // Five two-byte characters exceed the 8-byte UTF-8 limit.
    assert_eq!(
        converter.convert("ééééé"),
        Err(HtmlToMarkdownError::InputTooLarge { limit: 8, actual: 10 })
    );

    let config = converter.environment_mut().config_mut();
    config.max_input_bytes = None;
    config.max_depth = 8;

    let deep = format!("{}x{}", "<div>".repeat(1000), "</div>".repeat(1000));
    assert_eq!(
        converter.convert(&deep),
        Err(HtmlToMarkdownError::DepthLimit { limit: 8 })
    );

    // The converter remains valid after a limit error.
    assert_eq!(converter.convert("<p>Oak</p>")?, "Oak");
    Ok(())
}
```

## Write a custom converter with `pre_convert` DOM cleanup {#custom-converter}

Implement `Converter` to handle a custom element tag, detach unwanted descendants in `pre_convert` via `ElementMut`, and read options through `ConversionContext::config()`:

```rust
use laravel_rust_html_to_markdown::{
    ConversionContext, Converter, Element, ElementMut, HtmlConverter, HtmlToMarkdownError,
};

struct AsideConverter;

impl Converter for AsideConverter {
    fn supported_tags(&self) -> &[&str] {
        &["aside"]
    }

    fn pre_convert(
        &self,
        element: &mut ElementMut<'_>,
        ctx: &mut ConversionContext<'_>,
    ) -> Result<(), HtmlToMarkdownError> {
        for id in element.snapshot_children() {
            if element.get(id).is_some_and(|child| child.tag_name() == "span") {
                element.detach(id);
            }
        }
        if ctx.config().get_option("allow-aside").is_none() {
            return Err(HtmlToMarkdownError::Converter("aside disabled".into()));
        }
        Ok(())
    }

    fn convert(
        &self,
        element: &Element<'_>,
        _: &mut ConversionContext<'_>,
    ) -> Result<String, HtmlToMarkdownError> {
        Ok(element.value())
    }
}

fn convert_custom_aside() -> Result<(), HtmlToMarkdownError> {
    let mut converter = HtmlConverter::new();
    converter.environment_mut().add_converter(AsideConverter);

    assert_eq!(
        converter.convert("<aside>Oak<span>Ash</span></aside>"),
        Err(HtmlToMarkdownError::Converter("aside disabled".into()))
    );

    let markdown = converter
        .set_options([("allow-aside".into(), true.into())].into_iter().collect())
        .convert("<aside>Oak<span>Ash</span></aside>")?;
    assert_eq!(markdown, "Oak");
    Ok(())
}
```

## Next steps

- [Getting started](getting-started.md) — install the adapter or core crate and configure options.
- [Migrating from PHP](migrating-from-php.md) — full `league/html-to-markdown` API and option table.
- [Security](security.md) — raw HTML trust boundaries and sanitization guidance.
- [Troubleshooting](troubleshooting.md) — `HtmlToMarkdownError` variants and common conversion pitfalls.
