# Troubleshooting

Look up every `MarkdownError` variant and resolve common issues with Oxblade directives, compound views, unsafe links, symlinks, and depth limits.

## Error reference

`MarkdownConverter::convert`, `Markdown::convert`, and view compilation return `Result<_, MarkdownError>`. The enum is `#[non_exhaustive]`.

| Variant | Message | Cause | Fix |
| --- | --- | --- | --- |
| `InputTooLarge` | `Markdown input exceeds the byte limit` | UTF-8 input length exceeded `MarkdownConfig.max_input_bytes`. | Reject oversized payloads upstream or raise `max_input_bytes`. |
| `DelimiterLimitExceeded` | `Markdown line exceeds the delimiter limit` | A physical source line exceeded `max_delimiters_per_line` potential delimiter bytes (`*`, `_`, `~`, `'`, `"`). | Raise `max_delimiters_per_line`, leave it unlimited, or reject adversarial input. |
| `NestingLimitExceeded` | `Markdown exceeds the hard nesting limit` | Parsed AST exceeded `max_parse_depth` (default `256`, ceiling `512`), or a custom `NodeRenderer` nested more than 32 callbacks. | Reject deeply nested input, adjust `max_parse_depth`, or flatten custom renderer recursion. |
| `Render(message)` | `Markdown rendering failed: <message>` | An extension, Blade engine, or directive failed during rendering. | Inspect the inner message for template, helper, or custom renderer failures. |
| `ViewNotFound(name)` | `Markdown view not found: <name>` | The view does not exist in configured view roots, uses an invalid path, or traverses a symlinked root/file. | Verify the view name, namespace root, and that neither the root nor view file is a symlink. |
| `Configuration(message)` | `Markdown configuration failed: <message>` | Application config or container binding could not be loaded. | Ensure `MarkdownServiceProvider` is registered and `MarkdownConfig` / `MarkdownBlade` are valid. |
| `Io(error)` | `Markdown view I/O failed: <error>` | Reading a view source or writing a compiled view failed (including symlinked cache directories or missing write permissions). | Check directory permissions and ensure the compiled cache path contains no symlinks. |

## `@markdown($text)` fails to compile in Oxblade

**Symptom:** Calling `@markdown(summary)` inline in a `.blade.html` view fails with a template parse or compile error.

**Cause:** Oxblade cannot register the same directive name as both a block directive and an inline directive. Also, `@markdown ... @endmarkdown` rejects a bare deferred `@parent`.

**Fix:** Use `{{ markdown(summary) }}` for inline expressions and `@markdown ... @endmarkdown` for multi-line blocks.

## Compound `.md.blade.html` views do not see my app's Blade helpers

**Symptom:** Custom helpers, directives, or components registered on `BladeServiceProvider` are missing when rendering a `.md.blade.html` view.

**Cause:** The application has not booted yet, or there is no container binding for `BladeEngine`. The stock `BladeServiceProvider` binds it when its factory returns a `BladeEngine`, and Markdown resolves it at boot.

**Fix:** Configure `MarkdownBlade::new(|_| ...)` in `with_config` to build one shared `BladeEngine` for both ordinary and compound views, or bind your `Arc<BladeEngine>` directly in the container with `services.instance_as(engine)` and attach it via `with_views`. See [Getting started](getting-started.md#laravel-and-blade) and [Cookbook](cookbook.md#bound-blade-engine).

## Unsafe links (`javascript:`) are still rendered by default

**Symptom:** Links such as `[click](javascript:alert(1))` keep their `href` attribute in converted HTML.

**Cause:** Matching `graham-campbell/markdown` and `league/commonmark`, `MarkdownConfig::default()` strips raw HTML (`HtmlInput::Strip`) but sets `allow_unsafe_links: true`.

**Fix:** Set `allow_unsafe_links: false` in `MarkdownConfig` for all user-authored Markdown (unsafe links then render without `href`, and unsafe images get an empty `src`). If you enable `HtmlInput::Allow`, sanitize the rendered HTML with [`laravel-rust-purifier`](https://oss.bowerbird.si/purifier/). See [Security and limits](security.md).

## `ViewNotFound` or `Io` error when compiling `.md` views

**Symptom:** A `.md` or `.md.blade.html` view exists on disk, yet rendering fails with `MarkdownError::ViewNotFound` or `MarkdownError::Io`.

**Cause:** The compiler confines file access to configured view roots and explicitly refuses symlinks in view roots, view files, cache directories, and cache entries.

**Fix:** Store view files and the compiled cache directory under regular directories without symlinks, and confirm the process has write permission to `MarkdownViewConfig.compiled_directory`.

## `NestingLimitExceeded` vs. `max_nesting_level`

**Symptom:** Deeply nested blockquotes or lists return `MarkdownError::NestingLimitExceeded` instead of flattening to text, or `max_nesting_level` does not cap AST memory.

**Cause:** `max_nesting_level` is League's soft formatting limit that flattens supported block starts into literal text; it is **not** a resource bound. `max_parse_depth` (default `256`, hard ceiling `512`) is the hard AST depth bound that returns `NestingLimitExceeded` before rendering.

**Fix:** Set both `max_input_bytes` and `max_parse_depth` for untrusted Markdown, and treat `max_nesting_level` only as a formatting preference.

## `DelimiterLimitExceeded` triggers inside code or escaped text

**Symptom:** A line containing many `*`, `_`, `~`, `'`, or `"` characters inside a code span or escaped text fails with `MarkdownError::DelimiterLimitExceeded`.

**Cause:** When `max_delimiters_per_line` is finite, Rust counts all potential delimiter bytes on each physical input line before Comrak runs (unlike League's parser-side budget that silently ignores surplus delimiters).

**Fix:** Leave `max_delimiters_per_line` unlimited if your users write dense code lines, or set a generous ceiling paired with `max_input_bytes`.

## Memory grows over time with `SlugUniqueness::Environment`

**Symptom:** A long-running web process consumes steadily increasing memory when rendering heading permalinks across many requests.

**Cause:** `SlugUniqueness::Environment` retains every issued heading slug (including suffixed duplicates) for the lifetime of the shared `Environment`.

**Fix:** Keep the default `SlugUniqueness::Document` scope for long-running services handling user-authored Markdown.

## `.md.php` templates fail to render

**Symptom:** Migrated views ending in `.md.php` return an error.

**Cause:** Laravel for Rust does not execute PHP templates.

**Fix:** Convert `.md.php` files to plain `.md` views or `.md.blade.html` Oxblade views.

## Next steps

- [Getting started](getting-started.md) — install the crate, register `MarkdownServiceProvider`, and render views.
- [Cookbook](cookbook.md) — tested recipes for documents, limits, Oxblade views, and shared engines.
- [Migrating from PHP](migrating-from-php.md) — map `graham-campbell/markdown` config and directives to Rust.
- [Security and limits](security.md) — unsafe link filtering, raw HTML rules, and resource ceilings.
