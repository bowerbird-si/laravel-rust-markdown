# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.1.0] - 2026-12-06

### Added

- Core `laravel-rust-markdown-core` crate porting `graham-campbell/markdown` `v16.1.0` (`league/commonmark` `2.10.11`) on `comrak`, with an owned read-only `Document` snapshot, iterative AST snapshotting and rendering, unified priority-ordered `NodeRenderer` dispatch, `CommonMarkDirective`, and thread-safe `SlugNormalizer` with reserved slugs and `Document`/`Environment`/`None` scopes.
- Full `MarkdownConfig` options (`HtmlInput::{Strip, Escape, Allow}`, `allow_unsafe_links`, `DisallowedRawHtml`, GFM extensions, `SmartPunct`, `Footnote`, `HeadingPermalink`) plus input byte, parse depth, nesting, delimiter, and table autocompletion budgets verified against 70 pinned PHP 8.4 conformance fixtures.
- `laravel-rust-markdown` facade crate with `MarkdownServiceProvider`, `Markdown` facade, `oxblade` `@markdown ... @endmarkdown` block directive and `{{ markdown(expr) }}` inline helper, symlink-confined atomic `CommonMarkCompiler`, and `BladeCommonMarkEngine` for `.md.blade.html` and `.md.blade.php` views (`MarkdownBlade`).
- `cargo-fuzz` target (`fuzz/fuzz_targets/convert_markdown.rs`) and seed corpus.
