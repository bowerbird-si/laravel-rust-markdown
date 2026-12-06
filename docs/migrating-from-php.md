# Migrating from PHP

Map Laravel Markdown configuration, its view engines, and its facade to Rust, then check the differences before migrating templates.

| PHP | Rust |
| --- | --- |
| `Markdown::convert($text)->getContent()` | `Markdown::convert(&app, text).await?.content()` |
| `$result->getDocument()` | `result.document()` |
| `config('markdown')` | `MarkdownConfig` in the application's typed configuration |
| `CommonMarkDirective::render($text)` | `directive.render(text)?` |
| `@markdown ... @endmarkdown` | `@markdown ... @endmarkdown` |
| `@markdown($text)` | `{{ markdown($text) }}` |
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
| `max_nesting_level` | Unlimited soft container nesting by default. Rust also has a hard AST depth bound and optional input byte limit. |

Use `Environment::add_extension` for custom registrations or `MarkdownExtensions` in the Laravel app configuration. A higher renderer priority runs first. Return `Ok(None)` to fall through, or use `render_default_with_attribute` to decorate just the current element before delegating. The task marker is the first inline child of a task item's paragraph, so an ordinary item with a nested task list is not itself a task.

## Deliberate differences

- **Inline Blade.** oxblade cannot use the same name for a block and inline directive. Use `{{ markdown($text) }}` for an expression. The block rejects a bare deferred `@parent`.
- **PHP views.** Laravel for Rust does not execute PHP. Convert `.md.php` files to plain Markdown or a supported Blade template.
- **Configuration publishing.** Set `MarkdownConfig` in the app. There is no Artisan `vendor:publish` command or Lumen setup.
- **CommonMark delimiters.** Only the standard unordered list markers can be selected. With strong emphasis disabled, `***x***` renders as `<em>**x**</em>` instead of literal `***x***`. Keep both emphasis modes enabled if you depend on PHP's mixed-run parsing.
- **Unsafe link filtering.** Rust also blocks obfuscated unsafe schemes that PHP leaves percent-encoded, including a leading encoded space or embedded encoded ASCII controls.

See [Security and limits](security.md) for safety settings, or [the parity matrix](../parity.toml) for exact evidence.
