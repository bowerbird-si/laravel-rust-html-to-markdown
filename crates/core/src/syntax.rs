use crate::Element;
use std::{collections::HashSet, fmt::Write};

pub(crate) fn ascii_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0b')
}

pub(crate) fn ascii_trim(s: &str) -> &str {
    s.trim_matches(ascii_whitespace)
}
pub(crate) fn ascii_ltrim(s: &str) -> &str {
    s.trim_start_matches(ascii_whitespace)
}
pub(crate) fn ascii_rtrim(s: &str) -> &str {
    s.trim_end_matches(ascii_whitespace)
}

pub(crate) fn space(c: char) -> bool {
    // PCRE's Unicode \s also includes the Mongolian vowel separator.
    c.is_whitespace() || c == '\u{180e}'
}

pub(crate) fn collapse(s: &str) -> String {
    let mut result = String::new();
    let mut in_space = false;
    for c in s.chars() {
        if space(c) && !matches!(c, '\u{00a0}' | '\u{2007}' | '\u{202f}') {
            if !in_space {
                result.push(' ');
            }
            in_space = true;
        } else {
            result.push(c);
            in_space = false;
        }
    }
    result
}

pub(crate) fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

pub(crate) fn escape_xml(s: &str, attribute: bool, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' if !attribute => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\t' if attribute => out.push_str("&#x9;"),
            '\n' if attribute => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            c => out.push(c),
        }
    }
}

pub(crate) fn escape_text(s: &str) -> String {
    let mut out = String::new();
    escape_xml(s, false, &mut out);
    out
}

/// Decode one layer of HTML 4 entities, like PHP's `html_entity_decode(ENT_QUOTES)`.
///
/// ```
/// use laravel_rust_html_to_markdown_core::decode_entities;
/// assert_eq!(decode_entities("&amp;lt;"), "&lt;");
/// ```
pub fn decode_entities(input: &str) -> String {
    let mut out = String::new();
    let mut remaining = input;
    while let Some(pos) = remaining.find('&') {
        out.push_str(&remaining[..pos]);
        remaining = &remaining[pos + 1..];
        let length = remaining
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'#')
            .count();
        if remaining.as_bytes().get(length) == Some(&b';')
            && let Some(decoded) = decode_entity(&remaining[..length])
        {
            out.push(decoded);
            remaining = &remaining[length + 1..];
        } else {
            out.push('&');
        }
    }
    out.push_str(remaining);
    out
}

fn decode_entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let (digits, radix) = match number.strip_prefix(['x', 'X']) {
            Some(hex) => (hex, 16),
            None => (number, 10),
        };
        let code = u32::from_str_radix(digits, radix).ok()?;
        if !matches!(code, 9 | 10 | 13 | 32..=126 | 160..) {
            return None;
        }
        return char::from_u32(code);
    }
    if HTML4_ENTITIES.binary_search(&name).is_err() {
        return None;
    }
    match name {
        "lang" => return Some('\u{2329}'),
        "rang" => return Some('\u{232A}'),
        _ => {}
    }
    let key = format!("{name};");
    let (a, _) = web_atoms::NAMED_ENTITIES.get(key.as_str())?;
    char::from_u32(*a)
}

// HTML 4.01 named character references (not the extended HTML5 set).
const HTML4_ENTITIES: &[&str] = &[
    "AElig", "Aacute", "Acirc", "Agrave", "Alpha", "Aring", "Atilde", "Auml", "Beta", "Ccedil", "Chi",
    "Dagger", "Delta", "ETH", "Eacute", "Ecirc", "Egrave", "Epsilon", "Eta", "Euml", "Gamma", "Iacute",
    "Icirc", "Igrave", "Iota", "Iuml", "Kappa", "Lambda", "Mu", "Ntilde", "Nu", "OElig", "Oacute", "Ocirc",
    "Ograve", "Omega", "Omicron", "Oslash", "Otilde", "Ouml", "Phi", "Pi", "Prime", "Psi", "Rho", "Scaron",
    "Sigma", "THORN", "Tau", "Theta", "Uacute", "Ucirc", "Ugrave", "Upsilon", "Uuml", "Xi", "Yacute", "Yuml",
    "Zeta", "aacute", "acirc", "acute", "aelig", "agrave", "alefsym", "alpha", "amp", "and", "ang", "aring",
    "asymp", "atilde", "auml", "bdquo", "beta", "brvbar", "bull", "cap", "ccedil", "cedil", "cent", "chi",
    "circ", "clubs", "cong", "copy", "crarr", "cup", "curren", "dArr", "dagger", "darr", "deg", "delta",
    "diams", "divide", "eacute", "ecirc", "egrave", "empty", "emsp", "ensp", "epsilon", "equiv", "eta",
    "eth", "euml", "euro", "exist", "fnof", "forall", "frac12", "frac14", "frac34", "frasl", "gamma", "ge",
    "gt", "hArr", "harr", "hearts", "hellip", "iacute", "icirc", "iexcl", "igrave", "image", "infin", "int",
    "iota", "iquest", "isin", "iuml", "kappa", "lArr", "lambda", "lang", "laquo", "larr", "lceil", "ldquo",
    "le", "lfloor", "lowast", "loz", "lrm", "lsaquo", "lsquo", "lt", "macr", "mdash", "micro", "middot",
    "minus", "mu", "nabla", "nbsp", "ndash", "ne", "ni", "not", "notin", "nsub", "ntilde", "nu", "oacute",
    "ocirc", "oelig", "ograve", "oline", "omega", "omicron", "oplus", "or", "ordf", "ordm", "oslash",
    "otilde", "otimes", "ouml", "para", "part", "permil", "perp", "phi", "pi", "piv", "plusmn", "pound",
    "prime", "prod", "prop", "psi", "quot", "rArr", "radic", "rang", "raquo", "rarr", "rceil", "rdquo",
    "real", "reg", "rfloor", "rho", "rlm", "rsaquo", "rsquo", "sbquo", "scaron", "sdot", "sect", "shy",
    "sigma", "sigmaf", "sim", "spades", "sub", "sube", "sum", "sup", "sup1", "sup2", "sup3", "supe", "szlig",
    "tau", "there4", "theta", "thetasym", "thinsp", "thorn", "tilde", "times", "trade", "uArr", "uacute",
    "uarr", "ucirc", "ugrave", "uml", "upsih", "upsilon", "uuml", "weierp", "xi", "yacute", "yen", "yuml",
    "zeta", "zwj", "zwnj",
];

