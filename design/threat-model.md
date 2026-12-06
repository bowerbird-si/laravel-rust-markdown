# Threat model

`laravel-rust-markdown` (`security_sensitive = true`) parses untrusted Markdown text into HTML and compiles/renders Markdown view templates. Security invariants must hold across the core renderer, the Blade directive/helper integration, and the file-backed compiler.

## 1. Assets and security goals

- **Browser XSS integrity:** When `html_input` is `Strip` (default) or `Escape`, untrusted Markdown must never emit unescaped executable HTML tags or attributes. When `allow_unsafe_links = false`, dangerous URL schemes (`javascript:`, `vbscript:`, `file:`, non-safe `data:`) must never appear in `href` or `src` attributes, even when obfuscated with ASCII control characters, whitespace, mixed case, or character references.
- **Availability (CPU / stack / memory DoS):** Deeply nested blockquotes/lists, pathological emphasis/link delimiter runs, or oversized Markdown payloads must not cause stack overflow panics or unbounded memory growth.
- **Filesystem confinement (`CommonMarkCompiler`):** Compiling `.md` templates to cached HTML must never read or write outside configured view/cache directories or follow symlinks across trust boundaries.

## 2. Trust boundaries and entry points

1. **Untrusted Markdown input** passed to `MarkdownConverter::convert`, `CommonMarkDirective::render`, or `{{ markdown(...) }}`.
2. **Untrusted configuration overrides** (if any config is mapped from user/environment values): `html_input`, `allow_unsafe_links`, `max_nesting_level`, `max_input_bytes`.
3. **Filesystem paths** passed to `CommonMarkCompiler` (source `.md` path and compiled output directory).

## 3. Threats and mitigations

### T1. Stored XSS via raw HTML or unsafe link schemes

- **Risk:** Untrusted Markdown containing `<script>`, `<svg onload=...>`, `<iframe ...>`, or links like `[x](java&#x09;script:alert(1))` / `![x](data:text/html;base64,...)` could execute JavaScript in viewers' browsers.
- **Mitigation:**
  - `html_input` defaults to `HtmlInput::Strip` (matching `graham-campbell/markdown`), dropping both `HtmlBlock` and `HtmlInline` nodes completely. `HtmlInput::Escape` HTML-escapes `<`, `>`, and `&` (`ENT_NOQUOTES`, matching PHP) before emission. `HtmlInput::Allow` is opt-in and documented as unsafe for untrusted input without an HTML sanitizer (such as `laravel-rust-purifier`).
  - `DisallowedRawHtml` extension escapes dangerous raw tags (`title`, `textarea`, `style`, `xmp`, `iframe`, `noembed`, `noframes`, `script`, `plaintext`) even when `html_input = HtmlInput::Allow`.
  - When `allow_unsafe_links = false`, URLs are decoded/normalized (stripping ASCII control chars and leading whitespace, lowercasing scheme) before checking against the `league/commonmark` unsafe scheme rule (`javascript:`, `vbscript:`, `file:`, and `data:` other than `data:image/{png,gif,jpeg,webp}`). Blocked links omit `href` (`<a>text</a>`); blocked images emit empty/omitted `src` matching `league/commonmark`.
  - Note: `allow_unsafe_links` defaults to `true` to match `graham-campbell/markdown`'s upstream `config/markdown.php`; docs and README prominently warn operators handling untrusted user Markdown to set `allow_unsafe_links = false` (or pass rendered HTML through `laravel-rust-purifier`).

### T2. Stack overflow or algorithmic DoS on adversarial Markdown

- **Risk:** Deeply nested `> > > ...` blockquotes or nested lists (`- - - ...`) can overflow the call stack during parsing or recursive AST rendering; huge inputs or degenerate link/table patterns can exhaust CPU/memory.
- **Mitigation:**
  - Enforced recursion depth cap during AST walking (`max_nesting_level` plus an internal hard stack-safety guard so `max_nesting_level = usize::MAX` still cannot overflow the Rust thread stack).
  - Optional `max_input_bytes` guard (configurable, clean `MarkdownError::InputTooLarge` error).
  - Built on `comrak` `1.x`, which implements CommonMark linear-time safeguards against classic quadratic emphasis/link backtracking.
  - Dedicated `fuzz/` target (`cargo-fuzz` / libFuzzer) fuzzing `MarkdownConverter::convert` across `Strip`/`Escape`/`Allow`, `allow_unsafe_links = false`, all extensions, and `CommonMarkDirective::render`.

### T3. Template/directive injection and `@parent` corruption (`oxblade`)

- **Risk:** Block directive body processing could corrupt deferred `@parent` placeholders or panic on malformed indentation.
- **Mitigation:**
  - `@markdown ... @endmarkdown` checks `cx.body_has_deferred_parent()` and returns a clean render error instead of silently corrupting layout output.
  - `CommonMarkDirective::adjust` operates strictly on safe UTF-8 string slices with zero `unwrap`/`expect` or unchecked indexing.

### T4. Path traversal or symlink escape in `CommonMarkCompiler`

- **Risk:** Compromised or dynamic view paths passed to `CommonMarkCompiler` could write compiled HTML outside the compiled cache directory or follow symlinks to overwrite arbitrary files.
- **Mitigation:**
  - Compiled filenames are derived from a cryptographic/fixed hex hash of the source path (never raw path segments), confined to the configured compiled directory, refusing symlinks and writing atomically via temporary file + rename.

## 4. Residual risks and operator responsibilities

- Because `graham-campbell/markdown`'s upstream default sets `allow_unsafe_links = true`, applications accepting untrusted user Markdown must explicitly set `allow_unsafe_links = false` and/or sanitize output with `laravel-rust-purifier`.
- When `html_input = HtmlInput::Allow` is enabled (for example in wiki workflows that permit raw HTML blocks), downstream HTML sanitization is mandatory before serving to browsers.
