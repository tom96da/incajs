// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The element members of a template ref on the real host, `id` among them.

#![allow(clippy::unwrap_used)]

use super::common::{by_id, click, has_id, load, probe, text_of};
use gpui::TestAppContext;
use inca_test_macros::gpui_cases;
use serde_json::{Value, json};

#[gpui_cases]
#[gpui::test]
#[case::tag_name("tagName", json!("UL"))]
#[case::attribute_names("attributeNames", json!(["data-kind", "class"]))]
#[case::attribute("attribute", json!("people"))]
#[case::first_element_child("firstElementChild", json!(true))]
#[case::child_element_count("childElementCount", json!(2))]
#[case::next_element_sibling("nextElementSibling", json!(true))]
#[case::parent_element("parentElement", json!(true))]
#[case::id_set_in_upper_case("id", json!("renamed"))]
#[case::disabled_attribute_present("hasDisabled", json!(true))]
#[case::disabled_attribute_matches("matchesDisabled", json!(true))]
#[case::closest("closest", json!(true))]
#[case::matches("matches", json!(true))]
#[case::hover_does_not_match_without_the_pointer("hover", json!(false))]
#[case::invalid_selector("syntaxError", json!("SyntaxError"))]
#[case::query_selector_returns_the_ref("querySelector", json!(true))]
#[case::query_selector_all_keeps_document_order("querySelectorAllIds", json!(["first", "second"]))]
#[case::document_query_selector("documentQuerySelector", json!(true))]
#[case::document_query_selector_all_keeps_document_order("documentQuerySelectorAllIds", json!(["first", "second"]))]
#[case::query_selector_skips_the_start_node("querySelectorSelf", json!(null))]
#[case::query_selector_invalid_selector("querySelectorSyntaxError", json!("SyntaxError"))]
#[case::children_skip_text_nodes("childrenLength", json!(0))]
#[case::named_item_value("namedItemValue", json!("card"))]
#[case::first_child_node_value("firstChildNodeValue", json!("two"))]
#[case::child_nodes_length("childNodesLength", json!(2))]
#[case::next_sibling_node_name("nextSiblingNodeName", json!("LI"))]
#[case::text_content_joins_nested_text("textContent", json!("onetwo"))]
#[case::data("data", json!("two"))]
#[case::inner_html("innerHTML", json!("two"))]
#[case::bounding_client_rect_is_a_dom_rect("rectIsDomRect", json!(true))]
#[case::scroll_top("scrollTop", json!(0))]
#[case::offset_width("offsetWidth", json!(50))]
#[case::offset_width_of_a_removed_element("offsetWidthRemoved", json!(0))]
#[case::rect_width_of_a_removed_element("rectWidthRemoved", json!(0))]
fn the_element_members_answer_on_the_real_host(
    cx: &mut TestAppContext,
    #[case] key: &str,
    #[case] expected: Value,
) {
    assert_eq!(probe(cx, "members")[key], expected);
}

#[gpui::test]
fn attributes_set_from_a_ref_reach_the_host_node(cx: &mut TestAppContext) {
    let mut h = load(cx, "members");
    click(&mut h, "probe");

    let snapshot = h.snapshot();
    let field = by_id(&snapshot, "renamed");

    assert!(field.attributes.contains_key("disabled"));
}

#[gpui::test]
fn id_reads_each_bound_value_as_a_string(cx: &mut TestAppContext) {
    let mut h = load(cx, "members-id");
    click(&mut h, "read");
    assert_eq!(text_of(&mut h, "log"), r#""" "5" "named""#);
}

#[gpui::test]
fn id_reads_empty_once_the_binding_removes_the_attribute(cx: &mut TestAppContext) {
    let mut h = load(cx, "members-id");
    click(&mut h, "drop");
    click(&mut h, "read");
    assert_eq!(text_of(&mut h, "log"), r#""" "5" """#);
}

#[gpui::test]
fn assigning_id_writes_the_attribute_as_a_string(cx: &mut TestAppContext) {
    let mut h = load(cx, "members-id");
    click(&mut h, "assign");
    assert_eq!(text_of(&mut h, "log"), r#""7" "null" "named""#);
    let snap = h.snapshot();
    assert!(has_id(&snap, "7") && has_id(&snap, "null"));
}

#[gpui::test]
fn v_html_makes_the_children_of_the_element(cx: &mut TestAppContext) {
    let h = load(cx, "members-binding");

    assert!(has_id(&h.snapshot(), "made"));
}

#[gpui::test]
fn v_text_gives_the_text_of_the_element(cx: &mut TestAppContext) {
    let mut h = load(cx, "members-binding");

    assert_eq!(text_of(&mut h, "text"), "hello");
}

#[gpui::test]
fn a_bound_default_value_gives_the_value_attribute(cx: &mut TestAppContext) {
    let h = load(cx, "members-binding");
    let snapshot = h.snapshot();

    let field = by_id(&snapshot, "field");

    assert_eq!(field.attributes.get("value"), Some(&json!("abc")));
}
