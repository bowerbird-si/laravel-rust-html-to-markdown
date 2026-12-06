use crate::{
    Configuration, Element, ElementMut, HtmlToMarkdownError, NodeId, Options, RawHtml,
    converters::*,
    dom::Document,
    syntax::{
        ascii_trim, decode_entities, escape_text, html_block, inline_contents, list_tag, raw_code,
        sibling_end, starts_html_block, starts_line,
    },
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// Classification used in place of PHP's `instanceof` checks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConverterKind {
    /// A regular converter.
    #[default]
    Standard,
    /// A fallback behaving like `DefaultConverter`.
    Default,
    /// A wrapper behaving like `DivConverter`.
    Div,
    /// A wrapper behaving like `LinkConverter`.
    Link,
}

/// PHP's `ConverterInterface` and optional `PreConverterInterface`.
///
/// ```
/// use laravel_rust_html_to_markdown_core::{ConversionContext, Converter, Element, HtmlToMarkdownError};
/// struct Mention;
/// impl Converter for Mention {
///     fn supported_tags(&self) -> &[&str] { &["mention"] }
///     fn convert(&self, e: &Element<'_>, _: &mut ConversionContext<'_>) -> Result<String, HtmlToMarkdownError> {
///         Ok(format!("@{}", e.value()))
///     }
/// }
/// ```
pub trait Converter: Send + Sync {
    /// PHP's `getSupportedTags`, including pseudo-tags or `_default`.
    fn supported_tags(&self) -> &[&str];

    /// PHP's `convert`. The element's children have already been visited.
    fn convert(
        &self,
        element: &Element<'_>,
        ctx: &mut ConversionContext<'_>,
    ) -> Result<String, HtmlToMarkdownError>;

    /// PHP converter family, used for raw HTML and block-boundary decisions.
    fn kind(&self) -> ConverterKind {
        ConverterKind::Standard
    }

    /// PHP's `preConvert` hook. Runs before visiting children.
    fn pre_convert(
        &self,
        _element: &mut ElementMut<'_>,
        _ctx: &mut ConversionContext<'_>,
    ) -> Result<(), HtmlToMarkdownError> {
        Ok(())
    }
}

/// Registry equivalent to League's `Environment`. The last registration for a tag wins.
///
/// ```
/// use laravel_rust_html_to_markdown_core::{Configuration, Environment, converters::TableConverter};
/// let mut env = Environment::create_default(Configuration::default());
/// env.add_converter(TableConverter);
/// ```
#[derive(Clone)]
pub struct Environment {
    config: Configuration,
    converters: HashMap<String, Arc<dyn Converter>>,
    fallback: Arc<dyn Converter>,
}

impl Environment {
    /// PHP's `Environment` constructor, with only the fallback registered.
    pub fn new(config: Configuration) -> Self {
        Self {
            config,
            converters: HashMap::new(),
            fallback: Arc::new(DefaultConverter),
        }
    }

    /// PHP's `createDefaultEnvironment`, registering every converter except tables.
    pub fn create_default(config: Configuration) -> Self {
        let mut env = Self::new(config);
        env.add_converter(BlockquoteConverter)
            .add_converter(CodeConverter)
            .add_converter(CommentConverter)
            .add_converter(DivConverter)
            .add_converter(EmphasisConverter)
            .add_converter(HardBreakConverter)
            .add_converter(HeaderConverter)
            .add_converter(HorizontalRuleConverter)
            .add_converter(ImageConverter)
            .add_converter(LinkConverter)
            .add_converter(ListBlockConverter)
            .add_converter(ListItemConverter)
            .add_converter(ParagraphConverter)
            .add_converter(PreformattedConverter)
            .add_converter(TextConverter);
        env
    }

    /// PHP's `addConverter`. The same instance handles every advertised tag.
    pub fn add_converter(&mut self, converter: impl Converter + 'static) -> &mut Self {
        let converter = Arc::new(converter);
        for &tag in converter.supported_tags() {
            if tag == "_default" {
                self.fallback = converter.clone();
            } else {
                self.converters.insert(tag.to_owned(), converter.clone());
            }
        }
        self
    }

    /// PHP's `getConverterByTag`, falling back to `_default`.
    pub fn converter_for_tag(&self, tag: &str) -> &dyn Converter {
        self.converters.get(tag).unwrap_or(&self.fallback).as_ref()
    }

    /// PHP's `getConfig`.
    pub fn config(&self) -> &Configuration {
        &self.config
    }

    /// Edit the configuration used by all converters on subsequent calls.
    pub fn config_mut(&mut self) -> &mut Configuration {
        &mut self.config
    }
}

