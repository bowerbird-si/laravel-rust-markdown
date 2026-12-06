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
    if c.max_delimiters_per_line != usize::MAX
        && source.lines().any(|line| {
            line.bytes()
                .filter(|b| matches!(b, b'*' | b'_' | b'~' | b'\'' | b'"'))
                .nth(c.max_delimiters_per_line)
                .is_some()
        })
    {
        return Err(MarkdownError::DelimiterLimitExceeded);
    }

    let lines = Lines::new(source);
    let arena = Arena::new();
    let root = comrak::parse_document(&arena, source, &options);
    check_depth(root, c.max_parse_depth)?;
    let markers = block_edits(root, &lines, env);
    if markers.is_empty() {
        trim_tables(root, c.table.max_autocompleted_cells);
        return Ok(Document(snapshot(root, &lines)));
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
    trim_tables(root, c.table.max_autocompleted_cells);
    Ok(Document(snapshot(root, &Lines::new(&rewritten))))
}

fn trim_tables(root: Parsed<'_>, limit: usize) {
    // Comrak marks synthesized cells with an inverted column range. Preserve explicitly
    // empty cells and stop at the first row that cannot be completed, as League does.
    for table in root
        .descendants()
        .filter(|n| matches!(n.data.borrow().value, NodeValue::Table(_)))
    {
        let mut remaining = limit;
        let mut row = table.first_child().and_then(|header| header.next_sibling());
        while let Some(current) = row {
            row = current.next_sibling();
            let mut prev_end = 0usize;
            let mut missing = 0usize;
            for (index, cell) in current.children().enumerate() {
                let pos = cell.data.borrow().sourcepos;
                // In Comrak's table parser, every parsed cell k > 0 starts at least two columns
                // past cell k-1's end (past the separating pipe), whereas synthesized cells all
                // receive `start = prev_end + 1` and `end = prev_end`. Cell 0 is always parsed.
                if index > 0
                    && prev_end.checked_add(1) == Some(pos.start.column)
                    && pos.end.column == prev_end
                {
                    missing += 1;
                } else {
                    prev_end = pos.end.column;
                }
            }
            if let Some(next) = remaining.checked_sub(missing) {
                remaining = next;
            } else {
                current.detach();
                while let Some(excess) = row {
                    row = excess.next_sibling();
                    excess.detach();
                }
            }
        }
    }
}

fn check_depth(root: Parsed<'_>, limit: usize) -> Result<(), MarkdownError> {
    // Keep the owned tree bounded even when the caller configures a very large limit.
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
        let line = location.line.checked_sub(1)?;
        let start = *self.offsets.get(line)?;
        // Source columns are byte offsets. Bound the lookup by the next line,
        // without scanning any bytes on the current line.
        let end = self
            .offsets
            .get(line + 1)
            .map_or(self.source.len(), |next| next - 1);
        let offset = start.checked_add(location.column.checked_sub(1)?)?;
        (offset <= end && self.source.is_char_boundary(offset)).then_some(offset)
    }

    fn delimiter(&self, location: LineColumn) -> Option<char> {
        self.source.get(self.offset(location)?..)?.chars().next()
    }
}

// Lists use one level for the list and one for the item, as in League's block parser.
// Comrak's AST identifies actual markers, so the rewriting does not touch fenced code,
// or delimiter-looking text that was not parsed as a supported block opener.
fn block_edits(root: Parsed<'_>, lines: &Lines<'_>, env: &Environment) -> BTreeMap<usize, String> {
    let c = env.config();
    let mut edits = BTreeMap::<usize, String>::new();
    if c.max_nesting_level == usize::MAX && c.commonmark.unordered_list_markers == ['-', '+', '*'] {
        return edits;
    }
    let mut pending = vec![(root, 0usize, false, false, None)];
    while let Some((node, depth, over_nesting_item, disallowed_marker_item, flatten_column)) = pending.pop() {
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
                next = next.saturating_add(1);
            }
            NodeValue::List(list) => {
                let over_nesting = depth >= c.max_nesting_level;
                let disallowed_marker = list.list_type == ListType::Bullet
                    && !c
                        .commonmark
                        .unordered_list_markers
                        .contains(&char::from(list.bullet_char));
                next = next.saturating_add(1);
                pending.extend(node.children().enumerate().map(|(index, child)| {
                    let item_over_nesting = over_nesting || (index != 0 && next >= c.max_nesting_level);
                    let child_depth = if disallowed_marker && !item_over_nesting {
                        depth
                    } else {
                        next
                    };
                    (
                        child,
                        child_depth,
                        item_over_nesting,
                        disallowed_marker && !item_over_nesting,
                        flatten_column,
                    )
                }));
                continue;
            }
            NodeValue::Item(_) | NodeValue::TaskItem(_) => {
                if over_nesting_item || disallowed_marker_item {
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
                            if over_nesting_item && indentation != 0 && c.max_nesting_level != usize::MAX {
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
                    if over_nesting_item {
                        // Flatten nested containers under an over-depth list item.
                        pending.extend(
                            node.children()
                                .map(|child| (child, c.max_nesting_level, false, false, Some(baseline))),
                        );
                    } else {
                        // A disabled parent bullet does not consume a nesting level and must
                        // leave enabled child markers (e.g. `+` under disabled `-`) intact.
                        pending.extend(
                            node.children()
                                .map(|child| (child, depth, false, false, flatten_column)),
                        );
                    }
                    continue;
                }
                next = next.saturating_add(1);
            }
            NodeValue::Heading(heading) if depth >= c.max_nesting_level => {
                let marker = if heading.setext {
                    // Comrak's heading span ends on the underline.
                    let line = ast.sourcepos.end.line;
                    lines.offset(LineColumn { line, column: 1 }).and_then(|start| {
                        let end = lines.offsets.get(line).copied().unwrap_or(lines.source.len());
                        lines.source[start..end].rfind(['-', '=']).map(|i| start + i)
                    })
                } else {
                    lines.offset(ast.sourcepos.start)
                };
                if let Some(marker) = marker {
                    edits.insert(marker, "\\".into());
                }
            }
            NodeValue::ThematicBreak(_) if depth >= c.max_nesting_level => {
                if let Some(offset) = lines.offset(ast.sourcepos.start) {
                    edits.insert(offset, "\\".into());
                }
            }
            _ => {}
        }
        pending.extend(
            node.children()
                .filter(|child| child.data.borrow().value.block())
                .map(|child| (child, next, false, false, flatten_column)),
        );
    }
    edits
}

