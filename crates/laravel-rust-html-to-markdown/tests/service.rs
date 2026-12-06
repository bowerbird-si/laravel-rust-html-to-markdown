//! Exercise the real Laravel configuration and application container.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

use laravel::Application;
use laravel_rust_html_to_markdown::{
    HeaderStyle, HtmlConverter, HtmlToMarkdownConfig, HtmlToMarkdownError, HtmlToMarkdownServiceProvider,
};

#[tokio::test]
async fn provider_loads_section_and_shares_converter() -> Result<(), HtmlToMarkdownError> {
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(HtmlToMarkdownServiceProvider);
        })
        .with_config(|config, _| {
            let section = config.section_mut::<HtmlToMarkdownConfig>();
            section.options.set_header_style(HeaderStyle::Atx);
            section.tables = true;
        })
        .create();
    let service = app.resolve::<HtmlConverter>().await;
    assert_eq!(
        service.convert("<h1>Oak</h1><table><tr><th>Age</th></tr></table>")?,
        "# Oak\n\n| Age |\n|---|"
    );
    let again = app.resolve::<HtmlConverter>().await;
    assert!(std::ptr::eq(&*service, &*again));
    Ok(())
}
