# Security and limits

Keep raw HTML disabled on user-authored Markdown, block unsafe URL schemes, and set a byte limit for input accepted from readers.

Use `html_input: HtmlInput::Strip` or `Escape` and set `allow_unsafe_links: false`. Unsafe links then have no `href` and unsafe images keep an empty `src`. The PHP-compatible default allows unsafe URLs, so change it for untrusted input. `DisallowedRawHtml` is a GFM compatibility filter, not an HTML sanitizer. If you enable `Allow`, sanitize the finished HTML before returning it to a browser. Template source, custom renderers, and renderer separator settings are trusted application code and configuration.

Set `max_input_bytes` for input you accept from users. A longer input returns `MarkdownError::InputTooLarge`. An AST deeper than `max_parse_depth` returns `MarkdownError::NestingLimitExceeded` before rendering. The default is 256 and the internal ceiling is 512. The same error is returned if a custom renderer tries to nest more than 32 renderer callbacks through its render context. `max_nesting_level` is a separate soft limit and is not a resource bound.

A finite `max_delimiters_per_line` counts all potential delimiter bytes (`*`, `_`, `~`, single and double quotes) on each physical input line, even in escapes and literal code. Excess returns `MarkdownError::DelimiterLimitExceeded` before Comrak runs. The default is unlimited, as in League. `table.max_autocompleted_cells` defaults to 10,000 per table. Rows are omitted beginning with the first row that exceeds the budget. This is enforced on Comrak’s rows before snapshotting rather than before the parser allocates cells. Comrak keeps its separate parser-wide limit, so set a byte limit too.

`SlugUniqueness::Environment` remembers every issued ID, including suffixed IDs, for the life of a shared environment. Its memory use grows without a bound even if each individual input is small. Use the default `Document` scope for long-running services handling untrusted Markdown. Replacing the converter with a fresh environment clears past allocations.

Keep source and compiled directories under the control of the application. Do not mount either directory where a user can replace templates or cache entries. If a compiled view does not appear, check that the source is inside a configured root and the application can write the compiled directory. The compiler rejects symlinks in source paths, cache directories, and cache entries. It opens directory components and regular files through confined handles. Cache files are disposable.

Report vulnerabilities through the [security policy](https://github.com/bowerbird-si/laravel-rust-markdown/blob/main/SECURITY.md).

## Next steps

- [Getting started](getting-started.md) — configure `MarkdownConfig` and `MarkdownBlade` on your Laravel app.
- [Cookbook](cookbook.md) — tested recipes for byte/depth caps and safe defaults.
- [Troubleshooting](troubleshooting.md) — `InputTooLarge`, `NestingLimitExceeded`, `DelimiterLimitExceeded`, and symlink errors.