#[derive(Default)]
pub(crate) struct TableState {
    pub(crate) row_written: bool,
    pub(crate) alignments: Vec<&'static str>,
    pub(crate) caption: Option<String>,
}

/// Per-call converter configuration and traversal state.
///
/// Like PHP's configuration-aware converters, use [Self::config] to read settings,
/// including arbitrary custom options. Scratch state never survives a call.
pub struct ConversionContext<'a> {
    config: &'a Configuration,
    removed: HashSet<String>,
    flattens: bool,
    keeps_code: bool,
    after_raw: bool,
    clean_table: bool,
    inline: bool,
    pub(crate) list_style: Option<String>,
    pub(crate) tables: HashMap<Option<NodeId>, TableState>,
}

impl ConversionContext<'_> {
    /// PHP's configuration-aware converter settings.
    pub fn config(&self) -> &Configuration {
        self.config
    }

    /// Whether this tag is in PHP's `remove_nodes` list.
    pub fn is_removed(&self, tag: &str) -> bool {
        self.removed.contains(tag)
    }

    /// Whether the current position cannot recognize fenced Markdown.
    pub fn cannot_be_fenced(&self) -> bool {
        self.keeps_code || self.inline
    }

    fn keep_inline_code(&self, e: &Element<'_>) -> bool {
        self.after_raw || self.keeps_code || (self.flattens && !self.clean_table && e.inside_table())
    }
}

/// PHP's `HtmlConverter` entry point.
///
/// ```
/// use laravel_rust_html_to_markdown_core::HtmlConverter;
/// let mut converter = HtmlConverter::new();
/// converter.set_options([("strip_tags".into(), true.into())].into_iter().collect());
/// assert_eq!(converter.convert("<div>Oak</div>")?, "Oak");
/// # Ok::<(), laravel_rust_html_to_markdown_core::HtmlToMarkdownError>(())
/// ```
#[derive(Clone)]
pub struct HtmlConverter {
    env: Environment,
}

impl Default for HtmlConverter {
    fn default() -> Self {
        Self::new()
    }
}

impl HtmlConverter {
    /// PHP's zero-argument constructor, with default options and converters.
    pub fn new() -> Self {
        Self::with_environment(Environment::create_default(Configuration::default()))
    }

    /// PHP's options constructor, overlaying the supplied options on defaults.
    pub fn with_options(options: Options) -> Self {
        let mut converter = Self::new();
        converter.env.config_mut().merge(options);
        converter
    }

    /// PHP's environment constructor, using the supplied registry and settings.
    pub fn with_environment(env: Environment) -> Self {
        Self { env }
    }

    /// PHP's `setOptions`, shallowly updating settings.
    pub fn set_options(&mut self, options: Options) -> &mut Self {
        for (key, value) in options {
            self.env.config.set_option(key, value);
        }
        self
    }

    /// PHP's `getEnvironment`.
    pub fn environment(&self) -> &Environment {
        &self.env
    }

    /// Edit the registry, for example to enable the optional table converter.
    pub fn environment_mut(&mut self) -> &mut Environment {
        &mut self.env
    }

    /// PHP's `getConfig`.
    pub fn config(&self) -> &Configuration {
        self.env.config()
    }

    /// PHP's `convert` and `__invoke`. The converter can be reused after errors.
    pub fn convert(&self, html: &str) -> Result<String, HtmlToMarkdownError> {
        let config = self.config();
        let (depth, bytes) = config.limits();
        if let Some(limit) = bytes
            && html.len() > limit
        {
            return Err(HtmlToMarkdownError::InputTooLarge {
                limit,
                actual: html.len(),
            });
        }
        if ascii_trim(html).is_empty() {
            return Ok(String::new());
        }
        let mut doc = crate::parser::parse(html, depth)?;
        if !doc.has_content {
            return Err(HtmlToMarkdownError::InvalidHtml);
        }
        let Some(root) = doc
            .ids(Document::ROOT)
            .find(|id| !doc.nodes[id.0].is_pi && doc.nodes[id.0].tag == "html")
        else {
            return Err(HtmlToMarkdownError::InvalidHtml);
        };
        let flattens = self.env.converter_for_tag("td").kind() != ConverterKind::Default;
        let mut ctx = ConversionContext {
            config,
            removed: config
                .string("remove_nodes", "")?
                .split(' ')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
            flattens,
            keeps_code: flattens
                && (doc.malformed_table
                    || (doc.malformed_table_with_comments && config.flag("preserve_comments"))),
            after_raw: false,
            clean_table: false,
            inline: false,
            list_style: None,
            tables: HashMap::new(),
        };
        let mut peak_text_capacity = 0usize;
        self.walk_inner(&mut doc, root, &mut ctx, depth, &mut peak_text_capacity)?;
        let _ = peak_text_capacity;
        // PHP serializes the final text node with saveHTML, then decodes that
        // serialization once. Preserve that boundary instead of decoding Markdown.
        let mut saved = doc.doctype.clone().map_or_else(String::new, |d| d + "\n");
        saved.push_str(&escape_text(&doc.root().value()));
        Ok(Self::sanitize(&saved))
    }

