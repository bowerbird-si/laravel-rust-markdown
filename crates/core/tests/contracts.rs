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
fn hard_depth_ceiling_on_two_mib_worker() -> Result<(), Box<dyn std::error::Error>> {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| -> Result<(), MarkdownError> {
            let converter = MarkdownConverter::new(Environment::new(MarkdownConfig {
                max_parse_depth: usize::MAX,
                ..Default::default()
            }));
            // A paragraph and a text node occupy the last two levels below the document.
            for quotes in [510, 511] {
                let source = format!("{}bottom", "> ".repeat(quotes));
                if quotes == 510 {
                    let rendered = converter.convert(&source)?;
                    assert_eq!(rendered.content().matches("<blockquote>").count(), quotes);
                    assert!(rendered.content().contains("<p>bottom</p>"));
                    drop(rendered);
                } else {
                    assert!(matches!(
                        converter.convert(&source),
                        Err(MarkdownError::NestingLimitExceeded)
                    ));
                }
            }
            Ok(())
        })?
        .join()
        .map_err(|_| "worker panicked")??;
    Ok(())
}

struct Fixed(&'static str);

impl laravel_rust_markdown_core::NodeRenderer for Fixed {
    fn render(
        &self,
        _: &laravel_rust_markdown_core::NodeRef<'_>,
        _: &mut laravel_rust_markdown_core::RenderContext<'_, '_>,
    ) -> Result<Option<String>, MarkdownError> {
        Ok(Some(self.0.into()))
    }
}

#[test]
fn priorities_interleave_with_core_and_raw_html_filter() -> Result<(), MarkdownError> {
    use laravel_rust_markdown_core::HtmlInput;

    for (priority, heading, raw) in [
        (-10, "<h1>x</h1>\n", "&lt;script>x&lt;/script>\n"),
        (10, "custom\n", "&lt;script>x&lt;/script>\n"),
        (100, "custom\n", "custom\n"),
    ] {
        let mut env = Environment::new(MarkdownConfig {
            html_input: HtmlInput::Allow,
            ..Default::default()
        });
        env.add_extension(Extension::DisallowedRawHtml);
        for kind in [NodeKind::Heading, NodeKind::HtmlBlock, NodeKind::HtmlInline] {
            env.add_renderer(kind, Arc::new(Fixed("custom")), priority);
        }
        let converter = MarkdownConverter::new(env);
        assert_eq!(converter.convert("# x")?.content(), heading);
        assert_eq!(converter.convert("<script>x</script>")?.content(), raw);
        let inline = if priority == 100 {
            "<p>x customycustom</p>\n"
        } else {
            "<p>x &lt;script>y&lt;/script></p>\n"
        };
        assert_eq!(converter.convert("x <script>y</script>")?.content(), inline);
    }
    Ok(())
}

#[test]
fn missing_core_extension_has_no_core_renderer() {
    let c = MarkdownConverter::new(Environment::new(MarkdownConfig {
        extensions: vec![Extension::Table],
        ..Default::default()
    }));
    assert!(
        matches!(c.convert("# heading"), Err(MarkdownError::Render(message)) if message.contains("Document"))
    );
}

#[test]
fn custom_renderer_recursion_is_bounded() -> Result<(), Box<dyn std::error::Error>> {
    use laravel_rust_markdown_core::{NodeRef, NodeRenderer, RenderContext};
    struct Reenter;
    impl NodeRenderer for Reenter {
        fn render(
            &self,
            node: &NodeRef<'_>,
            context: &mut RenderContext<'_, '_>,
        ) -> Result<Option<String>, MarkdownError> {
            context.render_default(node).map(Some)
        }
    }

    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            let mut env = Environment::builder();
            env.add_renderer(NodeKind::BlockQuote, Arc::new(Reenter), 10);
            let converter = MarkdownConverter::new(env);
            let render = |depth: usize| converter.convert(&format!("{}x", "> ".repeat(depth)));
            assert!(render(32).is_ok());
            assert!(matches!(render(33), Err(MarkdownError::NestingLimitExceeded)));
        })?
        .join()
        .map_err(|_| "worker panicked")?;
    Ok(())
}
