#![no_main]

use laravel_rust_html_to_markdown_core::{
    Configuration, Environment, HeaderStyle, HtmlConverter, PreserveComments,
    converters::TableConverter,
};
use libfuzzer_sys::fuzz_target;
use std::sync::LazyLock;

static DEFAULT_CONVERTER: LazyLock<HtmlConverter> = LazyLock::new(|| {
    let mut config = Configuration::default();
    config.max_input_bytes = Some(128 * 1024);
    config.max_depth = 256;
    HtmlConverter::with_environment(Environment::create_default(config))
});

static TABLE_AND_STRICT_CONVERTER: LazyLock<HtmlConverter> = LazyLock::new(|| {
    let mut config = Configuration::default();
    config.set_header_style(HeaderStyle::Atx);
    config.set_option("strip_tags", false);
    config.set_option("remove_nodes", "script style");
    config.set_preserve_comments(PreserveComments::All);
    config.max_input_bytes = Some(128 * 1024);
    config.max_depth = 256;
    let mut env = Environment::create_default(config);
    env.add_converter(TableConverter::default());
    HtmlConverter::with_environment(env)
});

static STRIP_TAGS_CONVERTER: LazyLock<HtmlConverter> = LazyLock::new(|| {
    let mut config = Configuration::default();
    config.set_option("strip_tags", true);
    config.set_option("strip_placeholder_links", true);
    config.set_option("use_autolinks", false);
    config.max_input_bytes = Some(128 * 1024);
    config.max_depth = 256;
    HtmlConverter::with_environment(Environment::create_default(config))
});

fuzz_target!(|data: &[u8]| {
    if data.len() > 64 * 1024 {
        return;
    }
    let html = String::from_utf8_lossy(data);
    let _ = DEFAULT_CONVERTER.convert(&html);
    let _ = TABLE_AND_STRICT_CONVERTER.convert(&html);
    let _ = STRIP_TAGS_CONVERTER.convert(&html);
});