    /// League's final `sanitize` pass over serialized Markdown.
    ///
    /// This reverses serialization artifacts. It does not sanitize untrusted HTML.
    pub fn sanitize(serialized: &str) -> String {
        let decoded = decode_entities(serialized);
        let mut result = decoded.as_str();
        if let Some(tail) = result.strip_prefix("<!DOCTYPE ")
            && let Some(index) = tail.find('>').filter(|i| *i != 0)
        {
            result = &tail[index + 1..];
        }
        result = ascii_trim(result);
        for tag in [
            "<html>", "</html>", "<body>", "</body>", "<head>", "</head>", "&#xD;",
        ] {
            result = if tag.contains('/') {
                result.strip_suffix(tag)
            } else {
                result.strip_prefix(tag)
            }
            .unwrap_or(result);
        }
        result.trim_matches(['\n', '\r', '\0', '\x0b']).to_owned()
    }

    fn walk_inner(
        &self,
        doc: &mut Document,
        root: NodeId,
        ctx: &mut ConversionContext<'_>,
        limit: usize,
        peak_text_capacity: &mut usize,
    ) -> Result<(), HtmlToMarkdownError> {
        let mut queue = vec![Visit::Enter {
            id: root,
            previous: None,
            depth: 1,
        }];
        while let Some(visit) = queue.pop() {
            match visit {
                Visit::Enter { id, previous, depth } => {
                    let e = doc.element(id);
                    if !e.has_parent() {
                        continue;
                    }
                    if depth > limit {
                        return Err(HtmlToMarkdownError::DepthLimit { limit });
                    }
                    let is_code = e.tag_name() == "code";
                    let in_pre = e.is_descendant_of(&["pre"]);
                    let in_code = e.is_descendant_of(&["code"]);
                    if ((in_pre || in_code) && !is_code)
                        || (is_code && in_code && !in_pre && ctx.keep_inline_code(&e))
                    {
                        continue;
                    }
                    let tag = e.tag_name().to_owned();
                    let converter = self.env.converter_for_tag(&tag);
                    converter.pre_convert(
                        &mut ElementMut {
                            doc,
                            id,
                            captured_prev: previous,
                        },
                        ctx,
                    )?;
                    let e = Element {
                        captured_prev: previous,
                        ..doc.element(id)
                    };
                    if !e.has_parent() {
                        continue;
                    }
                    let kind = converter.kind();
                    let was_after_raw = ctx.after_raw;
                    let leading = self.leading_blank(&e, kind, ctx);
                    let starts_html = kept_html(&e, kind, ctx)
                        && (html_block(e.tag_name()) || self.can_output_line_break(&e));
                    if starts_html {
                        ctx.after_raw = true;
                    } else if self.starts_own_line(&e, kind, ctx) {
                        ctx.after_raw = false;
                    }
                    let was_clean = ctx.clean_table;
                    if tag == "table" {
                        ctx.clean_table =
                            kind != ConverterKind::Default && !ctx.inline && !self.contains_html(&e, ctx);
                    }
                    let was_inline = ctx.inline;
                    ctx.inline |= e.has_children() && inline_contents(&e, ctx.flattens);
                    queue.push(Visit::Exit {
                        id,
                        previous,
                        tag,
                        leading,
                        was_after_raw,
                        starts_html,
                        was_clean,
                        was_inline,
                    });
                    let start = queue.len();
                    queue.extend(doc.ids(id).map(|child| Visit::Enter {
                        id: child,
                        previous: doc.nodes[child.0].prev,
                        depth: depth + 1,
                    }));
                    queue[start..].reverse();
                }
                Visit::Exit {
                    id,
                    previous,
                    tag,
                    leading,
                    was_after_raw,
                    starts_html,
                    was_clean,
                    was_inline,
                } => {
                    let e = Element {
                        captured_prev: previous,
                        ..doc.element(id)
                    };
                    ctx.clean_table = was_clean;
                    ctx.inline = was_inline;
                    let converter = self.env.converter_for_tag(&tag);
                    let kind = converter.kind();
                    let removed = ctx.is_removed(&tag);
                    let mut markdown = if removed {
                        String::new()
                    } else if tag == "code" && !e.is_descendant_of(&["pre"]) && ctx.keep_inline_code(&e) {
                        RawHtml::from_code(&raw_code(&e, false), false)
                    } else {
                        converter.convert(&e, ctx)?
                    };
                    let outside = outside_container(&e, kind);
                    if removed {
                        ctx.after_raw = was_after_raw;
                    } else if starts_html {
                        ctx.after_raw = true;
                    } else if (line_block(&tag) || heading_or_paragraph(&tag))
                        && kind != ConverterKind::Default
                        && !ctx.inline
                        && markdown.ends_with("\n\n")
                    {
                        ctx.after_raw = false;
                    } else if starts_html_block(&markdown)
                        || (kind != ConverterKind::Default && (tag == "table" || outside))
                    {
                        ctx.after_raw = true;
                    }
                    if !markdown.is_empty() {
                        markdown.insert_str(0, leading);
                        if outside {
                            markdown.push('\n');
                        }
                    }
                    let replacement = doc.replace(id, markdown);
                    if let Some(prev) = previous {
                        doc.reclaim_if_detached(prev);
                    }
                    if replacement.is_some_and(|next_id| doc.nodes[next_id.0].next.is_none()) {
                        doc.reclaim_if_detached(id);
                    }
                    #[cfg(test)]
                    {
                        let live_capacity: usize = doc.nodes.iter().map(|node| node.text.capacity()).sum();
                        if live_capacity > *peak_text_capacity {
                            *peak_text_capacity = live_capacity;
                        }
                    }
                    let _ = &peak_text_capacity;
                }
            }
        }
        Ok(())
    }

