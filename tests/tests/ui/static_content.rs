// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Renders the static content that Vue's compiler stringifies.

#![allow(clippy::unwrap_used)]

use super::common::{by_id, child_ids, click, load, probe, text};
use gpui::TestAppContext;
use inca_host::harness::Harness;
use inca_host::snapshot::Node;
use inca_test_macros::gpui_cases;
use serde_json::{Value, json};

#[gpui::test]
fn twenty_static_siblings_render_in_order_between_dynamic_nodes(cx: &mut TestAppContext) {
    let snap = load(cx, "StaticContent").snapshot();

    let mut expected = vec!["before".to_owned()];
    expected.extend((1..=20).map(|n| format!("p{n}")));
    expected.push("after".to_owned());
    assert_eq!(child_ids(by_id(&snap, "root")), expected);
    assert_eq!(text(by_id(&snap, "p7")), "7");
}

#[gpui_cases]
#[gpui::test]
#[case::every_static_circle_is_a_child("count", json!(20))]
#[case::every_static_circle_is_in_the_svg_namespace(
    "namespaces",
    json!(["http://www.w3.org/2000/svg"])
)]
#[case::no_static_circle_is_an_html_element("htmlElements", json!(0))]
fn static_content_in_an_svg_renders_svg_elements(
    cx: &mut TestAppContext,
    #[case] key: &str,
    #[case] expected: Value,
) {
    assert_eq!(probe(cx, "StaticSvg")[key], expected);
}

/// Whether `row` holds its `b` and the twenty static `i` nodes, each with its text.
fn is_intact(row: &Node) -> bool {
    let (first, statics) = row.children.split_first().unwrap();
    first.tag == "b"
        && statics.len() == 20
        && statics
            .iter()
            .all(|node| node.tag == "i" && text(node) == "s")
}

fn rows_are_intact(h: &mut Harness, ids: &[&str]) -> bool {
    let snap = h.snapshot();
    ids.iter().all(|id| is_intact(by_id(&snap, id)))
}

#[gpui::test]
fn a_static_chunk_in_a_list_renders_an_intact_copy_in_every_row(cx: &mut TestAppContext) {
    let mut h = load(cx, "StaticList");

    assert!(rows_are_intact(&mut h, &["row-1", "row-2", "row-3"]));
}

#[gpui::test]
fn reordering_the_rows_keeps_every_copy_intact(cx: &mut TestAppContext) {
    let mut h = load(cx, "StaticList");

    click(&mut h, "reverse");

    assert_eq!(
        child_ids(by_id(&h.snapshot(), "list")),
        ["row-3", "row-2", "row-1"]
    );
    assert!(rows_are_intact(&mut h, &["row-1", "row-2", "row-3"]));
}

#[gpui::test]
fn removing_a_row_removes_every_node_of_it(cx: &mut TestAppContext) {
    let mut h = load(cx, "StaticList");

    click(&mut h, "remove");

    let snap = h.snapshot();
    let list = by_id(&snap, "list");
    let tags: Vec<&str> = list.children.iter().map(|node| node.tag.as_str()).collect();
    assert_eq!(tags.iter().filter(|tag| **tag != "#text").count(), 2);
    assert_eq!(child_ids(list), ["row-1", "row-3"]);
    assert!(rows_are_intact(&mut h, &["row-1", "row-3"]));
}

#[gpui::test]
fn a_row_added_after_a_script_edit_copies_the_edited_nodes(cx: &mut TestAppContext) {
    let mut h = load(cx, "StaticList");
    click(&mut h, "edit");

    click(&mut h, "add");

    let snap = h.snapshot();
    let added = by_id(&snap, "row-4");
    assert_eq!(text(&added.children[1]), "changed");
    assert!(added.children[2..].iter().all(|node| text(node) == "s"));
}

fn paragraphs_of(h: &mut Harness, id: &str) -> Vec<String> {
    by_id(&h.snapshot(), id)
        .children
        .iter()
        .filter(|node| node.tag == "p")
        .map(text)
        .collect()
}

#[gpui::test]
fn a_single_root_static_block_shown_again_keeps_the_edit_of_a_script(cx: &mut TestAppContext) {
    let mut h = load(cx, "StaticRemount");
    click(&mut h, "edit-single");

    click(&mut h, "toggle-single");
    click(&mut h, "toggle-single");

    let snap = h.snapshot();
    let block = by_id(&snap, "block");
    assert_eq!(block.children.len(), 20);
    assert_eq!(text(&block.children[0]), "changed");
    assert_eq!(text(&block.children[1]), "2");
}

#[gpui::test]
fn a_multi_root_static_block_shown_again_renders_as_the_template_wrote_it(cx: &mut TestAppContext) {
    let mut h = load(cx, "StaticRemount");
    click(&mut h, "edit-multi");
    assert_eq!(paragraphs_of(&mut h, "multi-holder")[0], "changed");

    click(&mut h, "toggle-multi");
    click(&mut h, "toggle-multi");

    let expected: Vec<String> = (1..=20).map(|n| n.to_string()).collect();
    assert_eq!(paragraphs_of(&mut h, "multi-holder"), expected);
}
