use std::collections::BTreeMap;

use comrak::{
    Arena, Options,
    arena_tree::NodeEdge,
    nodes::{LineColumn, ListType, Node as Parsed, NodeValue},
};

use crate::{
    Environment, Extension, MarkdownError,
    document::{Document, Node, Value},
};

pub(crate) fn parse(input: &str, env: &Environment) -> Result<Document, MarkdownError> {
    let c = env.config();
    if c.max_input_bytes.is_some_and(|max| input.len() > max) {
        return Err(MarkdownError::InputTooLarge);
    }

    let mut options = Options::default();
    options.extension.table = env.has(Extension::Table);
    options.extension.strikethrough = env.has(Extension::Strikethrough);
    options.extension.tasklist = env.has(Extension::TaskList);
    options.extension.autolink = env.has(Extension::Autolink);
    options.extension.footnotes = env.has(Extension::Footnote);
    options.extension.inline_footnotes = options.extension.footnotes && c.footnote.enable_inline_footnotes;
    options.parse.smart = env.has(Extension::SmartPunct);
    // Source bytes are needed to identify the delimiter family and to selectively escape
    // real block openers, leaving literal markers in code and raw HTML untouched.
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n").replace('\0', "�");
    let source = normalized.strip_prefix('\u{feff}').unwrap_or(&normalized);
    let lines = Lines::new(source);
    let arena = Arena::new();
    let root = comrak::parse_document(&arena, source, &options);
    // Check before flattening and before doing any recursive work on this tree.
    check_depth(root, c.max_parse_depth)?;
    let markers = block_edits(root, &lines, env);
    if markers.is_empty() {
        return Ok(Document(snapshot(root, &lines, false, false, None)));
    }

    let mut rewritten = String::with_capacity(source.len().saturating_add(markers.len()));
    let mut start = 0;
    for (offset, replacement) in markers {
        rewritten.push_str(&source[start..offset]);
        rewritten.push_str(&replacement);
        start = offset;
    }
    rewritten.push_str(&source[start..]);
    let arena = Arena::new();
    let root = comrak::parse_document(&arena, &rewritten, &options);
    check_depth(root, c.max_parse_depth)?;
    Ok(Document(snapshot(
        root,
        &Lines::new(&rewritten),
        false,
        false,
        None,
    )))
}

fn check_depth(root: Parsed<'_>, limit: usize) -> Result<(), MarkdownError> {
    // Comrak's traversal and arena destruction are iterative. Bound the depth of the
    // recursive owned tree even if an application accidentally configures a huge limit.
    let limit = limit.min(512);
    let mut depth = 0;
    for edge in root.traverse() {
        match edge {
            NodeEdge::Start(_) => {
                if depth > limit {
                    return Err(MarkdownError::NestingLimitExceeded);
                }
                depth += 1;
            }
            NodeEdge::End(_) => depth -= 1,
        }
    }
    Ok(())
}

struct Lines<'a> {
    source: &'a str,
    offsets: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            offsets: std::iter::once(0)
                .chain(source.match_indices('\n').map(|(i, _)| i + 1))
                .collect(),
        }
    }

    fn offset(&self, location: LineColumn) -> Option<usize> {
        let start = *self.offsets.get(location.line.checked_sub(1)?)?;
        let offset = start.checked_add(location.column.checked_sub(1)?)?;
        let rest = self.source.get(start..offset)?;
        (!rest.contains('\n')).then_some(offset)
    }

    fn delimiter(&self, location: LineColumn) -> Option<char> {
        self.source.get(self.offset(location)?..)?.chars().next()
    }
}

