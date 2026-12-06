use crate::{
    ConversionContext, Converter, ConverterKind, Element, ElementMut, HtmlToMarkdownError, RawHtml,
    syntax::{
        ascii_ltrim, ascii_rtrim, ascii_trim, code_span, collapse, decode_entities, destination,
        escape_backticks, escape_text, fence, html_block, link_text, longest_run, normalize_newlines,
        percent_decoded, plain_link_text, raw_code, space,
    },
};
use serde_json::Value;

type Result<T> = std::result::Result<T, HtmlToMarkdownError>;

macro_rules! converter {
    ($(#[$docs:meta])* $name:ident, [$($tag:literal),+], $convert:expr $(, $kind:ident)?) => {
        $(#[$docs])*
        #[derive(Clone, Copy, Debug, Default)]
        pub struct $name;
        impl Converter for $name {
            fn supported_tags(&self) -> &[&str] { &[$($tag),+] }
            fn convert(&self, e: &Element<'_>, ctx: &mut ConversionContext<'_>) -> Result<String> {
                ($convert)(e, ctx)
            }
            $(fn kind(&self) -> ConverterKind { ConverterKind::$kind })?
        }
    };
}

converter!(
    /// League's fallback for unknown elements. Set `strip_tags` to keep only their contents.
    DefaultConverter,
    ["_default"],
    |e: &Element<'_>, ctx: &mut ConversionContext<'_>| {
        if ctx.config().flag("strip_tags") {
            return Ok(e.value());
        }
        let mut html = RawHtml::from_element(e);
        if e.tag_name() == "table" {
            html.push_str("\n\n");
        }
        Ok(html)
    },
    Default
);

converter!(
    /// League's blockquote converter, prefixing each line with `> `.
    BlockquoteConverter,
    ["blockquote"],
    |e: &Element<'_>, _: &mut ConversionContext<'_>| {
        let value = normalize_newlines(&e.value());
        let mut result = String::new();
        for line in ascii_ltrim(value.trim_end_matches(space)).split('\n') {
            result.push_str("> ");
            result.push_str(line);
            result.push('\n');
        }
        result.push('\n');
        Ok(result)
    }
);

converter!(
    /// League's inline and fenced code converter.
    CodeConverter,
    ["code"],
    code_convert
);

fn code_convert(e: &Element<'_>, ctx: &mut ConversionContext<'_>) -> Result<String> {
    let in_pre = e.is_descendant_of(&["pre"]);
    let mut code = raw_code(e, in_pre);
    if let Some(parent) = e.parent().filter(|p| p.tag_name() == "pre") {
        let next_has_content =
            std::iter::successors(e.next_sibling(), Element::next_sibling).any(|s| !s.is_whitespace());
        if next_has_content
            || parent.child_iter().filter(|s| !s.is_whitespace()).take(2).count() > 1
            || ctx.cannot_be_fenced()
        {
            return Ok(code);
        }

        let language = e
            .attribute_or_empty("class")
            .split(|c: char| c.is_ascii_whitespace() || c == '\x0b')
            .find(|c| c.contains("language-"))
            .map(|language| language.replace("language-", "").replace('`', ""))
            .unwrap_or_default();
        let fence = fence(&code);
        if !code.is_empty() && !code.ends_with('\n') {
            code.push('\n');
        }
        return Ok(format!("{fence}{language}\n{code}{fence}"));
    }
    code.retain(|c| c != '\n');
    if code.is_empty() {
        return Ok(code);
    }
    let (slashes, last) = e.preceding_escape();
    let prefix = if slashes % 2 == 1 || (slashes == 0 && last == Some(b'`')) {
        " "
    } else {
        ""
    };
    Ok(format!("{prefix}{}", code_span(&code)))
}

converter!(
    /// League's optional, syntax-checked HTML comment preservation.
    CommentConverter,
    ["#comment"],
    comment_convert
);

fn comment_convert(e: &Element<'_>, ctx: &mut ConversionContext<'_>) -> Result<String> {
    let text = e.value();
    let preserve = match ctx.config().get_option("preserve_comments") {
        Some(Value::Bool(true)) => true,
        Some(Value::Array(entries)) => entries
            .iter()
            .any(|entry| entry.as_str() == Some(ascii_trim(&text))),
        _ => false,
    };
    if !preserve {
        return Ok(String::new());
    }
    let ascii_pcre_space = |c: char| c.is_ascii_whitespace() || c == '\x0b';
    let mut clean = String::new();
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let non_space = rest.trim_start_matches(|c| !ascii_pcre_space(c));
        clean.push_str(&rest[..rest.len() - non_space.len()]);
        rest = non_space.trim_start_matches(ascii_pcre_space);
        let run = &non_space[..non_space.len() - rest.len()];
        if run.contains(['\n', '\r']) {
            clean.push(' ');
        } else {
            clean.push_str(run);
        }
    }
    if clean.starts_with('>') || clean.starts_with("->") || clean.contains("--") || clean.ends_with('-') {
        return Ok(String::new());
    }
    let prefix = if e.preceding_escape().0 % 2 == 1 { " " } else { "" };
    Ok(format!("{prefix}<!--{clean}-->"))
}

converter!(
    /// League's `div` converter. Stripped divs retain paragraph separation.
    DivConverter,
    ["div"],
    |e: &Element<'_>, ctx: &mut ConversionContext<'_>| {
        Ok(if ctx.config().flag("strip_tags") {
            e.value() + "\n\n"
        } else {
            RawHtml::from_element(e)
        })
    },
    Div
);

/// League's emphasis converter, including adjacent-element merging in `preConvert`.
#[derive(Clone, Copy, Debug, Default)]
pub struct EmphasisConverter;

impl Converter for EmphasisConverter {
    fn supported_tags(&self) -> &[&str] {
        &["em", "i", "strong", "b"]
    }

    fn pre_convert(&self, e: &mut ElementMut<'_>, ctx: &mut ConversionContext<'_>) -> Result<()> {
        let tag = emphasis(e.as_element().tag_name());
        if e.as_element()
            .previous_sibling()
            .is_some_and(|p| emphasis(p.tag_name()) == tag)
        {
            return Ok(());
        }

        let mut cursor = Some(e.node_id());
        let mut target = None;
        while let Some(id) = cursor {
            let item = e.doc.element(id);
            if emphasis(item.tag_name()) != tag {
                break;
            }
            cursor = item.next_sibling().map(|n| n.node_id());
            if ctx.is_removed(item.tag_name()) {
                if let Some(parent) = target {
                    e.reparent_node_into(id, parent);
                }
            } else if let Some(parent) = target {
                while let Some(child) = e.doc.nodes[id.0].first {
                    // The run contains only siblings, so moving a child of one
                    // sibling under another cannot create a cycle.
                    e.doc.insert(parent, None, child);
                }
                e.detach(id);
            } else {
                target = Some(id);
            }
        }
        Ok(())
    }

    fn convert(&self, e: &Element<'_>, ctx: &mut ConversionContext<'_>) -> Result<String> {
        let value = e.value();
        let lead = value.trim_start_matches(space);
        let content = lead.trim_end_matches(space);
        if matches!(content, "" | "0") {
            return Ok(value);
        }
        let style = if emphasis(e.tag_name()) == 1 {
            "italic_style"
        } else {
            "bold_style"
        };
        let delimiter = ctx.config().string(style, "")?;
        let prefix = collapse(&value[..value.len() - lead.len()]);
        let suffix = collapse(&lead[content.len()..]);
        Ok(format!("{prefix}{delimiter}{content}{delimiter}{suffix}"))
    }
}

fn emphasis(tag: &str) -> u8 {
    match tag {
        "em" | "i" => 1,
        "strong" | "b" => 2,
        _ => 0,
    }
}

converter!(
    /// League's `br` converter, honoring `hard_break` and escaping list markers.
    HardBreakConverter,
    ["br"],
    hard_break
);

fn hard_break(e: &Element<'_>, ctx: &mut ConversionContext<'_>) -> Result<String> {
    let mut out = if ctx.config().flag("hard_break") {
        "\n"
    } else {
        "  \n"
    }
    .to_owned();
    if let Some(next) = e.next()
        && !std::iter::successors(Some(next), Element::first_child).any(|child| child.tag_name() == "code")
        && escapes_list_marker(e.parent(), &next.value())
    {
        out.push('\\');
    }
    Ok(out)
}

fn escapes_list_marker(parent: Option<Element<'_>>, value: &str) -> bool {
    parent.is_some_and(|p| p.tag_name() == "li") && ["- ", "* ", "+ "].iter().any(|m| value.starts_with(m))
}

converter!(
    /// League's setext and ATX heading converter.
    HeaderConverter,
    ["h1", "h2", "h3", "h4", "h5", "h6"],
    |e: &Element<'_>, ctx: &mut ConversionContext<'_>| {
        let level = e
            .tag_name()
            .as_bytes()
            .get(1)
            .copied()
            .filter(u8::is_ascii_digit)
            .map_or(0, |digit| digit - b'0');
        let value = e.value();
        if value.is_empty() {
            return Ok("\n".into());
        }
        let is_setext = match ctx.config().get_option("header_style") {
            None => true,
            Some(Value::String(style)) => style == "setext",
            Some(_) => false,
        };
        if level <= 2 && is_setext && !e.is_descendant_of(&["blockquote"]) {
            let underline = if level == 1 { "=" } else { "-" };
            Ok(format!(
                "{value}\n{}\n\n",
                underline.repeat(value.chars().count())
            ))
        } else {
            Ok(format!("{} {value}\n\n", "#".repeat(usize::from(level))))
        }
    }
);

converter!(
    /// League's horizontal rule converter.
    HorizontalRuleConverter,
    ["hr"],
    |_: &Element<'_>, _: &mut ConversionContext<'_>| Ok("---\n\n".into())
);

converter!(
    /// League's Markdown image converter.
    ImageConverter,
    ["img"],
    |e: &Element<'_>, _: &mut ConversionContext<'_>| {
        let mut src = destination(e.attribute_or_empty("src"));
        let alt = link_text(e.attribute_or_empty("alt"));
        let title = link_text(e.attribute_or_empty("title"));
        if title.is_empty() {
            return Ok(format!("![{alt}]({src})"));
        }
        if src.is_empty() {
            src.push_str("<>");
        }
        Ok(format!("![{alt}]({src} \"{title}\")"))
    }
);

converter!(
    /// League's links, including placeholder links and autolinks.
    LinkConverter,
    ["a"],
    link_convert,
    Link
);

fn link_convert(e: &Element<'_>, ctx: &mut ConversionContext<'_>) -> Result<String> {
    let href = destination(e.attribute_or_empty("href"));
    let title = link_text(e.attribute_or_empty("title"));
    let value = e.value();
    let text = value.trim_matches(['\t', '\n', '\r', '\0', '\x0b']);
    if href.is_empty() {
        return Ok(if ctx.config().flag("strip_placeholder_links") {
            text.to_owned()
        } else {
            RawHtml::from_element(e)
        });
    }
    if !title.is_empty() {
        return Ok(format!("[{text}]({href} \"{title}\")"));
    }
    if ctx.config().flag("use_autolinks") {
        let scheme_ok = href.split_once(':').is_some_and(|(scheme, _)| {
            (2..=32).contains(&scheme.len())
                && scheme.as_bytes()[0].is_ascii_alphabetic()
                && scheme
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-'))
        });
        if scheme_ok
            && !href.contains('|')
            && plain_link_text(text).is_some_and(|label| percent_decoded(&href) == percent_decoded(&label))
        {
            return Ok(format!("<{href}>"));
        }
        if href.strip_prefix("mailto:") == Some(text) && !text.starts_with(['!', '?']) && valid_email(text) {
            return Ok(format!("<{text}>"));
        }
    }
    Ok(format!("[{text}]({href})"))
}

fn valid_email(text: &str) -> bool {
    let Some((local, domain)) = text.rsplit_once('@') else {
        return false;
    };
    let local_ok = !local.is_empty()
        && local.len() <= 64
        && local.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-/=?^_`{|}~".contains(&b))
        });
    text.len() <= 254
        && local_ok
        && domain.contains('.')
        && domain.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 63
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

converter!(
    /// League's ordered and unordered list block converter.
    ListBlockConverter,
    ["ol", "ul"],
    |e: &Element<'_>, _: &mut ConversionContext<'_>| Ok(e.value() + "\n")
);

converter!(
    /// League's list item converter, including indentation and alternate list markers.
    ListItemConverter,
    ["li"],
    list_item
);

fn list_item(e: &Element<'_>, ctx: &mut ConversionContext<'_>) -> Result<String> {
    let parent = e.parent();
    let list_type = parent.map_or("ul", |p| p.tag_name());
    let level = e.list_item_level();
    let position = e.sibling_position();
    let content = e.value();
    let indent = ascii_ltrim(content.trim_end_matches(space)).replace('\n', "\n    ");
    let mut value = ascii_trim(&indent).to_owned();
    let prefix = if level > 0 && position == 1 { "\n" } else { "" };
    if list_type == "ul" {
        let mut style = ctx.config().string("list_item_style", "-")?;
        let alternate = ctx.config().string("list_item_style_alternate", "")?;
        if !matches!(alternate.as_str(), "" | "0") {
            let current = ctx.list_style.get_or_insert_with(|| alternate.clone());
            if level == 0 && position == 1 {
                *current = if current == &style { alternate } else { style };
            }
            style = current.clone();
        }
        return Ok(format!("{prefix}{style} {value}\n"));
    }

    let number = if list_type == "ol" {
        parent
            .and_then(|p| numeric_start(p.attribute_or_empty("start")))
            .and_then(|start| start.checked_add(position as i64 - 1))
            .filter(|number| (0..=999_999_999).contains(number))
            .map_or(position, |number| number as usize)
    } else {
        position
    };
    let marker = format!("{number}. ");
    if marker.len() > 4 {
        value = value.replace("\n    ", &format!("\n{}", " ".repeat(marker.len())));
    }
    Ok(format!("{prefix}{marker}{value}\n"))
}

fn numeric_start(value: &str) -> Option<i64> {
    let s = ascii_trim(value);
    s.parse::<i64>().ok().or_else(|| {
        let n = s.parse::<f64>().ok()?;
        n.is_finite().then_some(n as i64)
    })
}

converter!(
    /// League's paragraph converter, including escapes for leading markers.
    ParagraphConverter,
    ["p"],
    |e: &Element<'_>, _: &mut ConversionContext<'_>| {
        let value = e.value();
        let normalized = normalize_newlines(value.trim_end_matches(space));
        let mut markdown = String::new();
        for line in normalized.split('\n') {
            let leading = ascii_ltrim(line);
            if matches!(ascii_trim(line), "-" | "+")
                || [">", "- ", "+ ", "--", "~~~"]
                    .iter()
                    .any(|prefix| leading.starts_with(prefix))
            {
                markdown.push('\\');
                markdown.push_str(leading);
            } else {
                let digits = line.bytes().take_while(u8::is_ascii_digit).count();
                let (head, rest) = line.split_at(digits);
                if digits > 0
                    && rest
                        .strip_prefix([')', '.'])
                        .is_some_and(|tail| tail.is_empty() || tail.starts_with(' '))
                {
                    markdown.push_str(head);
                    markdown.push('\\');
                    markdown.push_str(rest);
                } else {
                    markdown.push_str(line);
                }
            }
            markdown.push('\n');
        }
        if ascii_trim(&markdown).is_empty() {
            return Ok(String::new());
        }
        Ok(ascii_rtrim(&markdown).to_owned() + "\n\n")
    }
);

converter!(
    /// League's fenced `pre` converter, with HTML fallback where fences cannot be parsed.
    PreformattedConverter,
    ["pre"],
    preformatted
);

fn preformatted(e: &Element<'_>, ctx: &mut ConversionContext<'_>) -> Result<String> {
    let content = decode_entities(&e.serialize(&["pre"]));
    if ctx.cannot_be_fenced() {
        return Ok(RawHtml::from_code(&content, true));
    }
    let normalized = normalize_newlines(&content);
    let code = normalized.strip_prefix('\n').unwrap_or(&normalized);
    let trimmed = ascii_trim(code);
    let ticks = trimmed.bytes().take_while(|b| *b == b'`').count();
    if ticks >= 3
        && let Some((opening, tail)) = trimmed.split_once('\n')
        && !opening[ticks..].contains('`')
        && let Some(body) = tail.strip_suffix(&opening[..ticks])
        && (body.is_empty() || body.ends_with('\n'))
        && longest_run(body) < ticks
    {
        return Ok(trimmed.to_owned() + "\n\n");
    }
    let fence = fence(code);
    let newline = if code.is_empty() || code.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    Ok(format!("{fence}\n{code}{newline}{fence}\n\n"))
}

converter!(
    /// League's text converter, collapsing breaks and protecting Markdown delimiters.
    TextConverter,
    ["#text"],
    convert_text
);

fn convert_text(e: &Element<'_>, _: &mut ConversionContext<'_>) -> Result<String> {
    let value = e.value();
    let text = collapse(value.trim_start_matches('\n'));
    let parent = e.parent();
    let escapes = parent.is_some_and(|p| p.tag_name() != "div");
    let mut markdown = String::new();
    for (i, c) in text.chars().enumerate() {
        if (escapes && "*_[]|\\".contains(c)) || (i == 0 && c == '#') {
            markdown.push('\\');
        }
        markdown.push(c);
    }

    let own_line = e.previous_sibling().is_some_and(|p| p.tag_name() == "br")
        && e.next_sibling()
            .is_none_or(|n| n.is_block() || matches!(n.tag_name(), "br" | "pre" | "table"));
    let raw = parent.is_some_and(|p| {
        let t = p.tag_name();
        html_block(t)
            && !matches!(
                t,
                "blockquote" | "body" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "html" | "li" | "p"
            )
    });
    if own_line && !raw && !escapes_list_marker(parent, &value) {
        let trimmed = markdown.trim_start_matches(' ');
        let marker = trimmed.trim_end_matches(space);
        if !marker.is_empty() && (marker.bytes().all(|b| b == b'=') || marker.bytes().all(|b| b == b'-')) {
            markdown.insert(markdown.len() - trimmed.len(), '\\');
        }
    }
    if markdown.chars().all(space)
        && e.next()
            .is_none_or(|n| n.is_block() || matches!(n.tag_name(), "pre" | "table"))
    {
        return Ok(String::new());
    }
    markdown = escape_text(&markdown);
    if !escapes {
        markdown = markdown.replace('|', "&#124;");
    }
    Ok(escape_backticks(&markdown))
}

/// League's optional table extension. Register it to convert rows and captions.
#[derive(Clone, Copy, Debug, Default)]
pub struct TableConverter;

impl Converter for TableConverter {
    fn supported_tags(&self) -> &[&str] {
        &[
            "table", "tr", "th", "td", "thead", "tbody", "tfoot", "colgroup", "col", "caption",
        ]
    }

    fn pre_convert(&self, e: &mut ElementMut<'_>, _: &mut ConversionContext<'_>) -> Result<()> {
        if !matches!(e.as_element().tag_name(), "th" | "td" | "caption") {
            for id in e.snapshot_children() {
                if e.get(id).is_some_and(|child| child.is_text()) {
                    e.replace_text(id, "");
                }
            }
        }
        Ok(())
    }

    fn convert(&self, e: &Element<'_>, ctx: &mut ConversionContext<'_>) -> Result<String> {
        let value = e.value();
        let key = e.table_id();
        match e.tag_name() {
            "table" => {
                let state = ctx.tables.remove(&Some(e.node_id())).unwrap_or_default();
                if let Some(caption) = state.caption.filter(|c| !c.is_empty()) {
                    match ctx
                        .config()
                        .get_option("table_caption_side")
                        .and_then(Value::as_str)
                    {
                        Some("top") => return Ok(format!("{caption}\n\n{value}\n")),
                        Some("bottom") => return Ok(format!("{value}\n{caption}\n\n")),
                        _ => {}
                    }
                }
                Ok(value + "\n")
            }
            "caption" => {
                ctx.tables.entry(key).or_default().caption =
                    Some(ascii_ltrim(value.trim_end_matches(space)).to_owned());
                Ok(String::new())
            }
            "tr" => {
                let state = ctx.tables.entry(key).or_default();
                let mut out = value + "|\n";
                if !state.row_written {
                    out.push('|');
                    out.push_str(&state.alignments.join("|"));
                    out.push_str("|\n");
                    state.row_written = true;
                }
                Ok(out)
            }
            "td" | "th" => {
                let state = ctx.tables.entry(key).or_default();
                if !state.row_written {
                    let align = match e.attribute_or_empty("align") {
                        "left" => ":--",
                        "right" => "--:",
                        "center" => ":-:",
                        _ => "---",
                    };
                    state.alignments.push(align);
                }
                let replacement = ctx.config().string("table_pipe_escape", "\\|")?;
                let mut out = String::new();
                let mut slashes = 0;
                for c in value.chars() {
                    if c == '|' {
                        if slashes % 2 == 1 {
                            out.pop();
                        }
                        out.push_str(&replacement);
                    } else {
                        out.push(if c == '\n' { ' ' } else { c });
                    }
                    slashes = if c == '\\' { slashes + 1 } else { 0 };
                }
                Ok(format!("| {} ", out.trim_matches(space)))
            }
            _ => Ok(value),
        }
    }
}
