use serde::{Deserialize, Deserializer, de::Error};

/// Built-in counterparts to League's extension classes.
///
/// Use `Extension::SmartPunct` to enable typographic punctuation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Extension {
    /// League's standard CommonMark syntax.
    CommonMarkCore,
    /// GFM pipe tables.
    Table,
    /// Single- and double-tilde strikethrough.
    Strikethrough,
    /// GitHub-style task checkboxes.
    TaskList,
    /// GFM bare-URL and e-mail autolinks.
    Autolink,
    /// GFM raw HTML tag filtering.
    DisallowedRawHtml,
    /// Typographic quotes, dashes, and ellipses.
    SmartPunct,
    /// The GFM table, strikethrough, task list, autolink, and tag-filter bundle.
    GithubFlavoredMarkdown,
    /// Named footnotes and backlinks.
    Footnote,
    /// Heading anchors with normalized, unique slugs.
    HeadingPermalink,
}

impl<'de> Deserialize<'de> for Extension {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        let short = name.rsplit('\\').next().unwrap_or(&name);
        let short = short.strip_suffix("Extension").unwrap_or(short);
        let key = short.replace(['_', '-'], "").to_ascii_lowercase();
        match key.as_str() {
            "commonmarkcore" => Ok(Self::CommonMarkCore),
            "table" => Ok(Self::Table),
            "strikethrough" => Ok(Self::Strikethrough),
            "tasklist" => Ok(Self::TaskList),
            "autolink" => Ok(Self::Autolink),
            "disallowedrawhtml" => Ok(Self::DisallowedRawHtml),
            "smartpunct" => Ok(Self::SmartPunct),
            "githubflavoredmarkdown" => Ok(Self::GithubFlavoredMarkdown),
            "footnote" => Ok(Self::Footnote),
            "headingpermalink" => Ok(Self::HeadingPermalink),
            _ => Err(D::Error::custom(format!("unknown Markdown extension {name}"))),
        }
    }
}

/// League's `html_input` setting. Prefer `HtmlInput::Strip` for untrusted input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum HtmlInput {
    /// Drop raw HTML (the Laravel Markdown default).
    #[default]
    Strip,
    /// Escape `<`, `>`, and `&`, preserving quotation marks.
    Escape,
    /// Emit raw HTML. Only use with trusted input or a separate sanitizer.
    Allow,
}

/// League's `renderer` section. Each separator defaults to a newline.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct RendererConfig {
    /// Separator between sibling blocks and after the document.
    pub block_separator: String,
    /// Separator around children inside container elements.
    pub inner_separator: String,
    /// String emitted for an inline soft break.
    pub soft_break: String,
}

impl Default for RendererConfig {
    fn default() -> Self {
        Self {
            block_separator: "\n".into(),
            inner_separator: "\n".into(),
            soft_break: "\n".into(),
        }
    }
}

/// League's `commonmark` section. All standard delimiters are enabled by default.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct CommonMarkConfig {
    /// Enable single-delimiter emphasis.
    pub enable_em: bool,
    /// Enable double-delimiter strong emphasis.
    pub enable_strong: bool,
    /// Enable asterisks for emphasis (independent of list syntax).
    pub use_asterisk: bool,
    /// Enable underscores for emphasis.
    pub use_underscore: bool,
    /// Enabled unordered-list markers among `-`, `+`, and `*`.
    pub unordered_list_markers: Vec<char>,
}

impl Default for CommonMarkConfig {
    fn default() -> Self {
        Self {
            enable_em: true,
            enable_strong: true,
            use_asterisk: true,
            use_underscore: true,
            unordered_list_markers: vec!['-', '+', '*'],
        }
    }
}

/// League's `slug_normalizer.unique` scope. PHP's `false` means `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum SlugUniqueness {
    /// Unique within a single conversion.
    #[default]
    Document,
    /// Unique across conversions sharing an environment, including its clones.
    /// Retains every allocated slug for the lifetime of that environment.
    Environment,
    /// Do not add collision suffixes.
    None,
}

impl<'de> Deserialize<'de> for SlugUniqueness {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Value {
            Name(String),
            Flag(bool),
        }

