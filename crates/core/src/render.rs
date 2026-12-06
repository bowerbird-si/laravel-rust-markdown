use std::{collections::BTreeMap, fmt};

use comrak::nodes::{ListType, NodeFootnoteDefinition, NodeValue, TableAlignment};

use crate::{
    Environment, Extension, HtmlInput, MarkdownError, NodeKind, NodeRef, PermalinkPosition,
    document::{Document, Node, Value},
    slug::History,
};

/// League's renderer interface. Returning `Ok(None)` defers to the next renderer.
///
/// For instance a strikethrough renderer can return `<s>` around `ctx.render_children(node)?`.
pub trait NodeRenderer: Send + Sync {
    /// Render this node, or fall through without emitting output.
    fn render(
        &self,
        node: &NodeRef<'_>,
        ctx: &mut RenderContext<'_, '_>,
    ) -> Result<Option<String>, MarkdownError>;
}

/// League's HTML element helper. Attribute values are escaped, while the body
/// must be trusted, already-rendered HTML.
///
/// ```
/// use laravel_rust_markdown_core::HtmlElement;
/// let mut el = HtmlElement::new("s", "old");
/// el.set_attribute("class", "obsolete");
/// assert_eq!(el.to_string(), "<s class=\"obsolete\">old</s>");
/// ```
pub struct HtmlElement {
    tag: String,
    attributes: Vec<(String, String)>,
    body: String,
    void: bool,
}

impl HtmlElement {
    /// Construct a normal opening and closing tag around an HTML body.
    pub fn new(tag: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            tag: tag.into(),
            attributes: Vec::new(),
            body: body.into(),
            void: false,
        }
    }

    /// Construct a self-closing element such as League's `<hr />`.
    pub fn void(tag: impl Into<String>) -> Self {
        Self {
            void: true,
            ..Self::new(tag, "")
        }
    }

    /// Set an HTML attribute while retaining attribute insertion order.
    pub fn set_attribute(&mut self, name: impl Into<String>, value: impl Into<String>) -> &mut Self {
        let name = name.into();
        let value = value.into();
        if let Some((_, current)) = self.attributes.iter_mut().find(|(key, _)| *key == name) {
            *current = value;
        } else {
            self.attributes.push((name, value));
        }
        self
    }

    /// Read one attribute, if set.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_str())
    }
}

impl fmt::Display for HtmlElement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{}", self.tag)?;
        for (name, value) in &self.attributes {
            write!(f, " {name}=\"{}\"", escape(value, true))?;
        }
        if self.void {
            f.write_str(" />")
        } else {
            write!(f, ">{}</{}>", self.body, self.tag)
        }
    }
}

struct State<'env> {
    env: &'env Environment,
    document_slugs: History,
    tag_filter: Option<regex::Regex>,
}

/// The active League-style child renderer and renderer chain.
pub struct RenderContext<'call, 'env> {
    state: &'call mut State<'env>,
    next: usize,
    current: &'call Node,
    attrs: BTreeMap<String, String>,
}

impl RenderContext<'_, '_> {
    /// Render children in order, honoring other registered renderers and separators.
    pub fn render_children(&mut self, node: &NodeRef<'_>) -> Result<String, MarkdownError> {
        self.state.children(node.0)
    }

    /// Delegate the current node to the next renderer, then to the built-in renderer.
    pub fn render_default(&mut self, node: &NodeRef<'_>) -> Result<String, MarkdownError> {
        if !std::ptr::eq(self.current, node.0) {
            return self.state.node(node.0, 0, node.0.attributes.clone());
        }
        self.state.node(node.0, self.next, self.attrs.clone())
    }

    /// Add an attribute before delegating, as League's custom list-item renderer does.
    ///
    /// The attribute applies only to this node, not to nested lists or other descendants.
    pub fn render_default_with_attribute(
        &mut self,
        node: &NodeRef<'_>,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<String, MarkdownError> {
        if !std::ptr::eq(self.current, node.0) {
            return Err(MarkdownError::Render(
                "cannot decorate a different renderer's node".into(),
            ));
        }
        let mut attrs = self.attrs.clone();
        attrs.insert(name.into(), value.into());
        self.state.node(node.0, self.next, attrs)
    }

