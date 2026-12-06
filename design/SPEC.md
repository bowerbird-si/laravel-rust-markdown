# `laravel-rust-markdown` specification

`laravel-rust-markdown` is a Rust port of [`graham-campbell/markdown`](https://github.com/GrahamCampbell/Laravel-Markdown) (`v16.1.0`, commit `2f951f7cba4f2ab6af75b4b2821e93a81f6a70c0`, MIT), providing CommonMark Markdown rendering, configuration, indentation-normalizing block directives, and Laravel for Rust / `oxblade` view integration.

## 1. Crate layout

| Crate | Path | Responsibility |
| --- | --- | --- |
| `laravel-rust-markdown-core` | `crates/core` | Framework-free CommonMark/GFM configuration, `Environment`, `MarkdownConverter`, `RenderedContent`, `CommonMarkDirective`, `SlugNormalizer`, extensions, and priority-ordered custom HTML `NodeRenderer` hooks |
| `laravel-rust-markdown` | `crates/laravel-rust-markdown` | Public facade crate re-exporting core, application-bound `Markdown` facade, `blade` (`oxblade` `@markdown ... @endmarkdown` directive, `{{ markdown(...) }}` helper, `CommonMarkCompiler`, `BladeCommonMarkEngine`, Markdown view finder), and `laravel` (`MarkdownServiceProvider` + config loading) |

Both crates enforce `#![forbid(unsafe_code)]`, `#![deny(missing_docs)]`, `clippy::unwrap_used = "deny"`, and `clippy::expect_used = "deny"`.

## 2. Parsing and rendering model

Parsing uses `comrak` (`1.x`, BSD-2-Clause) via `comrak::parse_document` into a typed arena AST, paired with a dedicated `league/commonmark`-compatible HTML renderer. Our **acceptance criterion** is byte-for-byte HTML parity against the committed PHP 8.4 conformance oracle (pinning `graham-campbell/markdown v16.1.0` + locked `league/commonmark` in `conformance/php/composer.lock`, plus BookStack's `2.10.7` consumer compatibility cases) across every covered ability.

### Parser-level vs renderer-level configuration

Where `league/commonmark` changes **parsing** behavior based on configuration rather than only HTML serialization:

1. **`max_nesting_level`**: In `league/commonmark`, reaching `max_nesting_level` stops opening deeper container blocks and treats the remaining marker text as literal paragraph content (e.g., `max_nesting_level = 1` renders `> > nested` as `<blockquote>\n<p>&gt; nested</p>\n</blockquote>\n`). We implement pre-parse / block-nesting flattening for `max_nesting_level` so `> > nested` and nested list boundaries match the PHP oracle, **separate** from the hard stack/resource guard (`max_parse_depth`, default `256`, and `max_input_bytes`) which returns `Err(MarkdownError::NestingLimitExceeded)` or `Err(MarkdownError::InputTooLarge)`.
2. **`commonmark` delimiter and list toggles** (`enable_em`, `enable_strong`, `use_asterisk`, `use_underscore`, `unordered_list_markers`):
   - `comrak` `1.x` implements fixed CommonMark 0.31.2 inline delimiter rules (`*` and `_`) and standard unordered list markers (`-`, `+`, `*`).
   - Standard subset options (`unordered_list_markers` filtering within `['-', '+', '*']` and `enable_em`/`enable_strong`/`use_asterisk`/`use_underscore` via targeted delimiter handling or documented limitation) must match the PHP oracle on every covered test case; any non-CommonMark custom marker (e.g., `~`) or mixed-run parser-level behavior (`***x***` with `enable_strong = false`) that `comrak`'s parser cannot alter without a custom CommonMark parser is explicitly marked `diverged` in `parity.toml` with a clear reason and tested for deterministic behavior.

## 3. Exact HTML, unsafe-link, and raw-HTML contracts

Matching `league/commonmark` `2.x` + `graham-campbell/markdown` `v16.1.0`:

- **`html_input` (`HtmlInput`)**:
  - `HtmlInput::Strip` (default in `graham-campbell/markdown`): omits raw HTML blocks and inline HTML; preserves block separator behavior around stripped blocks matching the PHP oracle.
  - `HtmlInput::Escape`: HTML-escapes `&`, `<`, `>` while **preserving quotation marks** (`"` and `'`), matching PHP `ENT_NOQUOTES` (`HtmlFilter::filter`).
  - `HtmlInput::Allow`: emits raw HTML unchanged (used by BookStack's `MarkdownToHtml`, paired downstream with `laravel-rust-purifier`).
- **`DisallowedRawHtml` extension**: filters disallowed raw HTML tags (`title`, `textarea`, `style`, `xmp`, `iframe`, `noembed`, `noframes`, `script`, `plaintext`) by escaping their leading `<` (`&lt;`), tested in combination with all three `html_input` modes (`Strip`, `Escape`, `Allow`).
- **`allow_unsafe_links`**:
  - Default `true` (matching `config/markdown.php`).
  - When `false`, unsafe schemes (`javascript:`, `vbscript:`, `file:`, and `data:` other than `data:image/{png,gif,jpeg,webp}`, tested with mixed case, leading whitespace, and entity/control-char obfuscation):
    - **Links**: omit the `href` attribute completely (`<a>Click me</a>`).
    - **Images**: retain `src=""`, `alt`, and any `title` (`<img src="" alt="..." />` or `<img src="" alt="..." title="..." />` — verified byte-for-byte against PHP `ImageRenderer`).
  - Any stricter URL normalization that differs from PHP on obfuscated inputs is recorded explicitly as a security divergence with fixtures showing both PHP and Rust outputs.

## 4. Configuration (`MarkdownConfig`)

Matches `config/markdown.php` in `graham-campbell/markdown` `v16.1.0`:

| Key | Rust type | Default | Behaviour |
| --- | --- | --- | --- |
| `views` | `bool` | `true` | Enable view/Blade integration in `MarkdownServiceProvider` |
| `extensions` | `Vec<Extension>` | `[CommonMarkCore, Table]` | Built-in extensions (`CommonMarkCore`, `Table`, `Strikethrough`, `TaskList`, `Autolink`, `DisallowedRawHtml`, `SmartPunct`, `GithubFlavoredMarkdown`, `Footnote`, `HeadingPermalink`) plus extension-specific config sections (`heading_permalink`, `table`, `footnote`, `disallowed_raw_html`) and config-supplied custom extension resolvers |
| `renderer.block_separator` | `String` | `"\n"` | Separator between sibling block elements |
| `renderer.inner_separator` | `String` | `"\n"` | Separator inside container blocks |
| `renderer.soft_break` | `String` | `"\n"` | String emitted for soft line breaks |
| `commonmark.*` | `CommonMarkConfig` | all `true`, `['-', '+', '*']` | `enable_em`, `enable_strong`, `use_asterisk`, `use_underscore`, `unordered_list_markers` |
| `html_input` | `HtmlInput` | `HtmlInput::Strip` | `Strip`, `Escape`, `Allow` |
| `allow_unsafe_links` | `bool` | `true` | Toggle unsafe link/image URL filtering |
| `max_nesting_level` | `usize` | `usize::MAX` | PHP-compatible container block nesting limit |
| `slug_normalizer` | `SlugNormalizerConfig` | `max_length: 255`, `unique: Document`, `prefix: ""` | Unicode-char truncation (`0` = unlimited), prefix applied before normalization, collision suffix (`-1`, `-2`, ...) appended **after** truncation, accepts `unique = None` (PHP `false`), `Document`, or `Environment` (concurrency-safe via interior mutex/atomic state when `Environment`-scoped) |

Additional safety bounds:
- `max_parse_depth: usize` (default `256`): hard stack-safety guard returning `MarkdownError::NestingLimitExceeded`.
- `max_input_bytes: Option<usize>`: optional input size cap returning `MarkdownError::InputTooLarge`.

## 5. Public extension & renderer hook contract

Supports BookStack/OxShelf M2 and arbitrary third-party extensions using **only public APIs**:

- `Environment` is configurable before creating a `MarkdownConverter` (matching BookStack's `ThemeEvents::COMMONMARK_ENVIRONMENT_CONFIGURE` hook where callers can mutate or replace the `Environment`):
  - `Environment::new(config: MarkdownConfig)` / `Environment::builder()`
  - `environment.add_extension(ext: impl Extension + 'static)`
  - `environment.add_renderer(target: NodeKind, renderer: Arc<dyn NodeRenderer>, priority: i32)` (higher priority runs first; default priority is `0`, matching League where BookStack registers `CustomListItemRenderer` at priority `10`!)
  - `environment.config()` / `environment.config_mut()`
- `NodeRenderer` trait:
  ```rust
  pub trait NodeRenderer: Send + Sync {
      fn render(
          &self,
          node: &NodeRef<'_>,
          ctx: &mut RenderContext<'_, '_>,
      ) -> Result<Option<String>, MarkdownError>;
  }
  ```
  - Returning `Ok(Some(html))` emits that HTML for the node; returning `Ok(None)` **falls through** to the next lower-priority renderer (and finally the built-in renderer).
  - `ctx.render_children(node)` renders child nodes using the active environment; `ctx.render_default(node)` delegates to the next lower-priority / built-in renderer (matching BookStack's `CustomListItemRenderer` wrapping `ListItemRenderer` and adding `class="task-list-item"` to the returned `HtmlElement`!).
  - `NodeRef<'_>` exposes node kind, attributes (`HtmlElement` helper / attribute map preservation), first/child inspection (specifically allowing a custom `ListItem` renderer to inspect whether its **first child is a `Paragraph` whose first child is a `TaskListItemMarker`**, so an ordinary `<li>` containing a nested task list does NOT receive `class="task-list-item"`!).
- **BookStack consumer integration test** (using only public APIs):
  - `html_input = Allow`, `CommonMarkCore` + `Table` + `TaskList` + custom strikethrough renderer emitting `<s>` (covering both single-tilde `~a~` and double-tilde `~~a~~` per BookStack's `StrikethroughDelimiterProcessor`) + priority-10 `ListItem` renderer adding `class="task-list-item"` only on direct task items (including checked `[x]`, unchecked `[ ]`, raw HTML passthrough, and ordinary parent item with nested task list).

## 6. Returned content, converter, and facade API

- `MarkdownConverter::new(environment: Environment) -> Self` (also `Default`, `Clone`, `Send + Sync`)
- `MarkdownConverter::environment(&self) -> &Environment` (exposing configured environment, matching League)
- `MarkdownConverter::convert(&self, markdown: &str) -> Result<RenderedContent, MarkdownError>`
- `RenderedContent`:
  - `content(&self) -> &str`, `into_content(self) -> String`, `Display`, `AsRef<str>`
  - `document(&self) -> &Document` (owned read-only AST/document snapshot exposing root blocks/headings/text, matching League's `RenderedContentInterface::getDocument()`!)
- `CommonMarkDirective::new(converter: Arc<MarkdownConverter>)`:
  - `render(&self, markdown: &str) -> Result<String, MarkdownError>` — implements exact PHP `CommonMarkDirective::adjust`: splits on `/(\r\n|\n|\r)/`; checks if the last line is empty under PHP's `trim()` character set (`" \t\n\r\0\x0B"`); if non-empty whitespace indent exists, strips that exact prefix from every line starting with it, bailing out (returning original input with original line endings intact!) if any non-whitespace line lacks that prefix; on success (including no-indent), rejoins lines with `"\n"` (`LF`)! Tested on `dir`, `bad`, CR-only, mixed-newline, and tab-prefix inputs.

## 7. Application facade, Laravel view discovery, and Blade integration

- **Application-configured facade (`Markdown`)**:
  - `Markdown::from_app(app: &laravel::Application) -> Result<Arc<MarkdownConverter>, MarkdownError>` and `Markdown::convert(app: &laravel::Application, markdown: &str) -> Result<RenderedContent, MarkdownError>` resolve the application's configured `MarkdownConverter` (honoring runtime config changes such as `allow_unsafe_links = false` and `SmartPunctExtension`, matching both upstream `MarkdownTest` tests!).
  - `Markdown::convert_default(markdown: &str)` is a clearly named stateless convenience helper separate from the application-bound facade.
- **Laravel service provider (`MarkdownServiceProvider`)**:
  - Always registers `Environment`, `MarkdownConverter`, `CommonMarkCompiler`, and `CommonMarkDirective` in the container — **even when `views = false`** (matching PHP `MarkdownServiceProvider::register()`!).
  - Merges default `markdown` config keys cleanly when absent.
  - When `views = true`:
    - Registers `@markdown ... @endmarkdown` (using `CommonMarkDirective::render` and rejecting bare deferred `@parent`) and the `markdown($expr)` Blade helper (`{{ markdown($expr) }}`) via `oxblade_laravel::try_register_blade_extensions` sharing the application's configured `MarkdownConverter`.
    - Registers `.md` (`CommonMarkCompiler`) and `.md.blade.html` / `.md.blade.php` (`BladeCommonMarkEngine`) through a `MarkdownViewEngine` / view-finder helper that resolves views by name across configured view paths, passes Blade template data to compound `.md.blade.*` views, and caches/invalidates compiled `.md` output by source mtime & content hash under a confined compiled directory.

## 8. Intentional divergences from PHP

1. **Inline `@markdown($expr)` syntax (`directive.inline`)**: In `oxblade` `0.3.4`, registering an inline directive overwrites a same-name block directive and vice versa. Use `@markdown ... @endmarkdown` for multi-line blocks and `{{ markdown($expr) }}` for inline expressions.
2. **`.md.php` PHP engine (`views.php-markdown-engine`)**: Laravel for Rust does not execute PHP templates; `.md` and `.md.blade.html` / `.md.blade.php` are supported natively.
3. **Artisan `vendor:publish` & Lumen `configure('markdown')` (`service-provider.publish-lumen`)**: Laravel for Rust has no PHP Artisan config-file publisher or Lumen framework; configuration is loaded directly through `laravel::config::Config` with built-in defaults.
4. **Parser-level custom non-CommonMark delimiters (`config.commonmark`)**: If `comrak` cannot override arbitrary non-CommonMark markers (e.g., `~`) or suppress nested emphasis parsing (`***x***`), any unsupported combination is explicitly marked `diverged` with exact documented behavior.