    fn can_output_line_break(&self, e: &Element<'_>) -> bool {
        let mut stack = e.children();
        while let Some(child) = stack.pop() {
            let tag = child.tag_name();
            if matches!(tag, "#text" | "code" | "img") {
                continue;
            }
            let inline = matches!(tag, "a" | "b" | "em" | "i" | "strong")
                || (!tag.starts_with('#')
                    && !html_block(tag)
                    && self.env.converter_for_tag(tag).kind() == ConverterKind::Default);
            if !inline {
                return true;
            }
            stack.extend(child.child_iter());
        }
        false
    }

    fn contains_html(&self, e: &Element<'_>, ctx: &ConversionContext<'_>) -> bool {
        let mut stack = e.children();
        while let Some(child) = stack.pop() {
            let tag = child.tag_name();
            if tag == "#text" {
                continue;
            }
            if tag.starts_with('#')
                || matches!(tag, "caption" | "pre" | "table")
                || kept_html(&child, self.env.converter_for_tag(tag).kind(), ctx)
            {
                return true;
            }
            stack.extend(child.child_iter());
        }
        false
    }

    fn starts_own_line(&self, e: &Element<'_>, kind: ConverterKind, ctx: &ConversionContext<'_>) -> bool {
        if kind == ConverterKind::Default || ctx.inline {
            return false;
        }
        let tag = e.tag_name();
        line_block(tag)
            || (tag == "li" && e.parent().is_some_and(|p| list_tag(p.tag_name())) && starts_line(e))
            || (tag != "hr" && heading_or_paragraph(tag) && ctx.after_raw && self.follows_blank(e, ctx))
    }

    fn leading_blank(
        &self,
        e: &Element<'_>,
        kind: ConverterKind,
        ctx: &ConversionContext<'_>,
    ) -> &'static str {
        let tag = e.tag_name();
        let paragraph = heading_or_paragraph(tag);
        if (paragraph && ctx.after_raw)
            || (!paragraph && !line_block(tag) && !outside_container(e, kind))
            || kind == ConverterKind::Default
            || ctx.inline
            || self.follows_blank(e, ctx)
        {
            return "";
        }
        if !ctx.after_raw
            && matches!(tag, "ol" | "ul" | "li" | "tr")
            && e.parent()
                .is_some_and(|p| p.tag_name() == "li" || (list_tag(p.tag_name()) && starts_line(e)))
        {
            return "";
        }
        let (tail, len) = sibling_end(e);
        if tail[..len].ends_with(b"\n") {
            "\n"
        } else {
            "\n\n"
        }
    }

    fn follows_blank(&self, e: &Element<'_>, ctx: &ConversionContext<'_>) -> bool {
        for node in std::iter::successors(Some(*e), Element::parent) {
            let (tail, len) = sibling_end(&node);
            if len > 0 {
                return tail == *b"\n\n" && len == 2;
            }
            let Some(parent) = node.parent() else {
                return true;
            };
            let kind = self.env.converter_for_tag(parent.tag_name()).kind();
            if !matches!(kind, ConverterKind::Default | ConverterKind::Div) || kept_html(&parent, kind, ctx) {
                return false;
            }
        }
        true
    }
}

