# Getting started

Install the crate, convert a Markdown string to HTML, then connect the same converter to your Laravel application and its Blade views.

Use Rust 1.99 or later.

```sh
cargo add laravel-rust-markdown
```

```rust
use laravel_rust_markdown::{Markdown, MarkdownError};

fn main() -> Result<(), MarkdownError> {
    let html = Markdown::convert_default("# Hello\n\nA **CommonMark** document.")?;
    print!("{html}");
    Ok(())
}
```

The example renders a heading and a paragraph. The returned value also owns a read-only document. Call `document().blocks()` to inspect its blocks without parsing the input again. Use the `laravel-rust-markdown-core` crate if you do not need framework integration.

## Laravel and Blade

Add `MarkdownServiceProvider` to your provider list. Set `MarkdownBlade` to build one configured Blade engine for both ordinary and compound Markdown views. If you only need the directive or helper in ordinary Blade views, you can keep oxblade-laravel’s stock provider instead.

```rust
use laravel::Application;
use laravel_rust_markdown::{MarkdownConfig, MarkdownServiceProvider, laravel::MarkdownBlade};
use oxblade_laravel::BladeEngine;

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
```

Use `Markdown::convert(&app, input).await?` to share those settings outside a template.

## Recipe: render an article with template data

Save this view as `resources/views/article.md.blade.html`.

```blade
# {{ title }}

Published by **{{ author }}**.
```

Render `article` through Laravel's existing view finder and pass `title` and `author` as view data. The engine evaluates Blade first and parses its rendered text as Markdown. For plain `.md` views, template data is not interpolated. The compiler stores the generated HTML under a hash in the application's compiled directory.

Inside an ordinary Blade view, render a Markdown field with `{{ markdown(text) }}` or write a block.

```blade
@markdown
    ## Terms

    Read the **whole document**.
@endmarkdown
```

Heading IDs are unique within each document by default. Keep that setting for a long-lived shared converter. Environment-wide uniqueness remembers every issued slug for the life of the environment and has no memory bound.

## Next steps

- [Cookbook](cookbook.md) — tested recipes for `Document` inspection, resource limits, Blade views, and shared engines.
- [Migrating from PHP](migrating-from-php.md) — translate `graham-campbell/markdown` configuration, directives, and extensions.
- [Security and limits](security.md) — configure `allow_unsafe_links`, `html_input`, and depth/byte limits for untrusted Markdown.
- [Troubleshooting](troubleshooting.md) — look up `MarkdownError` variants and fix Blade, symlink, and limit issues.
