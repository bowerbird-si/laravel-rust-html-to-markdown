//! Convert a short article with League-compatible defaults.

use laravel_rust_html_to_markdown::{HtmlConverter, HtmlToMarkdownError};

fn main() -> Result<(), HtmlToMarkdownError> {
    let html = "<h1>Field notes</h1><p>Bring a <strong>pencil</strong>.</p>";
    let markdown = HtmlConverter::new().convert(html)?;
    assert_eq!(markdown, "Field notes\n===========\n\nBring a **pencil**.");
    println!("{markdown}");
    Ok(())
}
