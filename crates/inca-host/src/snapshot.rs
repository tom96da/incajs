// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A serializable copy of an app's node tree, for tests and the automation requests to read.

use std::collections::BTreeMap;

use gpui::{Pixels, Point, point, px};
use inca_document::{Current, DocumentState, Invalid, States, Toggle};
use inca_node::form::{input_kind, is_checked};
use inca_node::{AttributeValue, NodeId};
use inca_style::{ElementSpec, ElementTag, build_spec, is_drawn_kind};
use inca_window::WindowState;
use serde::Serialize;
use serde_json::Value;

/// A rectangle in window coordinates, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Bounds {
    /// Distance of the left edge from the window's left edge.
    pub x: f32,
    /// Distance of the top edge from the window's top edge.
    pub y: f32,
    /// Horizontal extent.
    pub width: f32,
    /// Vertical extent.
    pub height: f32,
}

impl Bounds {
    /// The center of the box, in the same coordinates.
    #[must_use]
    pub fn center(&self) -> Point<Pixels> {
        point(
            px(self.x + self.width / 2.0),
            px(self.y + self.height / 2.0),
        )
    }
}

/// Reads gpui's box as logical pixels.
impl From<gpui::Bounds<Pixels>> for Bounds {
    fn from(b: gpui::Bounds<Pixels>) -> Self {
        Self {
            x: f32::from(b.origin.x),
            y: f32::from(b.origin.y),
            width: f32::from(b.size.width),
            height: f32::from(b.size.height),
        }
    }
}

/// The box the last drawn frame recorded for `id`.
pub(crate) fn drawn_box(window: &WindowState, id: NodeId) -> Option<Bounds> {
    window
        .layout_of(id)
        .map(|layout| Bounds::from(layout.bounds))
}

/// The states of an element that are set. A state that is off or absent is left out of the JSON.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)]
pub struct SnapshotStates {
    /// `true` for a disabled element.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
    /// `true`, `false` or `"mixed"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<Value>,
    /// `true`, `false` or `"mixed"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressed: Option<Value>,
    /// `true` or `false`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    /// `true` or `false`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<bool>,
    /// `true` for an element that needs a value.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    /// `true` for an element the user cannot change.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
    /// `true`, `"grammar"` or `"spelling"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invalid: Option<Value>,
    /// `true` for an element that is being updated.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub busy: bool,
    /// `true`, `"page"`, `"step"`, `"location"`, `"date"` or `"time"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<Value>,
}

fn toggle(toggle: Toggle) -> Value {
    match toggle {
        Toggle::False => Value::from(false),
        Toggle::True => Value::from(true),
        Toggle::Mixed => Value::from("mixed"),
    }
}

impl From<States> for SnapshotStates {
    fn from(states: States) -> Self {
        Self {
            disabled: states.disabled,
            checked: states.checked.map(toggle),
            pressed: states.pressed.map(toggle),
            expanded: states.expanded,
            selected: states.selected,
            required: states.required,
            read_only: states.read_only,
            invalid: states.invalid.map(|invalid| match invalid {
                Invalid::True => Value::from(true),
                Invalid::Grammar => Value::from("grammar"),
                Invalid::Spelling => Value::from("spelling"),
            }),
            busy: states.busy,
            current: states.current.map(|current| match current {
                Current::True => Value::from(true),
                Current::Page => Value::from("page"),
                Current::Step => Value::from("step"),
                Current::Location => Value::from("location"),
                Current::Date => Value::from("date"),
                Current::Time => Value::from("time"),
            }),
        }
    }
}

/// One node of a snapshot.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Node {
    /// The node's id in the app's tree.
    pub id: NodeId,
    /// The tag the app created the node with.
    pub tag: String,
    /// The data of a `"#text"` node. `None` for every other tag.
    pub text: Option<String>,
    /// The role of an element. `None` for an element without one and for a text node.
    pub role: Option<String>,
    /// The accessible name of an element, `""` when it has none. `None` for a text node.
    pub name: Option<String>,
    /// The accessible description of an element, `""` when it has none. `None` for a text node.
    pub description: Option<String>,
    /// The states of an element that are set. `None` for a text node.
    pub states: Option<SnapshotStates>,
    /// The checkedness of a checkbox or radio button `input`. `None` for every other node.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    /// The attributes the app set, keyed by name.
    pub attributes: BTreeMap<String, Value>,
    /// Where the node was laid out. `None` for a node the last frame did not draw.
    pub bounds: Option<Bounds>,
    /// The node's children in tree order.
    pub children: Vec<Node>,
}

