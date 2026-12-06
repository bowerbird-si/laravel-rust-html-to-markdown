//! Public API contracts that are specific to Rust, or are not representable in JSON fixtures.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

use laravel_rust_html_to_markdown_core::{
    Configuration, ConversionContext, Converter, Element, ElementMut, HtmlConverter, HtmlToMarkdownError,
    converters::TableConverter,
};

#[test]
fn shared_converter_is_send_sync_and_resets_after_calls() -> Result<(), HtmlToMarkdownError> {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<HtmlConverter>();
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
            assert_eq!(
                job.join()
                    .map_err(|_| HtmlToMarkdownError::Converter("thread failed".into()))??,
                "- A"
            );
        }
        Ok(())
    })
}

#[test]
fn limits_and_reuse() -> Result<(), HtmlToMarkdownError> {
    let mut converter = HtmlConverter::new();
    let config = converter.environment_mut().config_mut();
    config.max_input_bytes = Some(8);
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
    assert_eq!(converter.convert("<p>Oak</p>")?, "Oak");
    Ok(())
}

#[test]
fn custom_preconverter_changes_the_snapshot() -> Result<(), HtmlToMarkdownError> {
    struct Custom;
    impl Converter for Custom {
        fn supported_tags(&self) -> &[&str] {
            &["aside"]
        }
        fn pre_convert(
            &self,
            element: &mut ElementMut<'_>,
            ctx: &mut ConversionContext<'_>,
        ) -> Result<(), HtmlToMarkdownError> {
            for id in element.snapshot_children() {
                if element.get(id).is_some_and(|e| e.tag_name() == "span") {
                    element.detach(id);
                }
            }
            if ctx.config().get_option("custom-key").is_none() {
                return Err(HtmlToMarkdownError::Converter("pre-convert".into()));
            }
            Ok(())
        }
        fn convert(
            &self,
            e: &Element<'_>,
            _: &mut ConversionContext<'_>,
        ) -> Result<String, HtmlToMarkdownError> {
            Ok(e.value())
        }
    }
    let mut converter = HtmlConverter::new();
    converter.environment_mut().add_converter(Custom);
    assert_eq!(
        converter.convert("<aside>Oak<span>Ash</span></aside>"),
        Err(HtmlToMarkdownError::Converter("pre-convert".into()))
    );
    assert_eq!(
        converter
            .set_options([("custom-key".into(), true.into())].into_iter().collect())
            .convert("<aside>Oak<span>Ash</span></aside>")?,
        "Oak"
    );
    Ok(())
}

#[test]
fn malformed_table_source_disables_code_markdown() -> Result<(), HtmlToMarkdownError> {
    let mut converter = HtmlConverter::new();
    converter.environment_mut().add_converter(TableConverter);
    for source in [
        "<table><tr><td><table><tr><td>x</td></tr></table></td></tr></table>",
        "<table><div>x</div><tr><td>y</td></tr></table>",
        "<table><col><tr><td>y</td></tr></table>",
        "<tbody><tr><td>z</td></tr></tbody>",
    ] {
        let result = converter.convert(&format!("<p><code>x()</code></p>{source}"))?;
        assert!(
            result.starts_with("<code>x&#40;&#41;</code>"),
            "{source}: {result}"
        );
    }
    let valid_colgroup =
        "<p><code>x()</code></p><table><colgroup><col></colgroup><tr><td>y</td></tr></table>";
    assert!(converter.convert(valid_colgroup)?.starts_with("`x()`"));
    let input = r#"<p><code>x()</code></p><!-- <td>not a tag</td> --><script>const text = "<tr>";</script>"#;
    assert!(converter.convert(input)?.starts_with("`x()`"));
    Ok(())
}

#[test]
fn configuration_has_all_defaults() {
    let config = Configuration::default();
    assert_eq!(config.options().len(), 13);
    assert!(config.get_option("list_item_style_alternate").is_none());
    assert_eq!(config.max_depth, 512);
    assert_eq!(config.max_input_bytes, None);
}

#[test]
fn shallow_repeated_root_attributes_merge_without_quadratic_scan() -> Result<(), HtmlToMarkdownError> {
    let mut html = String::from("<!DOCTYPE html>");
    for i in 0..2000 {
        html.push_str(&format!("<html a{i}=\"v{i}\" dup=\"first\">"));
    }
    html.push_str("<p>Oak</p></html>");
    let doc = laravel_rust_html_to_markdown_core::Document::parse(&html)?;
    let root_html = std::iter::successors(Some(doc.root()), Element::next)
        .find(|e| e.tag_name() == "html")
        .ok_or(HtmlToMarkdownError::InvalidHtml)?;
    assert_eq!(root_html.attribute("a0"), Some("v0"));
    assert_eq!(root_html.attribute("a1999"), Some("v1999"));
    assert_eq!(root_html.attribute("dup"), Some("first"));
    let attrs: Vec<_> = root_html.attributes().collect();
    assert_eq!(attrs.len(), 2001);
    assert_eq!(attrs[0], ("a0", "v0"));
    assert_eq!(attrs[1], ("dup", "first"));
    assert_eq!(attrs[2000], ("a1999", "v1999"));
    Ok(())
}
