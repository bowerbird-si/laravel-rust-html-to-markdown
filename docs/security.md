# Security

HTML to Markdown conversion preserves raw HTML by default. Treat the result as untrusted whenever the source HTML is untrusted.

The converter is not an HTML sanitizer. Setting `strip_tags` or `remove_nodes` changes the output
but does not make it safe to render. Use a Markdown renderer that disables raw HTML and restricts
link destinations, or sanitize the rendered HTML before serving it. Apply your own URL policy to
links and images. Custom converters can produce raw HTML and are part of your application's trust
boundary.

## Limits

Conversion accepts UTF-8 strings. Set `Configuration::max_input_bytes` to cap the accepted size
for your application. If unset, there is no built-in byte cap. The default `max_depth` of 512
bounds nesting in the parsed tree. A limit breach returns `InputTooLarge` or `DepthLimit`.
Set separate request-body and output limits when converting user-supplied documents.

Report security problems using the [security policy](https://github.com/bowerbird-si/laravel-rust-html-to-markdown/blob/main/SECURITY.md).

## Next steps

- [Getting started](getting-started.md) — configure `max_input_bytes`, `max_depth`, and the Laravel service provider.
- [Troubleshooting](troubleshooting.md) — `InputTooLarge`, `DepthLimit`, and raw HTML output pitfalls.
- [Migrating from PHP](migrating-from-php.md) — options and differences from `league/html-to-markdown`.