impl Node {
    /// The first node in depth-first order, this one included, for which
    /// `predicate` holds.
    #[must_use]
    pub fn find(&self, predicate: &impl Fn(&Node) -> bool) -> Option<&Node> {
        if predicate(self) {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(predicate))
    }
}

/// Copies the document element of `document` and its subtree. `bounds` supplies the layout of
/// every node. Returns `None` when the document has no drawn document element.
#[must_use]
pub fn snapshot(
    document: &DocumentState,
    bounds: &mut impl FnMut(NodeId) -> Option<Bounds>,
) -> Option<Node> {
    let tree = document.tree();
    node(
        document,
        &build_spec(tree, document.style(), tree.document_element()?)?,
        bounds,
    )
}

/// The bounds of node `id`, or of its nearest ancestor that has any, when `id` is in the snapshot
/// of `document`. `None` when it is not, or when nothing on its path has bounds.
#[must_use]
pub fn nearest_bounds(
    document: &DocumentState,
    id: NodeId,
    bounds: &mut impl FnMut(NodeId) -> Option<Bounds>,
) -> Option<Bounds> {
    let tree = document.tree();
    let top = tree.document_element()?;
    let mut path = Vec::new();
    for ancestor in tree.ancestors(id) {
        let node = tree.get(ancestor)?;
        // A box left from the last frame would place a node moved out of the drawn tree since.
        let childless = node.text_control().is_some() || node.is_html("select");
        if !is_drawn_kind(node) || (ancestor != id && childless) {
            return None;
        }
        path.push(ancestor);
        if ancestor == top {
            return path.into_iter().find_map(bounds);
        }
    }
    None
}

fn node(
    document: &DocumentState,
    spec: &ElementSpec,
    bounds: &mut impl FnMut(NodeId) -> Option<Bounds>,
) -> Option<Node> {
    let source = document.tree().get(spec.id)?;
    let (text, role, name, description, states) = match &spec.tag {
        ElementTag::Text(content) => (Some(content.to_string()), None, None, None, None),
        ElementTag::Container
        | ElementTag::TextControl { .. }
        | ElementTag::Toggle(_)
        | ElementTag::Range(_)
        | ElementTag::Select(_) => (
            None,
            document.role(spec.id).map(|role| role.as_str().to_owned()),
            Some(document.accessible_name(spec.id)),
            Some(document.accessible_description(spec.id)),
            Some(document.accessibility_states(spec.id).into()),
        ),
    };
    Some(Node {
        id: spec.id,
        tag: source.local_name().to_owned(),
        text,
        role,
        name,
        description,
        states,
        checked: (source.is_html("input") && input_kind(source).checkedness_applies())
            .then(|| is_checked(document.tree(), spec.id)),
        attributes: source
            .attributes()
            .iter()
            .map(|(key, value)| (key.clone(), json(value)))
            .collect(),
        bounds: bounds(spec.id),
        children: spec
            .children
            .iter()
            .filter_map(|child| node(document, child, bounds))
            .collect(),
    })
}