        match Value::deserialize(deserializer)? {
            Value::Name(name) if name == "document" => Ok(Self::Document),
            Value::Name(name) if name == "environment" => Ok(Self::Environment),
            Value::Name(name) if name == "none" => Ok(Self::None),
            Value::Flag(false) => Ok(Self::None),
            _ => Err(D::Error::custom("expected document, environment, or false")),
        }
    }
}

/// League's `slug_normalizer` settings. Set `max_length: 0` for unlimited length.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct SlugNormalizerConfig {
    /// Maximum Unicode characters before adding a collision suffix.
    pub max_length: usize,
    /// Where collision suffixes are allocated.
    pub unique: SlugUniqueness,
    /// Rust mapping of League's normalization context prefix, not its configuration schema.
    pub prefix: String,
    /// League's pre-normalized reserved slugs, seeded into each uniqueness scope.
    pub reserved: Vec<String>,
}

impl Default for SlugNormalizerConfig {
    fn default() -> Self {
        Self {
            max_length: 255,
            unique: SlugUniqueness::Document,
            prefix: String::new(),
            reserved: Vec::new(),
        }
    }
}

/// Where League's heading permalink appears relative to the heading text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermalinkPosition {
    /// Insert before the heading text.
    #[default]
    Before,
    /// Insert after the heading text.
    After,
    /// Set an ID on the heading without rendering a link.
    None,
}

/// League's `heading_permalink` settings.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct HeadingPermalinkConfig {
    /// Heading text placement of the link.
    pub insert: PermalinkPosition,
    /// Prefix on the anchor element ID.
    pub id_prefix: String,
    /// Prefix on the anchor link target.
    pub fragment_prefix: String,
    /// CSS class of the link.
    pub html_class: String,
    /// Visible permalink symbol.
    pub symbol: String,
    /// CSS class on matching headings.
    pub heading_class: String,
    /// Whether to hide the anchor from the accessibility tree.
    pub aria_hidden: bool,
    /// Link title and accessible label.
    pub title: String,
    /// Lowest heading level to link.
    pub min_heading_level: u8,
    /// Highest heading level to link.
    pub max_heading_level: u8,
    /// Whether to apply the ID to the heading instead of the link.
    pub apply_id_to_heading: bool,
}

impl Default for HeadingPermalinkConfig {
    fn default() -> Self {
        Self {
            insert: PermalinkPosition::Before,
            id_prefix: "content".into(),
            fragment_prefix: "content".into(),
            html_class: "heading-permalink".into(),
            symbol: "¶".into(),
            title: "Permalink".into(),
            heading_class: String::new(),
            aria_hidden: true,
            min_heading_level: 1,
            max_heading_level: 6,
            apply_id_to_heading: false,
        }
    }
}

/// League's `table` settings.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct TableConfig {
    /// Stop retaining body rows once this many missing cells have been filled in one table.
    pub max_autocompleted_cells: usize,
    /// Optional HTML wrapper applied around each table.
    pub wrap: TableWrapConfig,
    /// Optional class on the table.
    pub class: Option<String>,
    /// Override HTML attributes by alignment name (`left`, `center`, or `right`).
    pub alignment_attributes: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
}

impl Default for TableConfig {
    fn default() -> Self {
        Self {
            max_autocompleted_cells: 10_000,
            wrap: TableWrapConfig::default(),
            class: None,
            alignment_attributes: Default::default(),
        }
    }
}

/// League's `table.wrap` settings.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct TableWrapConfig {
    /// Wrap tables in a separate HTML element.
    pub enabled: bool,
    /// Wrapper tag, for example `div`.
    pub tag: String,
    /// Wrapper HTML attributes.
    pub attributes: std::collections::BTreeMap<String, String>,
    /// Optional wrapper CSS class.
    pub class: Option<String>,
}

impl Default for TableWrapConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            tag: "div".into(),
            attributes: Default::default(),
            class: None,
        }
    }
}

