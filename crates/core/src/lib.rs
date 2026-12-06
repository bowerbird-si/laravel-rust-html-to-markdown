//! An extensible port of League's HTML to Markdown converter, without a Laravel dependency.
//!
//! ```
//! use laravel_rust_html_to_markdown_core::HtmlConverter;
//! assert_eq!(HtmlConverter::new().convert("<p>Hello <strong>Oak</strong></p>")?, "Hello **Oak**");
//! # Ok::<(), laravel_rust_html_to_markdown_core::HtmlToMarkdownError>(())
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod config;
mod dom;
mod engine;
mod parser;
mod syntax;

/// League's built-in converters. Register `TableConverter` explicitly to produce Markdown tables.
pub mod converters;

pub use config::{Coerce, Configuration, HeaderStyle, Options, PreserveComments, TableCaptionSide};
pub use dom::{Document, Element, ElementMut, NodeId};
pub use engine::{ConversionContext, Converter, ConverterKind, Environment, HtmlConverter};
pub use syntax::{RawHtml, decode_entities};

/// Conversion failure, corresponding to PHP's exceptions and Rust's input limits.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum HtmlToMarkdownError {
    /// There is no input element or text to convert.
    InvalidHtml,
    /// An option could not be coerced to a string.
    Coercion,
    /// The input exceeded the configured limit.
    InputTooLarge {
        /// Configured byte limit.
        limit: usize,
        /// Actual number of UTF-8 bytes.
        actual: usize,
    },
    /// The tree exceeded the configured nesting limit.
    DepthLimit {
        /// Configured maximum document depth.
        limit: usize,
    },
    /// A custom converter failed.
    Converter(String),
}

impl std::fmt::Display for HtmlToMarkdownError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidHtml => f.write_str("Invalid HTML was provided"),
            Self::Coercion => f.write_str("Cannot coerce this value to string"),
            Self::InputTooLarge { limit, actual } => {
                write!(f, "HTML input has {actual} bytes, above the {limit}-byte limit")
            }
            Self::DepthLimit { limit } => write!(f, "HTML nesting exceeds depth limit {limit}"),
            Self::Converter(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for HtmlToMarkdownError {}