fn json(value: &AttributeValue) -> Value {
    match value {
        AttributeValue::String(s) => Value::from(s.as_str()),
        AttributeValue::Number(n) => Value::from(*n),
        AttributeValue::Bool(b) => Value::from(*b),
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::cast_precision_loss,
        clippy::unnecessary_wraps,
        clippy::unwrap_used
    )]
    use inca_document::new_document_tree;
    use inca_node::VirtualTree;
    use rstest::rstest;

    use super::*;

    fn no_bounds(_: NodeId) -> Option<Bounds> {
        None
    }

    fn unit(_: NodeId) -> Option<Bounds> {
        Some(Bounds {
            x: 1.0,
            y: 2.0,
            width: 3.0,
            height: 4.0,
        })
    }

    /// A box of its own for each node: its id as `x`.
    fn box_of(id: NodeId) -> Bounds {
        Bounds {
            x: id as f32,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        }
    }

    /// The standard empty document and its `body`.
    fn page() -> (VirtualTree, NodeId) {
        let tree = new_document_tree();
        let body = tree.body_element(tree.document().unwrap()).unwrap();
        (tree, body)
    }

    fn add(tree: &mut VirtualTree, parent: NodeId, tag: &str) -> NodeId {
        let id = tree.create_node(tag).unwrap();
        tree.append_child(parent, id).unwrap();
        id
    }

    /// The snapshot of the only child of `body` in a page whose `body` holds `tag`.
    fn snapshot_of_one(
        tag: &str,
        edit: impl FnOnce(&mut VirtualTree, NodeId),
        bounds: &mut impl FnMut(NodeId) -> Option<Bounds>,
    ) -> (NodeId, Node) {
        let (mut tree, body) = page();
        let id = add(&mut tree, body, tag);
        edit(&mut tree, id);
        let snap = snapshot(&DocumentState::from_tree(tree), bounds).unwrap();
        (id, snap.children[0].children[0].clone())
    }

    #[test]
    fn the_snapshot_root_is_the_document_element() {
        let (tree, _) = page();
        let html = tree.document_element().unwrap();

        let snap = snapshot(&DocumentState::from_tree(tree), &mut no_bounds).unwrap();

        assert_eq!((snap.id, snap.tag.as_str()), (html, "html"));
    }

    #[test]
    fn a_document_with_no_document_element_has_no_snapshot() {
        let (mut tree, _) = page();
        let document = tree.document().unwrap();
        let html = tree.document_element().unwrap();
        tree.remove_child(document, html).unwrap();

        assert!(snapshot(&DocumentState::from_tree(tree), &mut unit).is_none());
    }

    #[rstest]
    #[case::style("style")]
    #[case::template("template")]
    fn a_document_element_that_is_not_drawn_gives_no_snapshot(#[case] tag: &str) {
        let mut tree = VirtualTree::new();
        let document = tree.create_node("#document").unwrap();
        add(&mut tree, document, tag);
        tree.set_document(document);

        assert!(snapshot(&DocumentState::from_tree(tree), &mut unit).is_none());
    }

    #[test]
    fn a_container_carries_its_tag_children_and_bounds() {
        let mut child = 0;
        let (parent, snap) = snapshot_of_one(
            "div",
            |tree, parent| child = add(tree, parent, "span"),
            &mut unit,
        );

        assert_eq!(
            (snap.id, snap.tag.as_str(), snap.text.clone()),
            (parent, "div", None)
        );
        assert_eq!(snap.bounds, unit(parent));
        assert_eq!(snap.children.len(), 1);
        assert_eq!(snap.children[0].id, child);
        assert_eq!(snap.children[0].tag, "span");
        assert_eq!(snap.children[0].bounds, unit(child));
    }

    #[test]
    fn a_text_node_snapshot_carries_its_data() {
        let (_, snap) = snapshot_of_one(
            "#text",
            |tree, text| tree.set_data(text, "hi").unwrap(),
            &mut unit,
        );

        assert_eq!(snap.text.as_deref(), Some("hi"));
    }

    #[test]
    fn a_text_node_snapshot_carries_its_bounds() {
        let (text, snap) = snapshot_of_one(
            "#text",
            |tree, text| tree.set_data(text, "hi").unwrap(),
            &mut |id| Some(box_of(id)),
        );

        assert_eq!(snap.bounds, Some(box_of(text)));
    }

    #[test]
    fn an_input_snapshots_as_a_box() {
        let (input, snap) = snapshot_of_one("input", |_, _| {}, &mut unit);

        assert_eq!(snap.bounds, unit(input));
        assert_eq!(snap.text, None);
    }

    #[test]
    fn a_select_snapshots_as_a_combobox_without_option_nodes() {
        let (_, node) = snapshot_of_one(
            "select",
            |tree, id| {
                tree.set_attribute(id, "aria-label", "fruit").unwrap();
                tree.set_attribute(id, "required", "").unwrap();
                add(tree, id, "option");
            },
            &mut no_bounds,
        );

        assert_eq!(
            (node.tag.as_str(), node.role.as_deref()),
            ("select", Some("combobox"))
        );
        assert_eq!(node.name.as_deref(), Some("fruit"));
        assert_eq!(
            serde_json::to_string(&node.states).unwrap(),
            r#"{"expanded":false,"required":true}"#
        );
        assert_eq!(node.children, []);
    }

    #[test]
    fn a_checkbox_snapshots_with_its_role() {
        let (_, snap) = snapshot_of_one(
            "input",
            |tree, id| {
                tree.set_attribute(id, "type", "checkbox").unwrap();
            },
            &mut no_bounds,
        );

        assert_eq!(snap.role.as_deref(), Some("checkbox"));
    }

    #[test]
    fn a_range_snapshots_as_a_named_disabled_slider() {
        let (_, snap) = snapshot_of_one(
            "input",
            |tree, id| {
                tree.set_attribute(id, "type", "range").unwrap();
                tree.set_attribute(id, "aria-label", "volume").unwrap();
                tree.set_attribute(id, "disabled", "").unwrap();
            },
            &mut no_bounds,
        );

        assert_eq!(
            (snap.role.as_deref(), snap.name.as_deref()),
            (Some("slider"), Some("volume"))
        );
        assert_eq!(
            serde_json::to_string(&snap.states).unwrap(),
            r#"{"disabled":true}"#
        );
    }

    #[rstest]
    #[case::checked_checkbox("input", &[("type", "checkbox"), ("checked", "")], Some(true))]
    #[case::unchecked_radio("input", &[("type", "radio")], Some(false))]
    #[case::text_input("input", &[], None)]
    #[case::div("div", &[("type", "checkbox")], None)]
    fn only_a_checkbox_or_radio_snapshot_holds_checked(
        #[case] tag: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] expected: Option<bool>,
    ) {
        let (_, snap) = snapshot_of_one(
            tag,
            |tree, id| {
                for (name, value) in attributes {
                    tree.set_attribute(id, *name, *value).unwrap();
                }
            },
            &mut no_bounds,
        );

        let json = serde_json::to_value(&snap).unwrap();
        assert_eq!(json.get("checked").and_then(Value::as_bool), expected);
    }

    #[test]
    fn an_element_with_a_role_attribute_carries_that_role() {
        let (_, snap) = snapshot_of_one(
            "div",
            |tree, id| tree.set_attribute(id, "role", "button").unwrap(),
            &mut no_bounds,
        );

        assert_eq!(snap.role.as_deref(), Some("button"));
    }

    #[test]
    fn an_svg_element_without_a_role_attribute_carries_no_role() {
        let (mut tree, body) = page();
        let svg = tree
            .create_element_ns(Some("http://www.w3.org/2000/svg"), None, "svg")
            .unwrap();
        tree.append_child(body, svg).unwrap();

        let snap = snapshot(&DocumentState::from_tree(tree), &mut no_bounds).unwrap();

        let drawn = &snap.children[0].children[0];
        assert_eq!((drawn.id, drawn.role.as_deref()), (svg, None));
    }

    #[test]
    fn an_element_named_by_aria_label_carries_that_name() {
        let (_, snap) = snapshot_of_one(
            "button",
            |tree, id| tree.set_attribute(id, "aria-label", "Save").unwrap(),
            &mut no_bounds,
        );

        assert_eq!(snap.name.as_deref(), Some("Save"));
    }

    #[test]
    fn a_text_node_snapshot_carries_no_role_and_no_name() {
        let (_, snap) = snapshot_of_one(
            "#text",
            |tree, text| tree.set_data(text, "hi").unwrap(),
            &mut no_bounds,
        );

        assert_eq!((snap.role, snap.name), (None, None));
    }

    #[test]
    fn an_element_carries_its_description() {
        let (_, element) = snapshot_of_one(
            "button",
            |tree, id| tree.set_attribute(id, "aria-description", "Saves").unwrap(),
            &mut no_bounds,
        );

        assert_eq!(element.description.as_deref(), Some("Saves"));
    }

    #[test]
    fn a_text_node_snapshot_carries_no_description_and_no_states() {
        let (_, text) = snapshot_of_one(
            "#text",
            |tree, text| tree.set_data(text, "hi").unwrap(),
            &mut no_bounds,
        );

        assert_eq!((text.description, text.states), (None, None));
    }

    #[test]
    fn an_element_with_no_state_set_serializes_empty_states() {
        let (_, snap) = snapshot_of_one("div", |_, _| {}, &mut no_bounds);

        assert_eq!(serde_json::to_string(&snap.states).unwrap(), "{}");
    }

    #[rstest]
    #[case::checked_true("input", &[("type", "checkbox"), ("checked", "")], r#"{"checked":true}"#)]
    #[case::checked_false("input", &[("type", "checkbox")], r#"{"checked":false}"#)]
    #[case::checked_mixed("div", &[("role", "checkbox"), ("aria-checked", "mixed")], r#"{"checked":"mixed"}"#)]
    #[case::pressed("button", &[("aria-pressed", "true")], r#"{"pressed":true}"#)]
    #[case::expanded("button", &[("aria-expanded", "false")], r#"{"expanded":false}"#)]
    #[case::disabled("button", &[("disabled", "")], r#"{"disabled":true}"#)]
    #[case::read_only("input", &[("readonly", "")], r#"{"readOnly":true}"#)]
    #[case::busy("div", &[("aria-busy", "true")], r#"{"busy":true}"#)]
    #[case::invalid_grammar("input", &[("aria-invalid", "grammar")], r#"{"invalid":"grammar"}"#)]
    #[case::current_page("div", &[("aria-current", "page")], r#"{"current":"page"}"#)]
    fn states_serialize_only_what_is_set(
        #[case] tag: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] expected: &str,
    ) {
        let (_, snap) = snapshot_of_one(
            tag,
            |tree, id| {
                for (name, value) in attributes {
                    tree.set_attribute(id, *name, *value).unwrap();
                }
            },
            &mut no_bounds,
        );

        assert_eq!(serde_json::to_string(&snap.states).unwrap(), expected);
    }

    #[test]
    fn an_aria_hidden_element_keeps_its_states() {
        let (_, snap) = snapshot_of_one(
            "button",
            |tree, id| {
                tree.set_attribute(id, "aria-hidden", "true").unwrap();
                tree.set_attribute(id, "aria-pressed", "true").unwrap();
            },
            &mut no_bounds,
        );

        assert_eq!(snap.states.unwrap().pressed, Some(Value::from(true)));
    }

    #[test]
    fn an_aria_hidden_element_stays_in_the_snapshot() {
        let (id, snap) = snapshot_of_one(
            "button",
            |tree, id| tree.set_attribute(id, "aria-hidden", "true").unwrap(),
            &mut no_bounds,
        );

        assert_eq!((snap.id, snap.role.as_deref()), (id, Some("button")));
    }

    #[test]
    fn every_attribute_kind_becomes_a_json_value() {
        let (_, snap) = snapshot_of_one(
            "div",
            |tree, id| {
                tree.set_attribute(id, "label", "x").unwrap();
                tree.set_attribute(id, "count", 3.0).unwrap();
                tree.set_attribute(id, "on", true).unwrap();
            },
            &mut no_bounds,
        );

        assert_eq!(
            serde_json::to_string(&snap.attributes).unwrap(),
            r#"{"count":3.0,"label":"x","on":true}"#
        );
    }

    #[test]
    fn find_returns_the_first_match_depth_first() {
        let (mut tree, body) = page();
        let a = add(&mut tree, body, "p");
        let a_child = add(&mut tree, a, "b");
        add(&mut tree, body, "b");
        let snap = snapshot(&DocumentState::from_tree(tree), &mut no_bounds).unwrap();

        assert_eq!(snap.find(&|n| n.tag == "b").unwrap().id, a_child);
        assert_eq!(snap.find(&|n| n.id == body).unwrap().id, body);
    }

    #[test]
    fn find_misses_when_nothing_matches() {
        let (tree, _) = page();
        let snap = snapshot(&DocumentState::from_tree(tree), &mut no_bounds).unwrap();

        assert!(snap.find(&|n| n.tag == "nope").is_none());
    }

    /// A case of [`nearest_bounds`]: the tree, the node asked for, the nodes that have a box and
    /// the node whose box is expected.
    type Walk = (VirtualTree, NodeId, Vec<NodeId>, Option<NodeId>);

    fn own_box() -> Walk {
        let (mut tree, body) = page();
        let div = add(&mut tree, body, "div");
        (tree, div, vec![body, div], Some(div))
    }

    fn closest_ancestor_box() -> Walk {
        let (mut tree, body) = page();
        let div = add(&mut tree, body, "div");
        let span = add(&mut tree, div, "span");
        (tree, span, vec![body, div], Some(div))
    }

    fn unknown_id() -> Walk {
        let (tree, body) = page();
        (tree, 999, vec![body], None)
    }

    fn no_document_element() -> Walk {
        let (mut tree, body) = page();
        let document = tree.document().unwrap();
        let html = tree.document_element().unwrap();
        tree.remove_child(document, html).unwrap();
        (tree, body, vec![html, body], None)
    }

    fn detached() -> Walk {
        let (mut tree, _) = page();
        let div = tree.create_node("div").unwrap();
        (tree, div, vec![div], None)
    }

    fn under_a_template() -> Walk {
        let (mut tree, body) = page();
        let template = add(&mut tree, body, "template");
        let div = add(&mut tree, template, "div");
        (tree, div, vec![body, div], None)
    }

    fn under_a_style_document_element() -> Walk {
        let mut tree = VirtualTree::new();
        let document = tree.create_node("#document").unwrap();
        let style = add(&mut tree, document, "style");
        let div = add(&mut tree, style, "div");
        tree.set_document(document);
        (tree, div, vec![style, div], None)
    }

    fn under_an_input() -> Walk {
        let (mut tree, body) = page();
        let input = add(&mut tree, body, "input");
        let div = add(&mut tree, input, "div");
        (tree, div, vec![input, div], None)
    }

    fn under_a_select() -> Walk {
        let (mut tree, body) = page();
        let select = add(&mut tree, body, "select");
        let option = add(&mut tree, select, "option");
        (tree, option, vec![select, option], None)
    }

    fn under_a_textarea() -> Walk {
        let (mut tree, body) = page();
        let textarea = add(&mut tree, body, "textarea");
        let text = add(&mut tree, textarea, "#text");
        (tree, text, vec![textarea, text], None)
    }

    fn no_box_on_the_path() -> Walk {
        let (mut tree, body) = page();
        let div = add(&mut tree, body, "div");
        (tree, div, vec![], None)
    }

    #[rstest]
    #[case::own_box(own_box())]
    #[case::closest_ancestor_box(closest_ancestor_box())]
    #[case::unknown_id(unknown_id())]
    #[case::no_document_element(no_document_element())]
    #[case::detached(detached())]
    #[case::under_a_template(under_a_template())]
    #[case::under_a_style_document_element(under_a_style_document_element())]
    #[case::under_an_input(under_an_input())]
    #[case::under_a_textarea(under_a_textarea())]
    #[case::under_a_select(under_a_select())]
    #[case::no_box_on_the_path(no_box_on_the_path())]
    fn nearest_bounds_gives_the_box_of_the_node_or_its_closest_ancestor(#[case] walk: Walk) {
        let (tree, id, boxed, expected) = walk;

        let found = nearest_bounds(&DocumentState::from_tree(tree), id, &mut |id| {
            boxed.contains(&id).then(|| box_of(id))
        });

        assert_eq!(found, expected.map(box_of));
    }

    #[test]
    fn nearest_bounds_asks_no_box_for_a_node_outside_the_snapshot() {
        let (mut tree, body) = page();
        let div = add(&mut tree, body, "div");
        let template = add(&mut tree, body, "template");
        tree.append_child(template, div).unwrap();
        let mut asked = Vec::new();

        let found = nearest_bounds(&DocumentState::from_tree(tree), div, &mut |id| {
            asked.push(id);
            Some(box_of(id))
        });

        assert_eq!((found, asked), (None, vec![]));
    }

    #[test]
    fn nearest_bounds_asks_from_the_node_up_to_the_first_box() {
        let (mut tree, body) = page();
        let outer = add(&mut tree, body, "div");
        let middle = add(&mut tree, outer, "div");
        let inner = add(&mut tree, middle, "span");
        let mut asked = Vec::new();

        let found = nearest_bounds(&DocumentState::from_tree(tree), inner, &mut |id| {
            asked.push(id);
            (id == outer).then(|| box_of(id))
        });

        assert_eq!(
            (found, asked),
            (Some(box_of(outer)), vec![inner, middle, outer])
        );
    }
}
