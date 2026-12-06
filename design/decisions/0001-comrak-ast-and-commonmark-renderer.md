# ADR 0001: `comrak` AST with `league/commonmark` HTML renderer, priority hooks, and application-bound facade

- **Date:** 2026-12-06
- **Status:** Accepted

## Context

`graham-campbell/markdown` `v16.1.0` integrates `league/commonmark` (`2.x`) into Laravel via configuration, DI bindings, a `Markdown` facade, `.md` / `.md.blade.php` view engines, and the `@markdown` Blade directive. Consumers such as OxShelf/BookStack also customize `league/commonmark` by configuring `html_input = allow`, adding `Table`, `TaskList`, a custom `<s>` strikethrough renderer, and a priority-10 `ListItem` renderer adding `class="task-list-item"` only on direct task list items.

## Decision

1. **Parsing (`comrak 1.x`, BSD-2-Clause):** Parse CommonMark + GFM into `comrak`'s arena AST, paired with pre-parse nesting-limit flattening for `max_nesting_level` (separate from hard stack/input resource caps `max_parse_depth` / `max_input_bytes`) and explicit documentation/divergence for any non-CommonMark parser-level delimiter toggles that `comrak` does not expose.
2. **HTML Renderer & Priority Extension Hooks:** Render HTML directly from the AST in `laravel-rust-markdown-core` so output matches `league/commonmark` byte-for-byte (`ENT_NOQUOTES` escape mode, `src=""` on blocked images, omitted `href` on blocked links, exact block/inner/soft-break separators, Unicode-char slug truncation + post-truncation uniqueness suffixing). Support priority-ordered `NodeRenderer` hooks with `Ok(None)` fallthrough, child rendering, `render_default()` delegation, and owned read-only `RenderedContent::document()` + `MarkdownConverter::environment()`.
3. **Application-bound Facade & View Integration:** Bind `Environment`, `MarkdownConverter`, `CommonMarkCompiler`, and `CommonMarkDirective` in `MarkdownServiceProvider` unconditionally (even when `views = false`). Resolve `Markdown::convert(&app, ...)` from the application container so runtime config overrides apply consistently across the facade, Blade `@markdown` / `{{ markdown(...) }}`, and `.md` / `.md.blade.html` view resolution.

## Consequences

- Full CommonMark 0.31.2 + GFM compliance backed by a battle-tested crate, with verified byte-for-byte HTML parity against a locked Composer PHP 8.4 oracle (`composer.lock`).
- BookStack/OxShelf M2 configures `laravel-rust-markdown` purely through public APIs with zero HTML post-processing hacks or private forks.
- All workspace crates maintain `#![forbid(unsafe_code)]`, `#![deny(missing_docs)]`, and bounded resource limits.
