//! Rust-specific API and resource contracts.

use std::{collections::BTreeSet, sync::Arc};

use laravel_rust_markdown_core::{
    CommonMarkDirective, Environment, Extension, MarkdownConfig, MarkdownConverter, MarkdownError, NodeKind,
    SlugNormalizerConfig, SlugUniqueness,
};

#[test]
fn depth_and_input_limits() -> Result<(), MarkdownError> {
    let config = MarkdownConfig {
        max_nesting_level: 1,
        max_parse_depth: 8,
        max_input_bytes: Some(100),
        ..Default::default()
    };
    let converter = MarkdownConverter::new(Environment::new(config));
    assert!(matches!(
        converter.convert(&"> ".repeat(20)),
        Err(MarkdownError::NestingLimitExceeded)
    ));
    assert!(matches!(
        converter.convert(&"é".repeat(51)),
        Err(MarkdownError::InputTooLarge)
    ));
    assert_eq!(
        converter.convert("> > x")?.content(),
        "<blockquote>\n<p>&gt; x</p>\n</blockquote>\n"
    );
    Ok(())
}

#[test]
fn document_outlives_converter() -> Result<(), MarkdownError> {
    let result = MarkdownConverter::default().convert("# A *heading*\n\nBody")?;
    let heading = result
        .document()
        .blocks()
        .next()
        .ok_or_else(|| MarkdownError::Render("missing heading".into()))?;
    assert_eq!(heading.kind(), NodeKind::Heading);
    assert_eq!(heading.heading_level(), Some(1));
    assert_eq!(heading.text(), "A heading");
    assert_eq!(result.as_ref(), result.to_string());
    Ok(())
}

#[test]
fn slug_allocation_is_shared_across_threads() -> Result<(), MarkdownError> {
    let c = MarkdownConfig {
        slug_normalizer: SlugNormalizerConfig {
            unique: SlugUniqueness::Environment,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut env = Environment::new(c);
    env.add_extension(Extension::HeadingPermalink);
    let converter = Arc::new(MarkdownConverter::new(env));
    let handles: Vec<_> = (0..16)
        .map(|_| {
            let converter = Arc::clone(&converter);
            std::thread::spawn(move || converter.convert("# Repeated").map(|html| html.into_content()))
        })
        .collect();
    let rendered = handles
        .into_iter()
        .map(|handle| {
            handle
                .join()
                .map_err(|_| MarkdownError::Render("thread failed".into()))?
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    assert_eq!(rendered.len(), 16);
    Ok(())
}

#[test]
fn adjust_preserves_bailout_endings_and_php_trim() {
    assert_eq!(
        CommonMarkDirective::adjust("  foo\rbar\r\n  "),
        "  foo\rbar\r\n  "
    );
    assert_eq!(CommonMarkDirective::adjust("foo\rbar\r\n"), "foo\nbar\n");
    assert_eq!(CommonMarkDirective::adjust("\0\x0bfoo\r\0\x0b"), "foo\n");
    assert_eq!(CommonMarkDirective::adjust("  foo\r  \x0c"), "  foo\n  \x0c");
}

#[test]
fn accepts_nesting_below_hard_limit_without_a_large_thread_stack() -> Result<(), MarkdownError> {
    let source = format!("{}bottom", "> ".repeat(254));
    let out = MarkdownConverter::default().convert(&source)?;
    assert_eq!(out.content().matches("<blockquote>").count(), 254);
    Ok(())
}