pub(crate) fn escape_backticks(s: &str) -> String {
    normalize_newlines(s).replace('`', "&#96;").replace('\n', " ")
}

fn run_lengths(s: &str) -> impl Iterator<Item = usize> + '_ {
    s.split(|c| c != '`').map(str::len).filter(|n| *n > 0)
}
pub(crate) fn longest_run(s: &str) -> usize {
    run_lengths(s).max().unwrap_or_default()
}
pub(crate) fn fence(s: &str) -> String {
    "`".repeat((longest_run(s) + 1).max(3))
}
pub(crate) fn code_span(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let runs: HashSet<_> = run_lengths(s).collect();
    let length = (1..).find(|n| !runs.contains(n)).unwrap_or(1);
    let delim = "`".repeat(length);
    let pad = if s.starts_with('`')
        || s.ends_with('`')
        || (s.starts_with(' ') && s.ends_with(' ') && !s.trim_matches(' ').is_empty())
    {
        " "
    } else {
        ""
    };
    format!("{delim}{pad}{s}{pad}{delim}")
}

pub(crate) fn destination(url: &str) -> String {
    let mut depth = 0;
    let balanced = url.bytes().all(|b| {
        depth += match b {
            b'(' => 1,
            b')' => -1,
            _ => 0,
        };
        (0..=3).contains(&depth)
    }) && depth == 0;
    let mut out = String::new();
    for c in url.chars() {
        if matches!(
            c,
            '\0'..=' ' | '\x7f' | '"' | '<' | '>' | '\\' | '`' | '[' | ']' | '*'
        ) || (!balanced && matches!(c, '(' | ')'))
        {
            let _ = write!(out, "%{:02X}", c as u32);
        } else {
            out.push(c);
        }
    }
    out
}

pub(crate) fn link_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let entity = match c {
            '&' => "&amp;",
            '\\' => "&#92;",
            '"' => "&quot;",
            '<' => "&lt;",
            '>' => "&gt;",
            '[' => "&#91;",
            ']' => "&#93;",
            '*' => "&#42;",
            '_' => "&#95;",
            c => {
                out.push(c);
                continue;
            }
        };
        out.push_str(entity);
    }
    escape_backticks(&out)
}

pub(crate) fn plain_link_text(markdown: &str) -> Option<String> {
    let mut chars = markdown.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next().filter(|c| "*_[]|\\#".contains(*c))?),
            '*' | '_' | '[' | ']' | '|' | '`' | '<' | '>' | '\n' => return None,
            c => out.push(c),
        }
    }
    Some(
        out.replace("&#96;", "`")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    )
}

pub(crate) fn percent_decoded(url: &str) -> Vec<u8> {
    let mut result = Vec::new();
    let mut bytes = url.bytes().peekable();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let mut probe = bytes.clone();
            if let (Some(a), Some(b)) = (probe.next(), probe.next())
                && let (Some(a), Some(b)) = ((a as char).to_digit(16), (b as char).to_digit(16))
            {
                result.push((a * 16 + b) as u8);
                bytes = probe;
                continue;
            }
        }
        result.push(byte);
    }
    result
}