/// League's `footnote` settings.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct FootnoteConfig {
    /// Add a thematic break before the endnotes.
    pub container_add_hr: bool,
    /// Parse anonymous inline footnotes.
    pub enable_inline_footnotes: bool,
    /// Class of the superscript marker.
    pub ref_class: String,
    /// Prefix on marker IDs.
    pub ref_id_prefix: String,
    /// Class of each footnote list item.
    pub footnote_class: String,
    /// Prefix on footnote IDs.
    pub footnote_id_prefix: String,
    /// Class of the footnote container.
    pub container_class: String,
    /// Class of each backlink.
    pub backref_class: String,
    /// Visible backlink symbol.
    pub backref_symbol: String,
}

impl Default for FootnoteConfig {
    fn default() -> Self {
        Self {
            container_add_hr: true,
            enable_inline_footnotes: true,
            ref_class: "footnote-ref".into(),
            ref_id_prefix: "fnref:".into(),
            footnote_class: "footnote".into(),
            footnote_id_prefix: "fn:".into(),
            container_class: "footnotes".into(),
            backref_class: "footnote-backref".into(),
            backref_symbol: "↩".into(),
        }
    }
}

/// League's `disallowed_raw_html` tag filter settings.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct DisallowedRawHtmlConfig {
    /// Case-insensitive HTML tag names whose leading `<` is escaped.
    pub disallowed_tags: Vec<String>,
}

impl Default for DisallowedRawHtmlConfig {
    fn default() -> Self {
        Self {
            disallowed_tags: [
                "title",
                "textarea",
                "style",
                "xmp",
                "iframe",
                "noembed",
                "noframes",
                "script",
                "plaintext",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        }
    }
}

/// Settings equivalent to PHP's `config/markdown.php`, with Rust resource limits.
///
/// ```
/// use laravel_rust_markdown_core::MarkdownConfig;
/// let config = MarkdownConfig { allow_unsafe_links: false, ..Default::default() };
/// assert!(config.views);
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct MarkdownConfig {
    /// Whether the service provider installs view integration.
    pub views: bool,
    /// Built-in syntax and renderer extensions.
    pub extensions: Vec<Extension>,
    /// HTML separator settings.
    pub renderer: RendererConfig,
    /// Standard emphasis and list delimiters.
    pub commonmark: CommonMarkConfig,
    /// Treatment of raw HTML.
    pub html_input: HtmlInput,
    /// Permit risky link and image URLs, as PHP does by default.
    pub allow_unsafe_links: bool,
    /// Soft limit on supported block openings. Excess markers remain text.
    pub max_nesting_level: usize,
    /// League's delimiter budget. When finite, reject a source line containing more than
    /// this many potential delimiter characters, before parsing.
    pub max_delimiters_per_line: usize,
    /// Hard AST depth limit checked before owned snapshot and rendering.
    pub max_parse_depth: usize,
    /// Input byte limit checked before parsing, or `None` for no byte limit.
    pub max_input_bytes: Option<usize>,
    /// Heading slug normalization.
    pub slug_normalizer: SlugNormalizerConfig,
    /// Heading permalink rendering.
    pub heading_permalink: HeadingPermalinkConfig,
    /// Table rendering settings.
    pub table: TableConfig,
    /// Footnote rendering settings.
    pub footnote: FootnoteConfig,
    /// GFM raw HTML tag filter settings.
    pub disallowed_raw_html: DisallowedRawHtmlConfig,
}

impl Default for MarkdownConfig {
    fn default() -> Self {
        Self {
            views: true,
            extensions: vec![Extension::CommonMarkCore, Extension::Table],
            renderer: RendererConfig::default(),
            commonmark: CommonMarkConfig::default(),
            html_input: HtmlInput::Strip,
            allow_unsafe_links: true,
            max_nesting_level: usize::MAX,
            max_delimiters_per_line: usize::MAX,
            max_parse_depth: 256,
            max_input_bytes: None,
            slug_normalizer: SlugNormalizerConfig::default(),
            heading_permalink: HeadingPermalinkConfig::default(),
            table: TableConfig::default(),
            footnote: FootnoteConfig::default(),
            disallowed_raw_html: DisallowedRawHtmlConfig::default(),
        }
    }
}
