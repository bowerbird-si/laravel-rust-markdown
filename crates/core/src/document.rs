use std::collections::BTreeMap;

use comrak::nodes::{NodeValue, TableAlignment};

/// Stable renderer targets corresponding to League's block and inline node classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NodeKind {
    /// Root of the parsed document.
    Document,
    /// Quote container.
    BlockQuote,
    /// Ordered or unordered list.
    ListBlock,
    /// A list item, including task items.
    ListItem,
    /// Checkbox at the beginning of a task item's first paragraph.
    TaskListItemMarker,
    /// Paragraph of inline content.
    Paragraph,
    /// ATX or setext heading.
    Heading,
    /// Thematic break.
    ThematicBreak,
    /// Fenced or indented code.
    CodeBlock,
    /// Raw block HTML.
    HtmlBlock,
    /// Inline raw HTML.
    HtmlInline,
    /// Literal text.
    Text,
    /// Backtick code span.
    Code,
    /// A line break without a hard-break marker.
    SoftBreak,
    /// An explicit hard break.
    HardBreak,
    /// Emphasis.
    Emphasis,
    /// Strong emphasis.
    Strong,
    /// Strikethrough span.
    Strikethrough,
    /// Hyperlink.
    Link,
    /// Image.
    Image,
    /// Pipe table.
    Table,
    /// Header or body row of a table.
    TableRow,
    /// Header or body cell of a table.
    TableCell,
    /// A footnote reference in the document body.
    FootnoteReference,
    /// A footnote definition.
    Footnote,
    /// A parser node without a package-specific renderer target.
    Other,
}

/// An owned, read-only snapshot of League's parsed document counterpart.
#[derive(Clone, Debug)]
pub struct Document(pub(crate) Node);

impl Document {
    /// Borrow the root node.
    pub fn root(&self) -> NodeRef<'_> {
        NodeRef(&self.0)
    }

    /// Inspect the direct child blocks of the document.
    pub fn blocks(&self) -> impl Iterator<Item = NodeRef<'_>> {
        self.root().children()
    }
}

/// A read-only view of a League-style document node.
///
/// Use `node.first_child().map(|child| child.kind())` to distinguish a direct task marker
/// from one in a nested list.
#[derive(Clone, Copy, Debug)]
pub struct NodeRef<'a>(pub(crate) &'a Node);

impl<'a> NodeRef<'a> {
    /// Return the kind used to dispatch custom renderers.
    pub fn kind(&self) -> NodeKind {
        self.0.kind()
    }

    /// Inspect the node's HTML attributes supplied by the parser or package.
    pub fn attributes(&self) -> &'a BTreeMap<String, String> {
        &self.0.attributes
    }

    /// Get the first child, if present.
    pub fn first_child(&self) -> Option<NodeRef<'a>> {
        self.0.children.first().map(NodeRef)
    }

    /// Inspect children in document order.
    pub fn children(self) -> impl Iterator<Item = NodeRef<'a>> {
        self.0.children.iter().map(NodeRef)
    }

    /// Return the heading level (1 to 6) for heading nodes.
    pub fn heading_level(&self) -> Option<u8> {
        match &self.0.value {
            Value::Parsed(NodeValue::Heading(h)) => Some(h.level),
            _ => None,
        }
    }

    /// Return the literal text or code of text and code nodes.
    pub fn literal(&self) -> Option<&'a str> {
        match &self.0.value {
            Value::Parsed(NodeValue::Text(s)) => Some(s),
            Value::Parsed(NodeValue::Code(c)) => Some(&c.literal),
            Value::Parsed(NodeValue::CodeBlock(c)) => Some(&c.literal),
            Value::Parsed(NodeValue::HtmlBlock(c)) => Some(&c.literal),
            Value::Parsed(NodeValue::HtmlInline(s)) => Some(s),
            _ => None,
        }
    }

    /// Return the checked state for a task marker.
    pub fn checked(&self) -> Option<bool> {
        match self.0.value {
            Value::TaskMarker(checked) => Some(checked),
            _ => None,
        }
    }

    /// Collect descendant text, without inline HTML tags or markup.
    pub fn text(&self) -> String {
        self.0.text(false)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Value {
    Parsed(NodeValue),
    TaskMarker(bool),
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub value: Value,
    pub children: Vec<Node>,
    pub attributes: BTreeMap<String, String>,
    pub tight: bool,
    pub delimiter: Option<char>,
    pub header_cell: bool,
    pub alignment: Option<TableAlignment>,
}

impl Node {
    pub fn new(value: Value) -> Self {
        Self {
            value,
            children: Vec::new(),
            attributes: BTreeMap::new(),
            tight: false,
            delimiter: None,
            header_cell: false,
            alignment: None,
        }
    }

    fn kind(&self) -> NodeKind {
        use NodeKind as K;
        match &self.value {
            Value::TaskMarker(_) => K::TaskListItemMarker,
            Value::Parsed(value) => match value {
                NodeValue::Document => K::Document,
                NodeValue::BlockQuote => K::BlockQuote,
                NodeValue::List(_) => K::ListBlock,
                NodeValue::Item(_) | NodeValue::TaskItem(_) => K::ListItem,
                NodeValue::Paragraph => K::Paragraph,
                NodeValue::Heading(_) => K::Heading,
                NodeValue::ThematicBreak(_) => K::ThematicBreak,
                NodeValue::CodeBlock(_) => K::CodeBlock,
                NodeValue::HtmlBlock(_) => K::HtmlBlock,
                NodeValue::HtmlInline(_) => K::HtmlInline,
                NodeValue::Text(_) => K::Text,
                NodeValue::Code(_) => K::Code,
                NodeValue::SoftBreak => K::SoftBreak,
                NodeValue::LineBreak => K::HardBreak,
                NodeValue::Emph(_) => K::Emphasis,
                NodeValue::Strong(_) => K::Strong,
                NodeValue::Strikethrough(_) => K::Strikethrough,
                NodeValue::Link(_) => K::Link,
                NodeValue::Image(_) => K::Image,
                NodeValue::Table(_) => K::Table,
                NodeValue::TableRow(_) => K::TableRow,
                NodeValue::TableCell => K::TableCell,
                NodeValue::FootnoteReference(_) => K::FootnoteReference,
                NodeValue::FootnoteDefinition(_) => K::Footnote,
                _ => K::Other,
            },
        }
    }

    pub(crate) fn text(&self, include_html: bool) -> String {
        let mut text = String::new();
        let mut pending = vec![self];
        while let Some(node) = pending.pop() {
            match &node.value {
                Value::Parsed(NodeValue::Text(s)) => text.push_str(s),
                Value::Parsed(NodeValue::Code(c)) => text.push_str(&c.literal),
                Value::Parsed(NodeValue::HtmlInline(s)) if include_html => text.push_str(s),
                Value::Parsed(NodeValue::SoftBreak | NodeValue::LineBreak) => text.push('\n'),
                _ => pending.extend(node.children.iter().rev()),
            }
        }
        text
    }
}