pub(crate) fn html_block(tag: &str) -> bool {
    matches!(
        tag,
        "address"
            | "article"
            | "aside"
            | "base"
            | "basefont"
            | "blockquote"
            | "body"
            | "caption"
            | "center"
            | "col"
            | "colgroup"
            | "dd"
            | "details"
            | "dialog"
            | "dir"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "frame"
            | "frameset"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "head"
            | "header"
            | "hr"
            | "html"
            | "iframe"
            | "legend"
            | "li"
            | "link"
            | "main"
            | "menu"
            | "menuitem"
            | "meta"
            | "nav"
            | "noframes"
            | "ol"
            | "optgroup"
            | "option"
            | "p"
            | "param"
            | "pre"
            | "script"
            | "search"
            | "section"
            | "source"
            | "style"
            | "summary"
            | "table"
            | "tbody"
            | "td"
            | "textarea"
            | "tfoot"
            | "th"
            | "thead"
            | "title"
            | "tr"
            | "track"
            | "ul"
    )
}

pub(crate) fn starts_html_block(markdown: &str) -> bool {
    let Some(s) = markdown.trim_start_matches([' ', '\t']).strip_prefix('<') else {
        return false;
    };
    if s.starts_with(['!', '?']) {
        return true;
    }
    let s = s.strip_prefix('/').unwrap_or(s);
    html_block(
        &s.split(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase(),
    )
}

pub(crate) fn table_tag(tag: &str) -> bool {
    matches!(
        tag,
        "caption" | "col" | "colgroup" | "table" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr"
    )
}

pub(crate) fn list_tag(tag: &str) -> bool {
    matches!(tag, "ol" | "ul")
}

pub(crate) fn inline_contents(element: &Element<'_>, flatten: bool) -> bool {
    let tag = element.tag_name();
    if matches!(
        tag,
        "a" | "b"
            | "em"
            | "i"
            | "strong"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "p"
            | "script"
            | "style"
            | "textarea"
    ) || (flatten && table_tag(tag))
    {
        return true;
    }
    if tag == "li" {
        return !element.parent().is_some_and(|p| list_tag(p.tag_name())) || !starts_line(element);
    }
    if list_tag(tag) {
        for node in std::iter::successors(Some(*element), Element::parent) {
            if preceding_content(&node) {
                return false;
            }
            if node.parent().is_some_and(|p| p.tag_name() == "li") {
                return true;
            }
        }
    }
    false
}

pub(crate) fn starts_line(element: &Element<'_>) -> bool {
    let (tail, len) = sibling_end(element);
    tail[..len].iter().all(|b| matches!(b, b' ' | b'\t')) || tail[..len].ends_with(b"\n")
}

pub(crate) fn sibling_end(element: &Element<'_>) -> ([u8; 2], usize) {
    let mut tail = [0; 2];
    let mut len = 0;
    for (index, value) in element.previous_text().enumerate() {
        for &b in value.as_bytes().iter().rev().take(2 - len) {
            tail[1 - len] = b;
            len += 1;
        }
        if len == 2 {
            return (tail, len);
        }
        if index == 100 {
            return (*b"  ", 2);
        }
    }
    if len == 1 {
        tail[0] = tail[1];
    }
    (tail, len)
}

fn preceding_content(element: &Element<'_>) -> bool {
    element
        .previous_text()
        .take(101)
        .any(|s| !ascii_trim(s).is_empty())
}

/// Raw HTML handling equivalent to League's `RawHtml`.
pub struct RawHtml;

impl RawHtml {
    /// Preserve the canonical opening tag and attributes around the current contents.
    pub fn from_element(element: &Element<'_>) -> String {
        let tag = element.tag_name();
        if tag.starts_with('#') || element.is_pi() {
            return decode_entities(&element.children_as_string());
        }
        let opening = if element
            .attributes()
            .any(|(name, _)| name.contains(['=', '>', ' ', '\t', '\n']))
        {
            format!("<{tag}>")
        } else {
            escape_backticks(&element.opening())
        };
        format!("{opening}{}</{tag}>", element.value())
    }

    /// Keep code as raw HTML, encoding ASCII punctuation and using an entity for preformatted newlines.
    pub fn from_code(code: &str, preformatted: bool) -> String {
        if code.is_empty() {
            return String::new();
        }
        let tag = if preformatted { "pre" } else { "code" };
        let mut out = format!("<{tag}>");
        for c in normalize_newlines(code).chars() {
            if c.is_ascii_punctuation() {
                let _ = write!(out, "&#{};", c as u32);
            } else if c == '\n' {
                if preformatted {
                    out.push_str("&#10;");
                }
            } else {
                out.push(c);
            }
        }
        out.push_str("</");
        out.push_str(tag);
        out.push('>');
        out
    }
}

pub(crate) fn raw_code(element: &Element<'_>, includes_pre: bool) -> String {
    let omit: &[_] = if includes_pre { &["pre", "code"] } else { &["code"] };
    normalize_newlines(&decode_entities(&element.serialize(omit)))
}