    /// Borrow the active output configuration and renderer registry.
    pub fn environment(&self) -> &Environment {
        self.state.env
    }
}

pub(crate) fn render(document: &Document, env: &Environment) -> Result<String, MarkdownError> {
    let tags = &env.config().disallowed_raw_html.disallowed_tags;
    let tag_filter = if env.has(Extension::DisallowedRawHtml) && !tags.is_empty() {
        let tags = tags
            .iter()
            .map(|t| regex::escape(t))
            .collect::<Vec<_>>()
            .join("|");
        Some(
            regex::Regex::new(&format!(r"(?i-u)<(/?(?:{tags})(?:[\s/>]|$))"))
                .map_err(|error| MarkdownError::Configuration(error.to_string()))?,
        )
    } else {
        None
    };
    State {
        env,
        document_slugs: History::default(),
        tag_filter,
    }
    .node(&document.0, 0, BTreeMap::new())
}

impl State<'_> {
    fn node(
        &mut self,
        node: &Node,
        start: usize,
        attrs: BTreeMap<String, String>,
    ) -> Result<String, MarkdownError> {
        let env = self.env;
        let view = NodeRef(node);
        if let Some(renderers) = env.renderers.get(&view.kind()) {
            for (i, (_, renderer)) in renderers.iter().enumerate().skip(start) {
                let mut ctx = RenderContext {
                    state: self,
                    next: i + 1,
                    current: node,
                    attrs: attrs.clone(),
                };
                if let Some(html) = renderer.render(&view, &mut ctx)? {
                    return Ok(html);
                }
            }
        }
        self.builtin(node, attrs)
    }

    fn children(&mut self, node: &Node) -> Result<String, MarkdownError> {
        self.siblings(node.children.iter())
    }

    fn siblings<'n>(&mut self, nodes: impl Iterator<Item = &'n Node>) -> Result<String, MarkdownError> {
        let mut out = String::new();
        for (i, child) in nodes.enumerate() {
            if i != 0 && is_block(child) {
                out.push_str(&self.env.config().renderer.block_separator);
            }
            out.push_str(&self.node(child, 0, child.attributes.clone())?);
        }
        Ok(out)
    }

    fn builtin(&mut self, node: &Node, attrs: BTreeMap<String, String>) -> Result<String, MarkdownError> {
        use NodeValue as N;
        let c = self.env.config();
        let inner = c.renderer.inner_separator.as_str();
        let element = |tag: &str, body: String| element_with_attrs(tag, body, &attrs).to_string();
        let Value::Parsed(value) = &node.value else {
            let checked = NodeRef(node).checked().unwrap_or(false);
            let attr = if checked { " checked=\"\"" } else { "" };
            return Ok(format!("<input{attr} disabled=\"\" type=\"checkbox\"> "));
        };

        Ok(match value {
            N::Document => self.document(node)?,
            N::Paragraph if node.tight => self.children(node)?,
            N::Paragraph => element("p", self.children(node)?),
            N::Heading(h) => self.heading(node, h.level, &attrs)?,
            N::ThematicBreak(_) => "<hr />".into(),
            N::BlockQuote => element("blockquote", format!("{inner}{}{inner}", self.children(node)?)),
            N::List(list) => {
                let tag = if list.list_type == ListType::Ordered {
                    "ol"
                } else {
                    "ul"
                };
                let body = format!("{inner}{}{inner}", self.children(node)?);
                let mut result = element_with_attrs(tag, body, &attrs);
                if list.list_type == ListType::Ordered && list.start != 1 {
                    result.set_attribute("start", list.start.to_string());
                }
                result.to_string()
            }
            N::Item(_) | N::TaskItem(_) => {
                let mut body = self.children(node)?;
                if node.children.first().is_some_and(|n| is_block(n) && !n.tight) {
                    body.insert(0, '\n');
                }
                if node.children.last().is_some_and(|n| is_block(n) && !n.tight) {
                    body.push('\n');
                }
                element("li", body)
            }
            N::CodeBlock(code) => {
                let mut content = element_with_attrs("code", escape(&code.literal, true), &attrs);
                if let Some(language) = code.info.split_whitespace().next() {
                    content.set_attribute("class", format!("language-{language}"));
                }
                format!("<pre>{content}</pre>")
            }
            N::HtmlBlock(raw) => self.raw(raw.literal.strip_suffix('\n').unwrap_or(&raw.literal)),
            N::HtmlInline(raw) => self.raw(raw),
            N::Text(text) => escape(text, true),
            N::Code(code) => element("code", escape(&code.literal, true)),
            N::SoftBreak => c.renderer.soft_break.clone(),
            N::LineBreak => "<br />\n".into(),
            N::Emph(_) => self.emphasis(node, false, &attrs)?,
            N::Strong(_) => self.emphasis(node, true, &attrs)?,
            N::Strikethrough(_) => element("del", self.children(node)?),
            N::Link(link) => {
                let mut html = element_with_attrs("a", self.children(node)?, &attrs);
                if c.allow_unsafe_links || !unsafe_link(&link.url) {
                    html.set_attribute("href", url(&link.url));
                }
                if !link.title.is_empty() {
                    html.set_attribute("title", &link.title);
                }
                html.to_string()
            }
            N::Image(link) => {
                let src = if c.allow_unsafe_links || !unsafe_link(&link.url) {
                    url(&link.url)
                } else {
                    String::new()
                };
                let mut html = HtmlElement::void("img");
                for (key, value) in attrs {
                    html.set_attribute(key, value);
                }
                html.set_attribute("src", src)
                    .set_attribute("alt", NodeRef(node).text());
                if !link.title.is_empty() {
                    html.set_attribute("title", &link.title);
                }
                html.to_string()
            }
            N::Table(_) => self.table(node, &attrs)?,
            N::TableRow(_) => element("tr", format!("{inner}{}{inner}", self.children(node)?)),
            N::TableCell => {
                let tag = if node.header_cell { "th" } else { "td" };
                let mut cell = element_with_attrs(tag, self.children(node)?, &attrs);
                let alignment = match node.alignment {
                    Some(TableAlignment::Left) => Some("left"),
                    Some(TableAlignment::Right) => Some("right"),
                    Some(TableAlignment::Center) => Some("center"),
                    _ => None,
                };
                if let Some(alignment) = alignment {
                    if let Some(attributes) = c.table.alignment_attributes.get(alignment) {
                        for (name, value) in attributes {
                            cell.set_attribute(name, value);
                        }
                    } else {
                        cell.set_attribute("align", alignment);
                    }
                }
                cell.to_string()
            }
            N::FootnoteReference(r) => {
                let f = &c.footnote;
                let label = r.name.to_lowercase();
                let mut a = HtmlElement::new("a", r.ix.to_string());
                a.set_attribute("class", &f.ref_class)
                    .set_attribute("href", format!("#{}{label}", f.footnote_id_prefix))
                    .set_attribute("role", "doc-noteref");
                let mut sup = HtmlElement::new("sup", a.to_string());
                sup.set_attribute("id", reference_id(&f.ref_id_prefix, &label, r.ref_num));
                sup.to_string()
            }
            N::FootnoteDefinition(f) => self.footnote(node, f, &attrs)?,
            _ => self.children(node)?,
        })
    }

    fn document(&mut self, node: &Node) -> Result<String, MarkdownError> {
        let is_footnote = |node: &&Node| NodeRef(node).kind() == NodeKind::Footnote;
        let mut body = self.siblings(node.children.iter().filter(|n| !is_footnote(n)))?;
        let notes = self.siblings(node.children.iter().filter(is_footnote))?;
        if !notes.is_empty() {
            let config = self.env.config();
            let hr = if config.footnote.container_add_hr {
                "<hr />"
            } else {
                ""
            };
            if !body.is_empty() {
                body.push_str(&config.renderer.block_separator);
            }
            let mut element = HtmlElement::new("div", format!("{hr}<ol>{notes}</ol>"));
            element
                .set_attribute("class", &config.footnote.container_class)
                .set_attribute("role", "doc-endnotes");
            body.push_str(&element.to_string());
        }
        if !body.is_empty() {
            body.push('\n');
        }
        Ok(body)
    }

    fn raw(&self, raw: &str) -> String {
        match self.env.config().html_input {
            HtmlInput::Strip => String::new(),
            HtmlInput::Escape => escape(raw, false),
            HtmlInput::Allow => self.tag_filter.as_ref().map_or_else(
                || raw.to_owned(),
                |filter| filter.replace_all(raw, "&lt;$1").into_owned(),
            ),
        }
    }

    fn emphasis(
        &mut self,
        node: &Node,
        strong: bool,
        attrs: &BTreeMap<String, String>,
    ) -> Result<String, MarkdownError> {
        let c = &self.env.config().commonmark;
        let delimiter = node.delimiter.unwrap_or('*');
        let allowed = (if strong { c.enable_strong } else { c.enable_em })
            && (if delimiter == '_' {
                c.use_underscore
            } else {
                c.use_asterisk
            });
        let body = self.children(node)?;
        if allowed {
            Ok(element_with_attrs(if strong { "strong" } else { "em" }, body, attrs).to_string())
        } else {
            let marker = delimiter.to_string().repeat(if strong { 2 } else { 1 });
            Ok(format!("{marker}{body}{marker}"))
        }
    }

    fn heading(
        &mut self,
        node: &Node,
        level: u8,
        attrs: &BTreeMap<String, String>,
    ) -> Result<String, MarkdownError> {
        let c = self.env.config();
        let cfg = &c.heading_permalink;
        let tag = format!("h{level}");
        let mut body = self.children(node)?;
        let mut attrs = attrs.clone();
        if self.env.has(Extension::HeadingPermalink)
            && (cfg.min_heading_level..=cfg.max_heading_level).contains(&level)
        {
            let slug = self.env.slugger.in_document(
                &NodeRef(node).text(),
                &c.slug_normalizer,
                &mut self.document_slugs,
            );
            let id = prefixed(&cfg.id_prefix, &slug);
            if cfg.apply_id_to_heading {
                attrs.insert("id".into(), id.clone());
            }
            if !cfg.heading_class.is_empty() {
                attrs.insert("class".into(), cfg.heading_class.clone());
            }
            if cfg.insert != PermalinkPosition::None {
                let mut link = HtmlElement::new("a", escape(&cfg.symbol, true).replace('\'', "&#039;"));
                if !cfg.apply_id_to_heading {
                    link.set_attribute("id", id);
                }
                link.set_attribute("href", format!("#{}", prefixed(&cfg.fragment_prefix, &slug)))
                    .set_attribute("class", &cfg.html_class);
                if cfg.aria_hidden {
                    link.set_attribute("aria-hidden", "true")
                        .set_attribute("tabindex", "-1");
                }
                link.set_attribute("title", &cfg.title);
                match cfg.insert {
                    PermalinkPosition::Before => body.insert_str(0, &link.to_string()),
                    PermalinkPosition::After => body.push_str(&link.to_string()),
                    PermalinkPosition::None => {}
                }
            }
        }
        Ok(element_with_attrs(&tag, body, &attrs).to_string())
    }

    fn table(&mut self, node: &Node, attrs: &BTreeMap<String, String>) -> Result<String, MarkdownError> {
        let c = self.env.config();
        let sep = &c.renderer.block_separator;
        let inner = &c.renderer.inner_separator;
        let mut rows = node.children.iter();
        let mut table = String::new();
        if let Some(header) = rows.next() {
            let content = self.node(header, 0, header.attributes.clone())?;
            table.push_str(&format!("<thead>{inner}{content}{inner}</thead>"));
        }
        let content = self.siblings(rows)?;
        if !content.is_empty() {
            table.push_str(&format!("{sep}<tbody>{inner}{content}{inner}</tbody>"));
        }
        let mut result = element_with_attrs("table", format!("{inner}{}{inner}", table.trim()), attrs);
        if let Some(class) = &c.table.class {
            result.set_attribute("class", class);
        }
        if c.table.wrap.enabled {
            let tag = &c.table.wrap.tag;
            if !valid_tag(tag) {
                return Err(MarkdownError::Configuration("invalid table wrapper tag".into()));
            }
            let mut wrap = element_with_attrs(tag, result.to_string(), &c.table.wrap.attributes);
            if let Some(class) = &c.table.wrap.class {
                wrap.set_attribute("class", class);
            }
            return Ok(wrap.to_string());
        }
        Ok(result.to_string())
    }

    fn footnote(
        &mut self,
        node: &Node,
        note: &NodeFootnoteDefinition,
        attrs: &BTreeMap<String, String>,
    ) -> Result<String, MarkdownError> {
        let c = self.env.config();
        let f = &c.footnote;
        let label = note.name.to_lowercase();
        let mut links = String::new();
        for n in 1..=note.total_references {
            let mut a = HtmlElement::new("a", escape(&f.backref_symbol, true).replace('\'', "&#039;"));
            a.set_attribute("class", &f.backref_class)
                .set_attribute("rev", "footnote")
                .set_attribute("href", format!("#{}", reference_id(&f.ref_id_prefix, &label, n)))
                .set_attribute("role", "doc-backlink");
            links.push_str("&nbsp;");
            links.push_str(&a.to_string());
        }
        let mut content = self.children(node)?;
        if let Some(before) = content.strip_suffix("</p>") {
            content = format!("{before}{links}</p>");
        } else {
            content.push_str(&links);
        }
        let mut li = element_with_attrs("li", content, attrs);
        li.set_attribute("class", &f.footnote_class)
            .set_attribute("id", format!("{}{label}", f.footnote_id_prefix))
            .set_attribute("role", "doc-endnote");
        Ok(li.to_string())
    }
}

