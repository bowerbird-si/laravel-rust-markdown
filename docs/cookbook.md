# Cookbook

Test-backed recipes for converting CommonMark, inspecting parsed documents, enforcing resource limits, and sharing Blade engines in Laravel for Rust.

Every recipe below follows the compiled tests in [`examples/quickstart.rs`](https://github.com/bowerbird-si/laravel-rust-markdown/blob/main/crates/laravel-rust-markdown/examples/quickstart.rs), [`crates/core/tests/contracts.rs`](https://github.com/bowerbird-si/laravel-rust-markdown/blob/main/crates/core/tests/contracts.rs), and [`tests/integration.rs`](https://github.com/bowerbird-si/laravel-rust-markdown/blob/main/crates/laravel-rust-markdown/tests/integration.rs).

## Convert CommonMark and inspect the parsed document {#inspect-document}

Every `convert` call returns a result holding both the rendered HTML and a read-only `Document` that outlives the converter, so you can extract headings or metadata without parsing twice:

```rust
use laravel_rust_markdown::{MarkdownConverter, MarkdownError, NodeKind};

fn inspect_heading() -> Result<(), MarkdownError> {
    let result = MarkdownConverter::default().convert("# A *heading*\n\nBody")?;
    let heading = result
        .document()
        .blocks()
        .next()
        .ok_or_else(|| MarkdownError::Render("missing heading".into()))?;

    assert_eq!(heading.kind(), NodeKind::Heading);
    assert_eq!(heading.heading_level(), Some(1));
    assert_eq!(heading.text(), "A heading");
    assert_eq!(result.content(), "<h1>A <em>heading</em></h1>\n<p>Body</p>\n");
    Ok(())
}
```

## Configure Laravel with `MarkdownBlade` and safe defaults {#laravel-safe-defaults}

Register `MarkdownServiceProvider`, configure `MarkdownBlade` so ordinary and compound views share one Blade engine, and turn off unsafe links with a byte cap for user-authored content:

```rust
use laravel::Application;
use laravel_rust_markdown::{
    Markdown, MarkdownConfig, MarkdownError, MarkdownServiceProvider, laravel::MarkdownBlade,
};
use oxblade_laravel::BladeEngine;

async fn convert_user_markdown(input: &str) -> Result<String, MarkdownError> {
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(MarkdownServiceProvider);
        })
        .with_config(|config, _| {
            config.set(MarkdownBlade::new(|_| BladeEngine::new()));
            config.set(MarkdownConfig {
                allow_unsafe_links: false,
                max_input_bytes: Some(128 * 1024),
                ..Default::default()
            });
        })
        .create();

    Ok(Markdown::convert(&app, input).await?.into_content())
}
```

## Enforce hard byte/depth limits alongside soft nesting {#resource-limits}

Combine `max_input_bytes` (UTF-8 byte length) and `max_parse_depth` (hard AST limit) with `max_nesting_level` (soft block flattening) on `MarkdownConfig`:

```rust
use laravel_rust_markdown::{Environment, MarkdownConfig, MarkdownConverter, MarkdownError};

fn enforce_limits() -> Result<(), MarkdownError> {
    let config = MarkdownConfig {
        max_nesting_level: 1,
        max_parse_depth: 8,
        max_input_bytes: Some(100),
        ..Default::default()
    };
    let converter = MarkdownConverter::new(Environment::new(config));

    // Hard AST depth limit fails before rendering.
    assert!(matches!(
        converter.convert(&"> ".repeat(20)),
        Err(MarkdownError::NestingLimitExceeded)
    ));

    // UTF-8 byte limit rejects oversized input (51 two-byte chars = 102 bytes).
    assert!(matches!(
        converter.convert(&"é".repeat(51)),
        Err(MarkdownError::InputTooLarge)
    ));

    // Soft nesting flattens the nested quote into literal text.
    assert_eq!(
        converter.convert("> > x")?.content(),
        "<blockquote>\n<p>&gt; x</p>\n</blockquote>\n"
    );
    Ok(())
}
```

## Render `.md.blade.html` views and Blade directives {#blade-views}

Save compound Markdown views as `resources/views/<name>.md.blade.html` to evaluate Blade variables before Markdown conversion, or embed Markdown inside regular `.blade.html` templates:

```blade
{{-- resources/views/article.md.blade.html --}}
# {{ title }}

Published by **{{ author }}**.
```

```blade
{{-- resources/views/page.blade.html --}}
<section>
    {{ markdown(summary) }}

    @markdown
        ## Notes

        Rendered through the application's shared `MarkdownConverter`.
    @endmarkdown
</section>
```

## Share a container-bound `Arc<BladeEngine>` with compound views {#bound-blade-engine}

If your application builds and binds its own `Arc<BladeEngine>` (for example, to register custom Blade helpers) instead of using `MarkdownBlade`, register the instance in `with_services` and attach it in `with_views`:

```rust
use std::sync::Arc;

use laravel::Application;
use laravel_rust_markdown::MarkdownServiceProvider;
use oxblade::value::Value;
use oxblade_laravel::BladeEngine;

async fn share_bound_engine(views_dir: std::path::PathBuf) -> Result<String, String> {
    let engine = Arc::new(
        BladeEngine::new().helper("greeting", Arc::new(|_| Ok(Value::string("Bound engine")))),
    );
    let registered = Arc::clone(&engine);

    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(MarkdownServiceProvider);
        })
        .with_services(move |services| {
            services.instance_as(registered);
        })
        .with_views(move |config, _| {
            config.namespace("sample", views_dir).engine("blade.html", engine);
        })
        .create();

    app.boot().await.map_err(|err| err.to_string())?;
    app.scope(async || {
        laravel::view::view("sample::bound", ())
            .render()
            .map_err(|err| err.to_string())
            .map(|html| html.into_string())
    })
    .await
}
```

## Next steps

- [Getting started](getting-started.md) — install the crate and render your first Markdown document.
- [Migrating from PHP](migrating-from-php.md) — map `graham-campbell/markdown` config, facade calls, and directives.
- [Security and limits](security.md) — unsafe link filtering, raw HTML rules, and slug memory bounds.
- [Troubleshooting](troubleshooting.md) — `MarkdownError` lookup table and common Blade/compiler fixes.
