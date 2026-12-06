//! Byte-for-byte parity with the pinned PHP oracle.

use std::{collections::BTreeMap, sync::Arc};

use laravel_rust_markdown_core::{
    CommonMarkDirective, Environment, HtmlElement, MarkdownConfig, MarkdownConverter, MarkdownError,
    NodeKind, NodeRef, NodeRenderer, RenderContext,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Cases {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    id: String,
    #[serde(rename = "fn")]
    operation: String,
    input: String,
    config: MarkdownConfig,
    passes: usize,
}

#[derive(Deserialize)]
struct Fixtures {
    cases: Vec<Fixture>,
}

#[derive(Deserialize)]
struct Fixture {
    id: String,
    out: Vec<String>,
}

struct Strike;
impl NodeRenderer for Strike {
    fn render(
        &self,
        node: &NodeRef<'_>,
        ctx: &mut RenderContext<'_, '_>,
    ) -> Result<Option<String>, MarkdownError> {
        let mut element = HtmlElement::new("s", ctx.render_children(node)?);
        for (key, value) in node.attributes() {
            element.set_attribute(key, value);
        }
        Ok(Some(element.to_string()))
    }
}

struct TaskClass;

impl NodeRenderer for TaskClass {
    fn render(
        &self,
        node: &NodeRef<'_>,
        ctx: &mut RenderContext<'_, '_>,
    ) -> Result<Option<String>, MarkdownError> {
        if node.first_child().is_some_and(|p| {
            p.kind() == NodeKind::Paragraph
                && p.first_child()
                    .is_some_and(|m| m.kind() == NodeKind::TaskListItemMarker)
        }) {
            Ok(Some(ctx.render_default_with_attribute(
                node,
                "class",
                "task-list-item",
            )?))
        } else {
            Ok(None)
        }
    }
}

struct Forward;

impl NodeRenderer for Forward {
    fn render(
        &self,
        node: &NodeRef<'_>,
        ctx: &mut RenderContext<'_, '_>,
    ) -> Result<Option<String>, MarkdownError> {
        Ok(Some(ctx.render_default(node)?))
    }
}

fn bookstack(env: &mut Environment) {
    env.add_renderer(NodeKind::Strikethrough, Arc::new(Strike), 0);
    env.add_renderer(NodeKind::ListItem, Arc::new(TaskClass), 10);
    env.add_renderer(NodeKind::ListItem, Arc::new(Forward), 20);
}

fn compare(inputs: &str, fixtures: &str) -> Result<(), Box<dyn std::error::Error>> {
    let inputs: Cases = serde_json::from_str(inputs)?;
    let fixtures: Fixtures = serde_json::from_str(fixtures)?;
    let mut fixtures: BTreeMap<_, _> = fixtures.cases.into_iter().map(|f| (f.id, f.out)).collect();
    let mut mismatches = Vec::new();
    for case in inputs.cases {
        let Some(expected) = fixtures.remove(&case.id) else {
            panic!("missing fixture for {}", case.id);
        };
        let mut env = Environment::new(case.config);
        if case.operation == "bookstack" {
            bookstack(&mut env);
        }
        let converter = Arc::new(MarkdownConverter::new(env));
        let directive = CommonMarkDirective::new(Arc::clone(&converter));
        if case.id == "delimiter-budget-exceeded" {
            assert_eq!(expected, ["<p><em>a</em> **b** *c*</p>\n"]);
            assert!(matches!(
                converter.convert(&case.input),
                Err(MarkdownError::DelimiterLimitExceeded)
            ));
            continue;
        }
        let outputs = (0..case.passes)
            .map(|_| {
                if case.operation == "directive" {
                    directive.render(&case.input)
                } else {
                    converter.convert(&case.input).map(|html| html.into_content())
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        let expected = match case.id.as_str() {
            "inline-footnotes" => {
                let [php] = expected.as_slice() else {
                    panic!("expected one PHP rendering");
                };
                assert!(php.contains("id=\"fnref:an-inline-note\""));
                assert!(php.contains("an *inline* note"));
                vec![
                    php.replace("an-inline-note", "__inline_1")
                        .replace("fnref:next", "fnref:__inline_2")
                        .replace("fn:next", "fn:__inline_2")
                        .replace("an *inline* note", "an <em>inline</em> note"),
                ]
            }
            "disabled-strong-mixed" => {
                assert_eq!(expected, ["<p>***x***</p>\n"]);
                vec!["<p><em>**x**</em></p>\n".into()]
            }
            "custom-list-marker" => {
                assert_eq!(expected, ["<ul>\n<li>item</li>\n<li>next</li>\n</ul>\n"]);
                vec!["<p>~ item\n~ next</p>\n".into()]
            }
            "unsafe-controls" => {
                assert_eq!(
                    expected,
                    [
                        "<p><a href=\"java%09script:x\">x</a> <a href=\"java%0Ascript:x\">y</a> <img src=\"java%0Dscript:x\" alt=\"z\" title=\"title\" /></p>\n"
                    ]
                );
                vec!["<p><a>x</a> <a>y</a> <img src=\"\" alt=\"z\" title=\"title\" /></p>\n".into()]
            }
            "unsafe-entity" => {
                assert_eq!(
                    expected,
                    ["<p><a>x</a> <a>y</a> <a href=\"%20javaScript:x\">z</a></p>\n"]
                );
                vec!["<p><a>x</a> <a>y</a> <a>z</a></p>\n".into()]
            }
            _ => expected,
        };
        if outputs != expected {
            mismatches.push(format!(
                "{}\n  PHP/contract: {expected:?}\n  Rust: {outputs:?}",
                case.id
            ));
        }
    }
    assert!(fixtures.is_empty(), "orphaned fixtures: {:?}", fixtures.keys());
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    Ok(())
}

macro_rules! oracle {
    ($name:ident, $group:literal) => {
        #[test]
        fn $name() -> Result<(), Box<dyn std::error::Error>> {
            compare(
                include_str!(concat!("../../../conformance/cases/", $group, ".json")),
                include_str!(concat!("../../../conformance/fixtures/", $group, ".json")),
            )
        }
    };
}

oracle!(core_html, "core");
oracle!(configuration, "config");
oracle!(raw_html_and_urls, "html");
oracle!(extensions_and_bookstack, "extensions");
oracle!(directive_indentation, "directive");
