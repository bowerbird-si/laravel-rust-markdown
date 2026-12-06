//! Convert a short Markdown document with Laravel Markdown defaults.

use laravel_rust_markdown::{Markdown, MarkdownError};

fn main() -> Result<(), MarkdownError> {
    let html = Markdown::convert_default("# Hello\n\nA **CommonMark** document.")?;
    print!("{html}");
    Ok(())
}