enum Visit {
    Enter {
        id: NodeId,
        previous: Option<NodeId>,
        depth: usize,
    },
    Exit {
        id: NodeId,
        previous: Option<NodeId>,
        tag: String,
        leading: &'static str,
        was_after_raw: bool,
        starts_html: bool,
        was_clean: bool,
        was_inline: bool,
    },
}

fn line_block(tag: &str) -> bool {
    matches!(tag, "blockquote" | "ol" | "pre" | "table" | "ul")
}
fn heading_or_paragraph(tag: &str) -> bool {
    matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "hr" | "p")
}

fn kept_html(e: &Element<'_>, kind: ConverterKind, ctx: &ConversionContext<'_>) -> bool {
    let tag = e.tag_name();
    if tag.starts_with('#') || ctx.is_removed(tag) {
        return false;
    }
    if kind == ConverterKind::Link {
        let href = e.attribute_or_empty("href");
        return (href.is_empty() || href == "0") && !ctx.config.flag("strip_placeholder_links");
    }
    matches!(kind, ConverterKind::Default | ConverterKind::Div)
        && !ctx.config.flag("strip_tags")
        && (!matches!(tag, "html" | "body") || e.has_attributes())
}

fn outside_container(e: &Element<'_>, kind: ConverterKind) -> bool {
    if kind == ConverterKind::Default {
        return false;
    }
    match e.tag_name() {
        "tr" => !e.is_descendant_of(&["table"]),
        "li" => !e.parent().is_some_and(|p| list_tag(p.tag_name())),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reclaims_detached_buffers_across_deep_nesting() -> Result<(), HtmlToMarkdownError> {
        let converter =
            HtmlConverter::with_options([("strip_tags".into(), true.into())].into_iter().collect());
        let leaf = "x".repeat(32 * 1024);
        let depth = 400;
        let single_child = format!("{}{leaf}{}", "<div>".repeat(depth), "</div>".repeat(depth));
        let mut doc = crate::parser::parse(&single_child, 512)?;
        let root = doc
            .ids(Document::ROOT)
            .find(|id| doc.nodes[id.0].tag == "html")
            .ok_or(HtmlToMarkdownError::InvalidHtml)?;
        let mut ctx = ConversionContext {
            config: converter.config(),
            removed: HashSet::new(),
            flattens: false,
            keeps_code: false,
            after_raw: false,
            clean_table: false,
            inline: false,
            list_style: None,
            tables: HashMap::new(),
        };
        let mut peak_single = 0usize;
        converter.walk_inner(&mut doc, root, &mut ctx, 512, &mut peak_single)?;
        let retained_bytes: usize = doc.nodes.iter().map(|node| node.text.capacity()).sum();
        assert!(
            peak_single <= leaf.len() * 3 + 16_384,
            "peak live text capacity {peak_single} exceeded linear bound for {depth} levels of {}-byte leaf",
            leaf.len()
        );
        assert!(
            retained_bytes <= leaf.len() * 2 + 8192,
            "retained {retained_bytes} bytes across {depth} levels for a {}-byte leaf",
            leaf.len()
        );
        assert_eq!(converter.convert(&single_child)?, leaf);

        let multi_sibling = format!(
            "{}<span>{leaf}</span><em>end</em>{}",
            "<div>".repeat(200),
            "</div>".repeat(200)
        );
        let mut doc2 = crate::parser::parse(&multi_sibling, 512)?;
        let root2 = doc2
            .ids(Document::ROOT)
            .find(|id| !doc2.nodes[id.0].is_pi && doc2.nodes[id.0].tag == "html")
            .ok_or(HtmlToMarkdownError::InvalidHtml)?;
        let mut peak_multi = 0usize;
        converter.walk_inner(&mut doc2, root2, &mut ctx, 512, &mut peak_multi)?;
        let retained_multi: usize = doc2.nodes.iter().map(|node| node.text.capacity()).sum();
        assert!(
            peak_multi <= leaf.len() * 3 + 16_384,
            "peak live text capacity {peak_multi} exceeded linear bound with sibling wrapper",
        );
        assert!(
            retained_multi <= leaf.len() * 2 + 8192,
            "retained {retained_multi} bytes with sibling wrapper",
        );
        Ok(())
    }
}