fn is_block(node: &Node) -> bool {
    matches!(&node.value, Value::Parsed(n) if n.block())
}

fn element_with_attrs(tag: &str, body: String, attrs: &BTreeMap<String, String>) -> HtmlElement {
    let mut html = HtmlElement::new(tag, body);
    for (name, value) in attrs {
        html.set_attribute(name, value);
    }
    html
}

fn valid_tag(tag: &str) -> bool {
    tag.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn prefixed(prefix: &str, slug: &str) -> String {
    if prefix.is_empty() {
        slug.to_owned()
    } else {
        format!("{prefix}-{slug}")
    }
}

fn reference_id(prefix: &str, label: &str, reference: u32) -> String {
    if reference <= 1 {
        format!("{prefix}{label}")
    } else {
        format!("{prefix}{label}__{reference}")
    }
}

fn escape(text: &str, quotes: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' if quotes => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

fn url(input: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~:/?#[]@!$&'()*+,;=%".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn unsafe_link(url: &str) -> bool {
    // Normalize only the prospective scheme. Removing ASCII controls here also
    // catches obscured schemes that League leaves untouched after percent encoding.
    let mut head = String::new();
    let mut input = url.as_bytes().iter().copied();
    while let Some(mut byte) = input.next() {
        if byte == b'%' {
            let hex = |b: u8| char::from(b).to_digit(16).map(|n| n as u8);
            let (Some(a), Some(b)) = (input.next().and_then(hex), input.next().and_then(hex)) else {
                return false;
            };
            byte = (a << 4) | b;
        }
        if byte <= b' ' || byte == 0x7f {
            continue;
        }
        if byte == b':' {
            return match head.as_str() {
                "file" | "javascript" | "vbscript" => true,
                "data" => !["png", "gif", "jpeg", "webp"].iter().any(|kind| {
                    url.split_once(':').is_some_and(|(_, rest)| {
                        rest.to_ascii_lowercase().starts_with(&format!("image/{kind};"))
                    })
                }),
                _ => false,
            };
        }
        if !byte.is_ascii_alphabetic() || head.len() == 10 {
            return false;
        }
        head.push(char::from(byte.to_ascii_lowercase()));
    }
    false
}
