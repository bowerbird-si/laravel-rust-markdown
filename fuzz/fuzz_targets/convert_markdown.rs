#![no_main]

use laravel_rust_markdown_core::{
    CommonMarkDirective, Environment, Extension, HtmlInput, MarkdownConfig, MarkdownConverter,
};
use libfuzzer_sys::fuzz_target;
use std::sync::{Arc, LazyLock};

static DEFAULT_CONVERTER: LazyLock<MarkdownConverter> = LazyLock::new(|| {
    let config = MarkdownConfig {
        max_input_bytes: Some(64 * 1024),
        max_parse_depth: 128,
        ..Default::default()
    };
    MarkdownConverter::new(Environment::new(config))
});

static STRICT_GFM_CONVERTER: LazyLock<Arc<MarkdownConverter>> = LazyLock::new(|| {
    let config = MarkdownConfig {
        html_input: HtmlInput::Strip,
        allow_unsafe_links: false,
        max_nesting_level: 32,
        max_parse_depth: 128,
        max_input_bytes: Some(64 * 1024),
        extensions: vec![
            Extension::CommonMarkCore,
            Extension::GithubFlavoredMarkdown,
            Extension::SmartPunct,
            Extension::Footnote,
            Extension::HeadingPermalink,
        ],
        ..Default::default()
    };
    Arc::new(MarkdownConverter::new(Environment::new(config)))
});

static ESCAPE_CONVERTER: LazyLock<MarkdownConverter> = LazyLock::new(|| {
    let config = MarkdownConfig {
        html_input: HtmlInput::Escape,
        allow_unsafe_links: false,
        max_parse_depth: 128,
        max_input_bytes: Some(64 * 1024),
        extensions: vec![
            Extension::CommonMarkCore,
            Extension::Table,
            Extension::DisallowedRawHtml,
        ],
        ..Default::default()
    };
    MarkdownConverter::new(Environment::new(config))
});

static ALLOW_TAGFILTER_CONVERTER: LazyLock<MarkdownConverter> = LazyLock::new(|| {
    let config = MarkdownConfig {
        html_input: HtmlInput::Allow,
        allow_unsafe_links: false,
        max_parse_depth: 128,
        max_input_bytes: Some(64 * 1024),
        extensions: vec![
            Extension::CommonMarkCore,
            Extension::Table,
            Extension::DisallowedRawHtml,
        ],
        ..Default::default()
    };
    MarkdownConverter::new(Environment::new(config))
});

static DIRECTIVE: LazyLock<CommonMarkDirective> =
    LazyLock::new(|| CommonMarkDirective::new(Arc::clone(&STRICT_GFM_CONVERTER)));

fuzz_target!(|data: &[u8]| {
    if data.len() > 64 * 1024 {
        return;
    }
    let markdown = String::from_utf8_lossy(data);
    let _ = DEFAULT_CONVERTER.convert(&markdown);
    let _ = STRICT_GFM_CONVERTER.convert(&markdown);
    let _ = ESCAPE_CONVERTER.convert(&markdown);
    let _ = ALLOW_TAGFILTER_CONVERTER.convert(&markdown);
    let _ = DIRECTIVE.render(&markdown);
});
