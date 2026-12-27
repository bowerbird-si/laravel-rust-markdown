# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.5.0] - 2026-12-27

Requires `oxblade` 0.9 (was 0.8) and `laravel-rust` 0.7 (was 0.5).

### Changed

- **Breaking:** requires `oxblade` 0.9 (was 0.8) and `laravel-rust` 0.7 (was 0.5).

### Migration from 0.4
Update your dependencies in `Cargo.toml`.
Before:

```toml
[dependencies]
oxblade = "0.8"
laravel-rust = "0.5"
laravel-rust-markdown = "0.4"
```

After:

```toml
[dependencies]
oxblade = "0.9"
laravel-rust = "0.7"
laravel-rust-markdown = "0.5"
```

If you use only `laravel-rust-markdown-core`, update it to `"0.5"`. The core crate remains independent of Laravel.

## [0.4.0] - 2026-12-22

Requires `oxblade` 0.8 (was 0.7) and `laravel-rust` 0.5 (was 0.4).

### Changed

- **Breaking:** requires `oxblade` 0.8 (was 0.7) and `laravel-rust` 0.5 (was 0.4).

### Added

- A Discord community badge, a "Questions and help" contact in the issue chooser and `SUPPORT.md`.

### Fixed

- The status line, install commands and requirement lines in the README and the guides name the current versions.

### Migration from 0.3

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
oxblade = "0.7"
laravel-rust = "0.4"
laravel-rust-markdown = "0.3"
```

After:

```toml
[dependencies]
oxblade = "0.8"
laravel-rust = "0.5"
laravel-rust-markdown = "0.4"
```

If you use only `laravel-rust-markdown-core`, update it to `"0.4"`. The core crate remains independent of Laravel.

## [0.3.0] - 2026-12-17

Requires `oxblade` 0.7 (was 0.6) and `laravel-rust` 0.4 (was 0.3).

### Changed

- **Breaking:** requires `oxblade` 0.7 (was 0.6) and `laravel-rust` 0.4 (was 0.3).

### Migration from 0.2

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
oxblade = "0.6"
laravel-rust = "0.3"
laravel-rust-markdown = "0.2"
```

After:

```toml
[dependencies]
oxblade = "0.7"
laravel-rust = "0.4"
laravel-rust-markdown = "0.3"
```

If you use only `laravel-rust-markdown-core`, update it to `"0.3"`. The core crate remains independent of Laravel.

## [0.2.1] - 2026-12-16

### Changed

- Reworded unsafe-link filtering notes in `parity.toml` and `docs/migrating-from-php.md` to describe Rust behaviour neutrally.

## [0.2.0] - 2026-12-11

### Changed

- **Breaking:** the Laravel adapter requires `laravel-rust` 0.3 and uses `oxblade` 0.6 and `oxblade-laravel` 0.6. The core crate remains framework-free.

### Migration from 0.1

Update your adapter dependency and Laravel version together. If your application declares Blade dependencies directly, update those to 0.6 as well. If you depend directly on `laravel-rust-markdown-core`, use version 0.2.

Before:

```toml
[dependencies]
laravel-rust-markdown = "0.1"
laravel-rust = "0.2"
oxblade = "0.3.4"
oxblade-laravel = "0.3.4"
```

After:

```toml
[dependencies]
laravel-rust-markdown = "0.2"
laravel-rust = "0.3"
oxblade = "0.6"
oxblade-laravel = "0.6"
```

A stock `BladeServiceProvider` that builds a `BladeEngine` now shares it with compound Markdown views after application boot. Existing `MarkdownBlade` configuration still works.

## [0.1.0] - 2026-12-06

### Added

- Core `laravel-rust-markdown-core` crate porting `graham-campbell/markdown` `v16.1.0` (`league/commonmark` `2.10.11`) on `comrak`, with an owned read-only `Document` snapshot, iterative AST snapshotting and rendering, unified priority-ordered `NodeRenderer` dispatch, `CommonMarkDirective`, and thread-safe `SlugNormalizer` with reserved slugs and `Document`/`Environment`/`None` scopes.
- Full `MarkdownConfig` options (`HtmlInput::{Strip, Escape, Allow}`, `allow_unsafe_links`, `DisallowedRawHtml`, GFM extensions, `SmartPunct`, `Footnote`, `HeadingPermalink`) plus input byte, parse depth, nesting, delimiter, and table autocompletion budgets verified against 70 pinned PHP 8.4 conformance fixtures.
- `laravel-rust-markdown` facade crate with `MarkdownServiceProvider`, `Markdown` facade, `oxblade` `@markdown ... @endmarkdown` block directive and `{{ markdown(expr) }}` inline helper, symlink-confined atomic `CommonMarkCompiler`, and `BladeCommonMarkEngine` for `.md.blade.html` and `.md.blade.php` views (`MarkdownBlade`).
- `cargo-fuzz` target (`fuzz/fuzz_targets/convert_markdown.rs`) and seed corpus.
