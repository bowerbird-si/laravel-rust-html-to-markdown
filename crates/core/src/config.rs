use crate::HtmlToMarkdownError;
use serde_json::{Map, Value, json};

/// Option values accepted by League's `Configuration`, represented as JSON.
pub type Options = Map<String, Value>;

/// Heading style used by PHP's `header_style` option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum HeaderStyle {
    /// Underline first- and second-level headings.
    #[default]
    Setext,
    /// Prefix all headings with hash characters.
    Atx,
}

/// Placement used by PHP's `table_caption_side` option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TableCaptionSide {
    /// Above the table.
    Top,
    /// Below the table.
    Bottom,
}

/// Selection used by PHP's `preserve_comments` option.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum PreserveComments {
    /// Discard comments.
    #[default]
    None,
    /// Preserve all comments whose syntax is safe.
    All,
    /// Preserve safe comments with these trimmed bodies.
    Selected(Vec<String>),
}

/// Rust equivalent of League's `Configuration`.
///
/// ```
/// use laravel_rust_html_to_markdown_core::Configuration;
/// let mut config = Configuration::default();
/// config.set_option("strip_tags", true);
/// assert_eq!(config.get_option("strip_tags").and_then(|v| v.as_bool()), Some(true));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Configuration {
    options: Options,
    /// Maximum depth below the document node, including text nodes.
    pub max_depth: usize,
    /// Maximum size of a single HTML input in bytes, or no limit.
    pub max_input_bytes: Option<usize>,
}

impl Default for Configuration {
    fn default() -> Self {
        let options = json!({
            "header_style": "setext", "suppress_errors": true, "strip_tags": false,
            "strip_placeholder_links": false, "bold_style": "**", "italic_style": "*",
            "remove_nodes": "", "hard_break": false, "list_item_style": "-",
            "list_item_style_alternate": "", "preserve_comments": false,
            "use_autolinks": true, "table_pipe_escape": "\\|", "table_caption_side": "top"
        });
        Self::new(options.as_object().cloned().unwrap_or_default())
    }
}

impl Configuration {
    /// PHP's configuration constructor, without installing defaults.
    pub fn new(options: Options) -> Self {
        Self {
            options,
            max_depth: 512,
            max_input_bytes: None,
        }
    }

    /// PHP's `merge`, recursively replacing map keys and corresponding array positions.
    pub fn merge(&mut self, options: Options) -> &mut Self {
        merge_map(&mut self.options, options);
        self
    }

    /// PHP's `replace`, removing all previous options.
    pub fn replace(&mut self, options: Options) -> &mut Self {
        self.options = options;
        self
    }

    /// PHP's `setOption`, including custom keys.
    pub fn set_option(&mut self, key: impl Into<String>, value: impl Into<Value>) -> &mut Self {
        self.options.insert(key.into(), value.into());
        self
    }

    /// PHP's `getOption`; a missing or null value behaves as unset.
    pub fn get_option(&self, key: &str) -> Option<&Value> {
        self.options.get(key).filter(|v| !v.is_null())
    }

    /// PHP's `getOption(null)`, returning all options including explicit nulls.
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Set PHP's `header_style` using the typed choice.
    pub fn set_header_style(&mut self, style: HeaderStyle) -> &mut Self {
        self.set_option(
            "header_style",
            match style {
                HeaderStyle::Setext => "setext",
                HeaderStyle::Atx => "atx",
            },
        )
    }

    /// Set PHP's `table_caption_side` using the typed choice.
    pub fn set_table_caption_side(&mut self, side: Option<TableCaptionSide>) -> &mut Self {
        self.set_option(
            "table_caption_side",
            side.map(|s| match s {
                TableCaptionSide::Top => "top",
                TableCaptionSide::Bottom => "bottom",
            }),
        )
    }

    /// Set PHP's `preserve_comments` using the typed choice.
    pub fn set_preserve_comments(&mut self, selection: PreserveComments) -> &mut Self {
        self.set_option(
            "preserve_comments",
            match selection {
                PreserveComments::None => Value::Bool(false),
                PreserveComments::All => Value::Bool(true),
                PreserveComments::Selected(values) => json!(values),
            },
        )
    }

    pub(crate) fn flag(&self, key: &str) -> bool {
        self.get_option(key).is_some_and(|v| match v {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Number(n) => n.as_f64() != Some(0.0),
            Value::String(s) => !s.is_empty() && s != "0",
            Value::Array(a) => !a.is_empty(),
            Value::Object(o) => !o.is_empty(),
        })
    }

    pub(crate) fn string(&self, key: &str, fallback: &str) -> Result<String, HtmlToMarkdownError> {
        self.get_option(key)
            .map_or_else(|| Ok(fallback.to_owned()), Coerce::to_string)
    }

    pub(crate) fn limits(&self) -> (usize, Option<usize>) {
        let usize_option = |key| {
            self.get_option(key)
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
        };
        (
            usize_option("max_depth").unwrap_or(self.max_depth),
            usize_option("max_input_bytes").or(self.max_input_bytes),
        )
    }
}

fn merge_map(target: &mut Options, other: Options) {
    for (key, value) in other {
        if let Some(old) = target.get_mut(&key) {
            merge_value(old, value);
        } else {
            target.insert(key, value);
        }
    }
}

fn merge_value(target: &mut Value, value: Value) {
    match (target, value) {
        (Value::Object(a), Value::Object(b)) => merge_map(a, b),
        (Value::Array(a), Value::Array(b)) => {
            for (index, v) in b.into_iter().enumerate() {
                if let Some(old) = a.get_mut(index) {
                    merge_value(old, v);
                } else {
                    a.push(v);
                }
            }
        }
        (slot, value) => *slot = value,
    }
}

/// PHP's `Coerce` helpers for option values.
pub struct Coerce;

impl Coerce {
    /// PHP's `Coerce::toString` for JSON scalars; arrays and objects return an error.
    pub fn to_string(value: &Value) -> Result<String, HtmlToMarkdownError> {
        match value {
            Value::Null | Value::Bool(false) => Ok(String::new()),
            Value::Bool(true) => Ok("1".into()),
            Value::Number(n) if n.is_f64() => Ok(format_float(n.as_f64().unwrap_or_default())),
            Value::Number(n) => Ok(n.to_string()),
            Value::String(s) => Ok(s.clone()),
            _ => Err(HtmlToMarkdownError::Coercion),
        }
    }

    /// Convert a Rust display value, the counterpart of PHP's `__toString` objects.
    pub fn display(value: &impl std::fmt::Display) -> String {
        value.to_string()
    }
}

// PHP's scalar string cast uses 14 significant digits and switches to
// scientific notation below 1e-4 or at 1e14.
fn format_float(value: f64) -> String {
    let scientific = format!("{value:.13e}");
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent = exponent.parse::<i32>().unwrap_or_default();
    if !(-4..14).contains(&exponent) {
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        let decimal = if mantissa.contains('.') { "" } else { ".0" };
        format!("{mantissa}{decimal}E{exponent:+}")
    } else {
        let decimal = format!("{value:.digits$}", digits = (13 - exponent) as usize);
        if decimal.contains('.') {
            decimal.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            decimal
        }
    }
}
