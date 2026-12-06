# Migrating from PHP

Map Laravel Markdown configuration, its view engines, and its facade to Rust, then check the differences before migrating templates.

## Before and after

PHP (`graham-campbell/markdown`):

```php
// Controller / service
$html = Markdown::convert('# Heading')->getContent();

// Blade view
@markdown($summary)
@markdown
    ## Terms
    Read the **whole document**.
@endmarkdown
```

Rust (`laravel-rust-markdown`):

```rust
use laravel_rust_markdown::Markdown;

let html = Markdown::convert(&app, "# Heading").await?.into_content();
```

```blade
{{-- Oxblade view (.blade.html) --}}
{{ markdown(summary) }}
@markdown
    ## Terms

    Read the **whole document**.
@endmarkdown
```

## API and directive mapping

| PHP | Rust |
| --- | --- |
| `Markdown::convert($text)->getContent()` | `Markdown::convert(&app, text).await?.content()` |
| `$result->getDocument()` | `result.document()` |
| `config('markdown')` | `MarkdownConfig` in the application's typed configuration |
| `CommonMarkDirective::render($text)` | `directive.render(text)?` |
| `@markdown ... @endmarkdown` | `@markdown ... @endmarkdown` |
| `@markdown($text)` | `{{ markdown(text) }}` |
| `view('article', $data)` | Laravel for Rust's view finder, with `.md`, `.md.blade.html`, or `.md.blade.php` |
| `$environment->addRenderer(..., 10)` | `environment.add_renderer(kind, renderer, 10)` |

For example, PHP's `Markdown::convert('# Heading')->getContent()` becomes
`Markdown::convert(&app, "# Heading").await?.into_content()`. Both produce `<h1>Heading</h1>` followed by a newline.

## Configuration

| Setting | Default and use |
| --- | --- |
| `views` | `true`. Disable view integration without removing the converter, directive, compiler, or environment from the container. |
| `extensions` | `CommonMarkCore` and `Table`. Add GFM, footnotes, smart punctuation, or heading permalinks explicitly. |
| `renderer` | A newline for block, inner, and soft-break separators. |
| `commonmark` | Both emphasis markers enabled, with `-`, `+`, and `*` as bullet markers. |
| `html_input` / `allow_unsafe_links` | Strip raw HTML and allow unsafe links. Explicitly block unsafe links for untrusted input. |
| `slug_normalizer` | Up to 255 Unicode characters before suffixing, with an empty prefix and uniqueness within the document. |
| `max_nesting_level` | Unlimited soft block nesting by default. Rust also has a hard AST depth bound and optional input byte limit. |
| `max_delimiters_per_line` | Unlimited by default. If configured, Rust fails on an over-budget source line instead of silently leaving delimiters literal. |
| `table.max_autocompleted_cells` | 10,000 per table. Omit the first row that exceeds this budget and subsequent body rows. Comrak’s separate parser-wide cap still applies. |

Use `Environment::add_extension` for custom registrations or `MarkdownExtensions` in the Laravel app configuration. A higher renderer priority runs first. Built-in renderers use priority 0, and the GFM raw HTML filter uses 50. Return `Ok(None)` to fall through, or use `render_default_with_attribute` to decorate just the current element before delegating. The task marker is the first inline child of a task item's paragraph, so an ordinary item with a nested task list is not itself a task.

League’s `slug_normalizer.reserved` maps to the Rust list of already-normalized slugs. Reserve the slug before `heading_permalink.id_prefix` is applied. Use `heading_permalink.id_prefix` and `fragment_prefix` to prefix HTML anchors. Rust’s `slug_normalizer.prefix` is applied before normalization. It corresponds to the League normalizer’s context argument, not a PHP config key.

## Deliberate differences

- **Inline Blade.** oxblade cannot use the same name for a block and inline directive. Use `{{ markdown(text) }}` for an expression. The block rejects a bare deferred `@parent`.
- **Compound Blade views.** Bind your configured `BladeEngine` in the container if you already manage its registration, or use `MarkdownBlade` in place of a separate stock `BladeServiceProvider` for these suffixes. Its factory builds one Blade engine for ordinary and compound views. oxblade-laravel 0.3.4 does not expose the engine from its provider, and its provider-specific boot hooks do not run on the factory path. Configure helpers, directives and options on the factory’s engine and namespaces through Laravel’s view configuration.
- **PHP views.** Laravel for Rust does not execute PHP. Convert `.md.php` files to plain Markdown or a supported Blade template.
- **Configuration publishing.** Set `MarkdownConfig` in the app. There is no Artisan `vendor:publish` command or Lumen setup.
- **CommonMark delimiters.** Only the standard unordered list markers can be selected. With strong emphasis disabled, `***x***` renders as `<em>**x**</em>` instead of literal `***x***`. Keep both emphasis modes enabled if you depend on PHP's mixed-run parsing.
- **Soft nesting.** Rust leaves headings, thematic breaks, quotes and lists as text at the supported depth boundary. Comrak can still recognize fenced code, indented code, raw HTML blocks, tables and footnote definitions where PHP suppresses those block starts. It also does not model League’s depth check on an already-open paragraph that a new block would interrupt.
- **Delimiter budgets.** League charges eligible delimiter runs during inline parsing and ignores later runs when the budget is spent. Rust counts potential delimiter bytes, including in literal regions, and returns `MarkdownError::DelimiterLimitExceeded` before parsing if the line exceeds the setting.
- **Anonymous footnotes.** Named notes use their explicit labels. For `^[...]`, Comrak generates numbered IDs such as `__inline_1` and parses markup in the note. League uses slugs derived from the text and renders the note body literally.
- **Unsafe link filtering.** Rust also blocks obfuscated unsafe schemes that PHP leaves percent-encoded, including a leading encoded space or embedded encoded ASCII controls.

See [Security and limits](security.md) for safety settings, or [the parity matrix](https://github.com/bowerbird-si/laravel-rust-markdown/blob/main/parity.toml) for exact evidence.

## Next steps

- [Getting started](getting-started.md) — install the crate, register `MarkdownServiceProvider`, and wire Oxblade views.
- [Cookbook](cookbook.md) — tested recipes for documents, bounds, and shared Blade engines.
- [Security and limits](security.md) — unsafe links, raw HTML, and resource ceilings.
- [Troubleshooting](troubleshooting.md) — `MarkdownError` variants and common migration pitfalls.