fn snapshot(root: Parsed<'_>, lines: &Lines<'_>) -> Node {
    struct Frame {
        node: Node,
        parent_tight: bool,
        tight: bool,
        header: bool,
    }

    let mut stack = Vec::<Frame>::new();
    for edge in root.traverse() {
        match edge {
            NodeEdge::Start(parsed) => {
                let ast = parsed.data.borrow();
                let parent = stack.last();
                let parent_tight = parent.is_some_and(|p| p.tight);
                let mut node = Node::new(Value::Parsed(ast.value.clone()));
                let tight = match &ast.value {
                    NodeValue::List(list) => list.tight,
                    NodeValue::Item(_) | NodeValue::TaskItem(_) => parent_tight,
                    _ => false,
                };
                node.tight = parent_tight && matches!(ast.value, NodeValue::Paragraph);
                node.header_cell = parent.is_some_and(|p| p.header);
                if matches!(ast.value, NodeValue::TableCell)
                    && let (Some(row), Some(table)) = (parent, stack.iter().rev().nth(1))
                    && let Value::Parsed(NodeValue::Table(table)) = &table.node.value
                {
                    node.alignment = table.alignments.get(row.node.children.len()).copied();
                }
                if matches!(ast.value, NodeValue::Emph(_) | NodeValue::Strong(_)) {
                    node.delimiter = lines
                        .delimiter(ast.sourcepos.start)
                        .filter(|c| matches!(c, '*' | '_'));
                }
                let header = matches!(&ast.value, NodeValue::TableRow(row) if row.header);
                stack.push(Frame {
                    node,
                    parent_tight,
                    tight,
                    header,
                });
            }
            NodeEdge::End(_) => {
                let Some(Frame {
                    mut node,
                    parent_tight,
                    ..
                }) = stack.pop()
                else {
                    unreachable!("AST traversal ends only opened nodes");
                };
                finish_task_item(&mut node, parent_tight);
                if let Some(parent) = stack.last_mut() {
                    parent.node.children.push(node);
                } else {
                    return node;
                }
            }
        }
    }
    unreachable!("AST traversal has a root");
}

fn finish_task_item(node: &mut Node, parent_tight: bool) {
    if let Value::Parsed(NodeValue::TaskItem(task)) = &node.value {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MarkdownConfig, MarkdownConverter};

    #[test]
    fn line_offsets_cover_long_flat_input_in_reverse_order() -> Result<(), MarkdownError> {
        // Every lookup addresses its line directly. Walking these positions backwards
        // also guards against an optimization that only works for monotonic lookups.
        const SPANS: usize = 32_768;
        let mut source = "*é* **x** ".repeat(SPANS);
        let newline = source.len();
        source.push_str("\nlast");
        let lines = Lines::new(&source);
        for i in (0..SPANS).rev() {
            let start = i * "*é* **x** ".len();
            assert_eq!(
                lines.offset(LineColumn {
                    line: 1,
                    column: start + 1
                }),
                Some(start)
            );
            assert_eq!(
                lines.offset(LineColumn {
                    line: 1,
                    column: start + 3
                }),
                None
            );
        }
        assert_eq!(
            lines.offset(LineColumn {
                line: 1,
                column: newline + 1
            }),
            Some(newline)
        );
        assert_eq!(
            lines.offset(LineColumn {
                line: 1,
                column: newline + 2
            }),
            None
        );
        assert_eq!(lines.offset(LineColumn { line: 2, column: 1 }), Some(newline + 1));
        let html = MarkdownConverter::new(Environment::new(MarkdownConfig::default())).convert(&source)?;
        assert_eq!(html.content().matches("<em>é</em>").count(), SPANS);
        assert_eq!(html.content().matches("<strong>x</strong>").count(), SPANS);
        Ok(())
    }
}
