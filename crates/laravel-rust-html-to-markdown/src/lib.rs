//! League-compatible HTML to Markdown conversion for Laravel for Rust.
//!
//! ```
//! use laravel_rust_html_to_markdown::HtmlConverter;
//! let markdown = HtmlConverter::new().convert("<p>Field <strong>notes</strong></p>")?;
//! assert_eq!(markdown, "Field **notes**");
//! # Ok::<(), laravel_rust_html_to_markdown::HtmlToMarkdownError>(())
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub use laravel_rust_html_to_markdown_core::*;

/// Laravel for Rust's typed configuration and service provider.
pub mod laravel {
    use crate::{Configuration, Environment, HtmlConverter, converters::TableConverter};
    use ::laravel::{
        config::{Config, Env},
        container::Registrar,
        foundation::ServiceProvider,
    };

    /// The typed `html-to-markdown` section for Laravel for Rust.
    ///
    /// ```
    /// use laravel_rust_html_to_markdown::{HeaderStyle, laravel::HtmlToMarkdownConfig};
    /// let mut section = HtmlToMarkdownConfig::default();
    /// section.options.set_header_style(HeaderStyle::Atx);
    /// ```
    #[derive(Clone, Debug, Default)]
    #[non_exhaustive]
    pub struct HtmlToMarkdownConfig {
        /// Configuration equivalent to PHP's HTML converter options.
        pub options: Configuration,
        /// Enable League's optional table extension.
        pub tables: bool,
    }

    impl HtmlToMarkdownConfig {
        /// Build a separate converter with the same options as this section.
        pub fn converter(&self) -> HtmlConverter {
            let mut env = Environment::create_default(self.options.clone());
            if self.tables {
                env.add_converter(TableConverter);
            }
            HtmlConverter::with_environment(env)
        }
    }

    /// Register the application-scoped `HtmlConverter` singleton.
    ///
    /// ```
    /// use laravel::Application;
    /// use laravel_rust_html_to_markdown::laravel::HtmlToMarkdownServiceProvider;
    /// let _builder = Application::configure().with_providers(|providers| {
    ///     providers.add(HtmlToMarkdownServiceProvider);
    /// });
    /// ```
    pub struct HtmlToMarkdownServiceProvider;

    impl ServiceProvider for HtmlToMarkdownServiceProvider {
        fn config(&self, config: &mut Config, _: &Env) {
            if config.get::<HtmlToMarkdownConfig>().is_none() {
                config.set(HtmlToMarkdownConfig::default());
            }
        }

        fn register(&self, app: &mut Registrar) {
            app.singleton(|app| async move {
                Ok(app
                    .config()
                    .get::<HtmlToMarkdownConfig>()
                    .cloned()
                    .unwrap_or_default()
                    .converter())
            });
        }
    }
}

pub use laravel::{HtmlToMarkdownConfig, HtmlToMarkdownServiceProvider};
