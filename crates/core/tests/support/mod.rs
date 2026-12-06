use laravel_rust_html_to_markdown_core::{
    Configuration, ConversionContext, Converter, ConverterKind, Element, Environment, HeaderStyle,
    HtmlConverter, HtmlToMarkdownError, converters::*, decode_entities,
};

pub(super) fn bookstack(html: &str) -> Result<String> {
    let mut config = Configuration::default();
    config
        .set_header_style(HeaderStyle::Atx)
        .set_option("use_autolinks", false);
    let mut env = Environment::new(config);
    env.add_converter(BlockquoteConverter)
        .add_converter(CodeConverter)
        .add_converter(CommentConverter)
        .add_converter(CustomDiv)
        .add_converter(EmphasisConverter)
        .add_converter(HardBreakConverter)
        .add_converter(HeaderConverter)
        .add_converter(HorizontalRuleConverter)
        .add_converter(CustomImage)
        .add_converter(LinkConverter)
        .add_converter(ListBlockConverter)
        .add_converter(ListItemConverter)
        .add_converter(CustomParagraph)
        .add_converter(PreformattedConverter)
        .add_converter(TextConverter)
        .add_converter(Checkbox)
        .add_converter(SpacedFallback);
    // BookStack normalizes CRLF and removes attributes on single-line <pre> tags.
    let normalized = html.replace("\r\n", "\n");
    let mut remaining = normalized.as_str();
    let mut prepared = String::new();
    while let Some((before, tail)) = remaining.split_once("<pre ") {
        prepared.push_str(before);
        if let Some((_, rest)) = tail.split_once('>').filter(|(attrs, _)| !attrs.contains('\n')) {
            prepared.push_str("<pre>");
            remaining = rest;
        } else {
            prepared.push_str("<pre ");
            remaining = tail;
        }
    }
    prepared.push_str(remaining);
    HtmlConverter::with_environment(env).convert(&prepared)
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#039;")
}

type Result<T> = std::result::Result<T, HtmlToMarkdownError>;
struct CustomDiv;
impl Converter for CustomDiv {
    fn supported_tags(&self) -> &[&str] {
        &["div"]
    }
    fn kind(&self) -> ConverterKind {
        ConverterKind::Div
    }
    fn convert(&self, e: &Element<'_>, ctx: &mut ConversionContext<'_>) -> Result<String> {
        let diagram = e.attribute_or_empty("drawio-diagram");
        if !matches!(diagram, "" | "0") {
            Ok(format!(
                "<div drawio-diagram=\"{diagram}\">{}</div>\n\n",
                e.value()
            ))
        } else {
            DivConverter.convert(e, ctx)
        }
    }
}

struct CustomImage;
impl Converter for CustomImage {
    fn supported_tags(&self) -> &[&str] {
        &["img"]
    }
    fn convert(&self, e: &Element<'_>, ctx: &mut ConversionContext<'_>) -> Result<String> {
        if e.parent()
            .is_some_and(|p| !matches!(p.attribute_or_empty("drawio-diagram"), "" | "0"))
        {
            Ok(format!(
                "<img src=\"{}\" alt=\"{}\"/>",
                escape(e.attribute_or_empty("src")),
                escape(e.attribute_or_empty("alt"))
            ))
        } else {
            ImageConverter.convert(e, ctx)
        }
    }
}

struct CustomParagraph;
impl Converter for CustomParagraph {
    fn supported_tags(&self) -> &[&str] {
        &["p"]
    }
    fn convert(&self, e: &Element<'_>, ctx: &mut ConversionContext<'_>) -> Result<String> {
        let class = escape(e.attribute_or_empty("class"));
        if class.contains("callout") {
            Ok(format!("<p class=\"{class}\">{}</p>\n\n", e.value()))
        } else {
            ParagraphConverter.convert(e, ctx)
        }
    }
}

struct Checkbox;
impl Converter for Checkbox {
    fn supported_tags(&self) -> &[&str] {
        &["input"]
    }
    fn convert(&self, e: &Element<'_>, _: &mut ConversionContext<'_>) -> Result<String> {
        if !e.attribute_or_empty("type").eq_ignore_ascii_case("checkbox") {
            return Ok(e.value());
        }
        Ok(if e.attribute("checked") == Some("checked") {
            " [x] "
        } else {
            " [ ] "
        }
        .into())
    }
}

struct SpacedFallback;
impl Converter for SpacedFallback {
    fn supported_tags(&self) -> &[&str] {
        &["summary", "iframe"]
    }
    fn convert(&self, e: &Element<'_>, _: &mut ConversionContext<'_>) -> Result<String> {
        Ok(decode_entities(&e.children_as_string()) + "\n\n")
    }
}
