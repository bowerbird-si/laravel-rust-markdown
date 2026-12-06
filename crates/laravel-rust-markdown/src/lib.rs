//! Laravel Markdown's facade, Blade integration, and framework-free CommonMark API.
//!
//! ```
//! use laravel_rust_markdown::Markdown;
//! assert_eq!(Markdown::convert_default("# Title")?.content(), "<h1>Title</h1>\n");
//! # Ok::<(), laravel_rust_markdown::MarkdownError>(())
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod blade;
pub mod laravel;

pub use laravel::MarkdownServiceProvider;
pub use laravel_rust_markdown_core::*;

use std::sync::Arc;

/// Application-scoped equivalent of PHP's `Markdown` facade.
///
/// Register [`MarkdownServiceProvider`], then call `Markdown::convert(&app, input).await`.
pub struct Markdown;

impl Markdown {
    /// Resolve the converter registered by the PHP-style service provider.
    pub async fn from_app(app: &::laravel::Application) -> Result<Arc<MarkdownConverter>, MarkdownError> {
        app.boot().await.map_err(app_error)?;
        app.scope(async || ::laravel::container::resolve::<MarkdownConverter>().await)
            .await
            .map(Arc::from)
            .map_err(app_error)
    }

    /// Convert with this application's configuration, like PHP's `Markdown::convert`.
    pub async fn convert(
        app: &::laravel::Application,
        markdown: &str,
    ) -> Result<RenderedContent, MarkdownError> {
        Self::from_app(app).await?.convert(markdown)
    }

    /// Convert with standalone defaults, without consulting an application.
    pub fn convert_default(markdown: &str) -> Result<RenderedContent, MarkdownError> {
        MarkdownConverter::default().convert(markdown)
    }
}

fn app_error(error: ::laravel::Error) -> MarkdownError {
    MarkdownError::Configuration(error.to_string())
}
