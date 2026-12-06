use std::sync::Arc;

use crate::{MarkdownConverter, MarkdownError};

/// PHP's `CommonMarkDirective`, without any dependency on Blade.
///
/// ```
/// use laravel_rust_markdown_core::CommonMarkDirective;
/// let directive = CommonMarkDirective::new(Default::default());
/// assert_eq!(directive.render("\n    # Title\n    ")?, "<h1>Title</h1>\n");
/// # Ok::<(), laravel_rust_markdown_core::MarkdownError>(())
/// ```
#[derive(Clone)]
pub struct CommonMarkDirective {
    converter: Arc<MarkdownConverter>,
}

impl CommonMarkDirective {
    /// Share the converter used by the application, as PHP's directive does.
    pub fn new(converter: Arc<MarkdownConverter>) -> Self {
        Self { converter }
    }

    /// Apply the PHP whitespace and newline rules, then convert the body.
    pub fn render(&self, markdown: &str) -> Result<String, MarkdownError> {
        if self
            .converter
            .environment()
            .config()
            .max_input_bytes
            .is_some_and(|n| markdown.len() > n)
        {
            return Err(MarkdownError::InputTooLarge);
        }
        Ok(self.converter.convert(&Self::adjust(markdown))?.into_content())
    }

    /// Normalize directive indentation using PHP's exact `trim()` character set.
    ///
    /// An inconsistent nonblank line returns the input unchanged. Otherwise all line endings
    /// become LF, even when there is no indent to remove.
    pub fn adjust(markdown: &str) -> std::borrow::Cow<'_, str> {
        fn blank(line: &str) -> bool {
            line.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
                .is_empty()
        }
        let normalized = if markdown.contains('\r') {
            std::borrow::Cow::Owned(markdown.replace("\r\n", "\n").replace('\r', "\n"))
        } else {
            std::borrow::Cow::Borrowed(markdown)
        };
        let indent = normalized.rsplit('\n').next().unwrap_or_default();
        if indent.is_empty() || !blank(indent) {
            return normalized;
        }

        let mut lines = Vec::new();
        for line in normalized.split('\n') {
            if let Some(stripped) = line.strip_prefix(indent) {
                lines.push(stripped);
            } else if blank(line) {
                lines.push(line);
            } else {
                return std::borrow::Cow::Borrowed(markdown);
            }
        }
        std::borrow::Cow::Owned(lines.join("\n"))
    }
}
