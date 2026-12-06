# Security and limits

Keep raw HTML disabled on user-authored Markdown, block unsafe URL schemes, and set a byte limit for input accepted from readers.

Use `html_input: HtmlInput::Strip` or `Escape` and set `allow_unsafe_links: false`. Unsafe links then have no `href` and unsafe images keep an empty `src`. The PHP-compatible default allows unsafe URLs, so change it for untrusted input. `DisallowedRawHtml` is a GFM compatibility filter, not an HTML sanitizer. If you enable `Allow`, sanitize the finished HTML before returning it to a browser. Template source, custom renderers, and renderer separator settings are trusted application code and configuration.

Set `max_input_bytes` for input you accept from users. A longer input returns `MarkdownError::InputTooLarge`. An AST deeper than `max_parse_depth` returns `MarkdownError::NestingLimitExceeded` before rendering. The default is 256 and the internal ceiling is 512. `max_nesting_level` is a separate soft limit that treats excess supported container markers as text.

Keep source and compiled directories under the control of the application. Do not mount either directory where a user can replace templates or cache entries. If a compiled view does not appear, check that the source is inside a configured root and the application can write the compiled directory. The compiler rejects traversal and symlinked cache entries. Cache files are disposable.

Report vulnerabilities through the [security policy](../SECURITY.md).
