//! League/CommonMark-style Markdown conversion without a framework.
//!
//! ```
//! use laravel_rust_markdown_core::MarkdownConverter;
//! let result = MarkdownConverter::default().convert("# CommonMark")?;
//! assert_eq!(result.content(), "<h1>CommonMark</h1>\n");
//! # Ok::<(), laravel_rust_markdown_core::MarkdownError>(())
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod config;
mod directive;
mod document;
mod parse;
mod render;
mod slug;

pub use config::*;
pub use directive::CommonMarkDirective;
pub use document::{Document, NodeKind, NodeRef};
pub use render::{HtmlElement, NodeRenderer, RenderContext};
pub use slug::SlugNormalizer;

use std::{collections::HashMap, fmt, sync::Arc};

/// Errors converting Markdown or integrating it into a view.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum MarkdownError {
    /// Input exceeds `max_input_bytes`.
    #[error("Markdown input exceeds the byte limit")]
    InputTooLarge,
    /// A source line exceeds the configured delimiter budget.
    #[error("Markdown line exceeds the delimiter limit")]
    DelimiterLimitExceeded,
    /// The AST or custom renderer callbacks exceed a hard nesting bound.
    #[error("Markdown exceeds the hard nesting limit")]
    NestingLimitExceeded,
    /// An extension or template could not render content.
    #[error("Markdown rendering failed: {0}")]
    Render(String),
    /// The requested view is invalid or does not exist in the view roots.
    #[error("Markdown view not found: {0}")]
    ViewNotFound(String),
    /// An application setting or binding could not be loaded.
    #[error("Markdown configuration failed: {0}")]
    Configuration(String),
    /// Reading a source or writing a compiled view failed.
    #[error("Markdown view I/O failed: {0}")]
    Io(#[from] std::io::Error),
}

/// Rust equivalent of League's extension registration interface.
///
/// Implement this trait to register custom renderers and enable the built-in syntax they use.
pub trait EnvironmentExtension {
    /// Add the extension's syntax and renderers to a League-style environment.
    fn register(self, environment: &mut Environment);
}

impl EnvironmentExtension for Extension {
    fn register(self, environment: &mut Environment) {
        if !environment.config.extensions.contains(&self) {
            environment.config.extensions.push(self);
        }
    }
}

type Renderer = (i32, Arc<dyn NodeRenderer>);

/// League's environment of configuration, extensions, and renderers.
///
/// ```
/// use laravel_rust_markdown_core::{Environment, Extension};
/// let mut env = Environment::builder();
/// env.add_extension(Extension::TaskList);
/// ```
#[derive(Default, Clone)]
pub struct Environment {
    config: MarkdownConfig,
    renderers: HashMap<NodeKind, Vec<Renderer>>,
    slugger: SlugNormalizer,
}

impl Environment {
    /// Create a League-style environment with explicit settings.
    pub fn new(config: MarkdownConfig) -> Self {
        Self {
            config,
            ..Self::default()
        }
    }

    /// Start configuring an environment with Laravel Markdown defaults.
    pub fn builder() -> Self {
        Self::default()
    }

    /// Read the environment's configuration.
    pub fn config(&self) -> &MarkdownConfig {
        &self.config
    }

    /// Change the configuration before passing this environment to a converter.
    pub fn config_mut(&mut self) -> &mut MarkdownConfig {
        &mut self.config
    }

    /// Register a built-in or custom League-style extension.
    pub fn add_extension(&mut self, extension: impl EnvironmentExtension) -> &mut Self {
        extension.register(self);
        self
    }

    /// Register a renderer. Higher priorities run first and ties run in registration order.
    pub fn add_renderer(
        &mut self,
        kind: NodeKind,
        renderer: Arc<dyn NodeRenderer>,
        priority: i32,
    ) -> &mut Self {
        let renderers = self.renderers.entry(kind).or_default();
        let index = renderers.partition_point(|(p, _)| *p >= priority);
        renderers.insert(index, (priority, renderer));
        self
    }

    fn has(&self, extension: Extension) -> bool {
        self.config.extensions.contains(&extension)
            || (matches!(
                extension,
                Extension::Table
                    | Extension::Strikethrough
                    | Extension::TaskList
                    | Extension::Autolink
                    | Extension::DisallowedRawHtml
            ) && self
                .config
                .extensions
                .contains(&Extension::GithubFlavoredMarkdown))
    }

    /// Whether this environment can safely reuse rendered HTML across source reads.
    ///
    /// Disable view caching for stateful League extensions or environment-wide slug uniqueness.
    pub fn can_cache_html(&self) -> bool {
        self.renderers.is_empty()
            && !(self.has(Extension::HeadingPermalink)
                && self.config.slug_normalizer.unique == SlugUniqueness::Environment)
    }
}

/// League's `MarkdownConverter`. Clones share their immutable environment.
#[derive(Clone, Default)]
pub struct MarkdownConverter {
    environment: Arc<Environment>,
}

impl MarkdownConverter {
    /// Create a converter from a configured environment.
    pub fn new(environment: Environment) -> Self {
        Self::from_environment(Arc::new(environment))
    }

    /// Create a converter sharing an already registered League environment.
    pub fn from_environment(environment: Arc<Environment>) -> Self {
        Self { environment }
    }

    /// Borrow the League-style environment used for parsing and rendering.
    pub fn environment(&self) -> &Environment {
        &self.environment
    }

    /// Share the League-style environment with another application binding.
    pub fn shared_environment(&self) -> Arc<Environment> {
        Arc::clone(&self.environment)
    }

    /// Parse Markdown into an owned document and render it to HTML.
    pub fn convert(&self, markdown: &str) -> Result<RenderedContent, MarkdownError> {
        let document = parse::parse(markdown, &self.environment)?;
        let content = render::render(&document, &self.environment)?;
        Ok(RenderedContent { content, document })
    }
}

/// League's rendered-content object, with HTML and its owned AST snapshot.
#[derive(Clone, Debug)]
pub struct RenderedContent {
    content: String,
    document: Document,
}

impl RenderedContent {
    /// Borrow the HTML, like PHP's `getContent()`.
    pub fn content(&self) -> &str {
        &self.content
    }

    /// Move the rendered HTML out of the result.
    pub fn into_content(self) -> String {
        self.content
    }

    /// Read the parsed document, like PHP's `getDocument()`.
    pub fn document(&self) -> &Document {
        &self.document
    }
}

impl AsRef<str> for RenderedContent {
    fn as_ref(&self) -> &str {
        self.content()
    }
}

impl fmt::Display for RenderedContent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.content())
    }
}