// Lists use one level for the list and one for the item, as in League's block parser.
// Comrak's AST identifies actual markers, so the rewriting does not touch fenced code,
// thematic rules, or delimiter-looking text that was not parsed as a block opener.
fn block_edits(root: Parsed<'_>, lines: &Lines<'_>, env: &Environment) -> BTreeMap<usize, String> {
    let c = env.config();
    let mut edits = BTreeMap::<usize, String>::new();
    let mut pending = vec![(root, 0, false, None)];
    while let Some((node, depth, rejected_list, flatten_column)) = pending.pop() {
        let ast = node.data.borrow();
        let mut next = depth;

        match &ast.value {
            NodeValue::BlockQuote => {
                if depth >= c.max_nesting_level {
                    let start = ast.sourcepos.start;
                    if let Some(offset) = lines.offset(start) {
                        let prefix_start = lines.offsets[start.line - 1];
                        let prefix = &lines.source[prefix_start..offset];
                        for line_start in lines
                            .offsets
                            .iter()
                            .skip(start.line - 1)
                            .take(ast.sourcepos.end.line.saturating_sub(start.line) + 1)
                        {
                            if lines.source[*line_start..]
                                .strip_prefix(prefix)
                                .is_some_and(|tail| tail.starts_with('>'))
                            {
                                edits.insert(line_start + prefix.len(), "\\".into());
                            }
                        }
                    }
                    continue;
                }
                next += 1;
            }
            NodeValue::List(list) => {
                let rejected = depth >= c.max_nesting_level
                    || (list.list_type == ListType::Bullet
                        && !c
                            .commonmark
                            .unordered_list_markers
                            .contains(&char::from(list.bullet_char)));
                next += 1;
                pending.extend(node.children().enumerate().map(|(index, child)| {
                    (
                        child,
                        next,
                        rejected || (index != 0 && next >= c.max_nesting_level),
                        flatten_column,
                    )
                }));
                continue;
            }
            NodeValue::Item(_) | NodeValue::TaskItem(_) => {
                if rejected_list {
                    let baseline = flatten_column.unwrap_or(ast.sourcepos.start.column);
                    if let Some(offset) = lines.offset(ast.sourcepos.start) {
                        let marker = lines.source.as_bytes()[offset..]
                            .iter()
                            .take_while(|b| b.is_ascii_digit())
                            .count();
                        if let Some(b'-' | b'+' | b'*' | b'.' | b')') =
                            lines.source.as_bytes().get(offset + marker)
                        {
                            edits.insert(offset + marker, "\\".into());
                            let indentation = ast.sourcepos.start.column.saturating_sub(baseline);
                            if indentation != 0 {
                                // Comrak trims continuation indentation before inline parsing.
                                // Preserve the whitespace beyond the first flattened list marker.
                                let whitespace = "&#32;".repeat(indentation);
                                edits
                                    .entry(offset)
                                    .and_modify(|edit| edit.insert_str(0, &whitespace))
                                    .or_insert(whitespace);
                            }
                        }
                    }
                    // Protect nested markers too when the containing list is rejected.
                    pending.extend(
                        node.children()
                            .map(|child| (child, c.max_nesting_level, false, Some(baseline))),
                    );
                    continue;
                }
                next += 1;
            }
            _ => {}
        }
        pending.extend(node.children().map(|child| (child, next, false, flatten_column)));
    }
    edits
}

fn snapshot(
    parsed: Parsed<'_>,
    lines: &Lines<'_>,
    parent_tight: bool,
    header: bool,
    alignments: Option<&[comrak::nodes::TableAlignment]>,
) -> Node {
    let ast = parsed.data.borrow();
    let mut node = Node::new(Value::Parsed(ast.value.clone()));
    let child_tight = match &ast.value {
        NodeValue::List(list) => list.tight,
        NodeValue::Item(_) | NodeValue::TaskItem(_) => parent_tight,
        _ => false,
    };
    node.tight = parent_tight && matches!(ast.value, NodeValue::Paragraph);
    let next_alignments = match &ast.value {
        NodeValue::Table(table) => Some(table.alignments.as_slice()),
        NodeValue::TableRow(_) => alignments,
        _ => None,
    };
    let next_header = matches!(&ast.value, NodeValue::TableRow(row) if row.header);
    node.header_cell = header;
    if matches!(ast.value, NodeValue::Emph(_) | NodeValue::Strong(_)) {
        node.delimiter = lines
            .delimiter(ast.sourcepos.start)
            .filter(|c| matches!(c, '*' | '_'));
    }
    for (i, child) in parsed.children().enumerate() {
        let mut child = snapshot(child, lines, child_tight, next_header, next_alignments);
        if matches!(ast.value, NodeValue::TableRow(_)) {
            child.alignment = alignments.and_then(|a| a.get(i)).copied();
        }
        node.children.push(child);
    }
    if let NodeValue::TaskItem(task) = &ast.value {
        let marker = task.symbol.is_some();
        if let Some(paragraph) = node.children.first_mut()
            && matches!(paragraph.value, Value::Parsed(NodeValue::Paragraph))
        {
            if paragraph.children.is_empty() {
                let literal = if marker { "[x]" } else { "[ ]" };
                paragraph
                    .children
                    .push(Node::new(Value::Parsed(NodeValue::Text(literal.into()))));
            } else {
                paragraph.children.insert(0, Node::new(Value::TaskMarker(marker)));
            }
        } else {
            let literal = if marker { "[x]" } else { "[ ]" };
            let mut paragraph = Node::new(Value::Parsed(NodeValue::Paragraph));
            paragraph.tight = parent_tight;
            paragraph
                .children
                .push(Node::new(Value::Parsed(NodeValue::Text(literal.into()))));
            node.children.insert(0, paragraph);
        }
    }
    node
}
