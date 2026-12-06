# Migrating from PHP

Replace League's PHP entry point with the Rust converter and check the differences that matter for your documents and custom extensions.

```php
$converter = new League\HTMLToMarkdown\HtmlConverter(['header_style' => 'atx']);
echo $converter->convert('<h1>Notes</h1>');
```

```rust
use laravel_rust_html_to_markdown::HtmlConverter;

let converter = HtmlConverter::with_options([("header_style".into(), "atx".into())].into_iter().collect());
assert_eq!(converter.convert("<h1>Notes</h1>")?, "# Notes");
# Ok::<(), laravel_rust_html_to_markdown::HtmlToMarkdownError>(())
```

| PHP | Rust |
| --- | --- |
| `new HtmlConverter()` | `HtmlConverter::new()` |
| `new HtmlConverter($options)` | `HtmlConverter::with_options(options)` |
| `new HtmlConverter($environment)` | `HtmlConverter::with_environment(environment)` |
| `convert($html)` or invocation | `convert(html)`, returning `Result<String, HtmlToMarkdownError>` |
| `setOptions($options)` | `set_options(options)` |
| `getEnvironment()->addConverter(...)` | `environment_mut().add_converter(...)` |
| `ConfigurationAwareInterface` | Read shared options with `ConversionContext::config()` |
| `PreConverterInterface` | Implement `Converter::pre_convert` and edit the arena using `ElementMut` |
| `getValue()` and `getChildrenAsString()` | `value()` and `children_as_string()`. The latter serializes the whole node. |

The last registration wins for each tag. When wrapping a default, div, or link converter, return
its `ConverterKind` from your wrapper. The engine uses that classification to decide when raw
HTML prevents Markdown syntax from being recognized.

## Options

| Option | Default | Effect |
| --- | --- | --- |
| `header_style` | `setext` | Use `atx` to prefix all headings with hash characters. |
| `suppress_errors` | `true` | Accepted for compatibility. Rust does not change libxml state. |
| `strip_tags` | `false` | Remove markup from unsupported elements while keeping descendants. |
| `strip_placeholder_links` | `false` | Omit the anchor markup when there is no usable destination. |
| `bold_style`, `italic_style` | `**`, `*` | Set emphasis delimiters. |
| `remove_nodes` | empty | Remove subtrees for space-separated tag names. |
| `hard_break` | `false` | Use a bare newline for `br` when enabled. |
| `list_item_style` | `-` | Set the unordered list marker. |
| `list_item_style_alternate` | empty | Alternate markers across lists in one document. |
| `preserve_comments` | `false` | Use `true` or an array of trimmed comment bodies. |
| `use_autolinks` | `true` | Prefer CommonMark autolinks for matching URLs. |
| `table_pipe_escape` | `\\|` | Set the table cell pipe escape. |
| `table_caption_side` | `top` | Use `bottom` or `null` to move or suppress the caption. |

## Differences from PHP

- Repeated calls on the same converter do not carry the alternate list marker forward.
- Parsing uses HTML5 rather than libxml. The [coverage matrix](../parity.toml) lists the parser-sensitive cases.
- There is no standalone CLI. Use the library from your own command or application.
- Rust adds input-size and nesting limits. See [Security](security.md#limits).
