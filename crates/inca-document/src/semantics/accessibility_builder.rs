// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The walk that builds the accessibility tree and decides which nodes are members.

use std::collections::{HashMap, HashSet};
use std::iter::successors;

use inca_node::tree::{NodeId, NodeKind, VirtualNode};

use super::AriaReferences;
use super::accessibility_tree::{
    AccessibilityTree, AccessibleNode, Content, ElementData, TextField,
};
use super::aria_marked::aria_marked;
use super::hidden::Exclusion;
use super::implicit_level::implicit_level;
use super::implicit_role::Named;
use super::live::{atomic_of, live_of};
use super::role::{is_focusable, keeps_role};
use super::roles::{AriaAttribute, Role};
use crate::DocumentState;
use crate::text_controls::{is_password_input, masked_offset, password_mask};

impl DocumentState {
    pub(super) fn build_accessibility_tree(&self) -> AccessibilityTree {
        let Some(top) = self.tree.document_element() else {
            return AccessibilityTree::default();
        };
        let focused = self.focus.active_node(&self.tree, &self.style);
        let referenced = self.aria_referenced(top);
        let mut nodes: HashMap<NodeId, AccessibleNode> = HashMap::new();
        // Each entry holds a node, its nearest member ancestor and whether an ancestor's role
        // makes its descendants presentational.
        let mut stack = vec![(top, None, false)];
        // The walk goes owner first, so one memo keeps each role lookup from recursing to the top.
        let mut roles = HashMap::new();
        while let Some((id, parent, presentational)) = stack.pop() {
            let Some(node) = self.tree.get(id) else {
                continue;
            };
            let exclusion = self.exclusion_for(id, focused);
            if exclusion == Exclusion::Excluded {
                // The focused node is exempt from the `aria-hidden` of its ancestors.
                if focused.is_some_and(|focused| {
                    successors(Some(focused), |&a| self.accessibility_parent(a)).any(|a| a == id)
                }) {
                    push_children(
                        &mut stack,
                        self.accessibility_children(id),
                        parent,
                        presentational,
                    );
                }
                continue;
            }
            let included = exclusion == Exclusion::Included;
            let mut inside = presentational;
            let entry = match node.kind() {
                NodeKind::Text => {
                    (included && !presentational).then(|| Content::Text(node.data().to_owned()))
                }
                NodeKind::Element => {
                    let role = self
                        .resolve_in(id, Named::Compute, &mut roles)
                        .map(|resolved| resolved.role);
                    inside |= role.is_some_and(Role::children_presentational);
                    // An invisible or presentational document element stays the root of the nodes
                    // below it.
                    let member = id == top
                        || (included
                            && role != Some(Role::None)
                            && (!presentational || keeps_role(self, id, node)));
                    member.then(|| {
                        let mut element = self.element_data(id, node, role, &referenced);
                        element.properties.level =
                            implicit_level(&nodes, parent, role, element.properties.level);
                        Content::Element(Box::new(element))
                    })
                }
                _ => None,
            };
            let mut below = parent;
            if let Some(content) = entry {
                if let Some(parent) = parent.and_then(|parent| nodes.get_mut(&parent)) {
                    parent.children.push(id);
                }
                nodes.insert(
                    id,
                    AccessibleNode {
                        parent,
                        children: Vec::new(),
                        content,
                    },
                );
                below = Some(id);
            }
            // The text of a control is in its `text_field`.
            if node.text_control().is_none() {
                push_children(&mut stack, self.accessibility_children(id), below, inside);
            }
        }
        // Without the root no member could reach it.
        let root = nodes.contains_key(&top).then_some(top);
        if root.is_none() {
            nodes.clear();
        }
        let focus = focused.filter(|id| nodes.contains_key(id));
        AccessibilityTree {
            focus,
            live_overrides: HashMap::new(),
            announces: false,
            announced: HashMap::new(),
            active_descendant: focus.and_then(|focus| self.active_descendant_of(focus, &nodes)),
            nodes,
            root,
        }
    }

    /// The member that `aria-activedescendant` of `focus` names, when the role of `focus`
    /// supports the attribute and the member is below `focus` or below an element that `focus`
    /// controls as a `combobox`, `textbox` or `searchbox`.
    fn active_descendant_of(
        &self,
        focus: NodeId,
        nodes: &HashMap<NodeId, AccessibleNode>,
    ) -> Option<NodeId> {
        if !self.role(focus)?.supports(AriaAttribute::Activedescendant) {
            return None;
        }
        let named = *self
            .tree
            .aria_elements(focus, "aria-activedescendant")?
            .first()?;
        if !nodes.contains_key(&named) {
            return None;
        }
        let controlled = self.controlled_by(focus).unwrap_or_default();
        successors(self.accessibility_parent(named), |&id| {
            self.accessibility_parent(id)
        })
        .any(|id| id == focus || controlled.contains(&id))
        .then_some(named)
    }

    fn element_data(
        &self,
        id: NodeId,
        element: &VirtualNode,
        role: Option<Role>,
        referenced: &HashSet<NodeId>,
    ) -> ElementData {
        let (name, source) = self.name_and_source(id, role);
        ElementData {
            role,
            name,
            description: self.description_of(id, element, || source),
            states: self.states_of(id, element, role),
            properties: self.properties_of(id, role),
            live: live_of(element, role),
            atomic: atomic_of(element, role),
            live_text: None,
            focusable: is_focusable(self, id, element),
            aria_marked: aria_marked(element, referenced),
            range: self.range_of(id, role),
            text_field: self.text_field(id, element),
        }
    }

    fn text_field(&self, id: NodeId, element: &VirtualNode) -> Option<TextField> {
        element.text_control()?;
        let state = self.text_control(id);
        let value = state.map_or("", |state| state.value());
        let (anchor, caret) = state.map_or((0, 0), |state| (state.anchor(), state.caret()));
        let multiline = element.is_html("textarea");
        let password = is_password_input(element);
        let (value, anchor, caret) = if password {
            (
                password_mask(value),
                masked_offset(value, anchor),
                masked_offset(value, caret),
            )
        } else {
            (value.to_owned(), anchor, caret)
        };
        Some(TextField {
            value,
            anchor,
            caret,
            multiline,
            password,
        })
    }
}

/// Pushes `children` so the first one is popped first.
fn push_children(
    stack: &mut Vec<(NodeId, Option<NodeId>, bool)>,
    children: Vec<NodeId>,
    parent: Option<NodeId>,
    presentational: bool,
) {
    stack.extend(
        children
            .into_iter()
            .rev()
            .map(|child| (child, parent, presentational)),
    );
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::collections::HashMap;
    use std::fmt::Write as _;
    use std::rc::Rc;

    use super::super::accessibility_tree::{AccessibilityTree, Content, ElementData, TextField};
    use super::super::states::Invalid;
    use crate::DocumentState;
    use crate::tests::{BODY, DOCUMENT_ELEMENT, RecordingView, page, type_into};
    use inca_node::tree::NodeId;
    use rstest::rstest;

    /// The tree of `markup`, with the document and the ids of its elements.
    fn built(
        markup: &str,
    ) -> (
        DocumentState,
        HashMap<String, NodeId>,
        Rc<AccessibilityTree>,
    ) {
        let (document, ids) = page(markup);
        let tree = document.accessibility_tree();
        (document, ids, tree)
    }

    fn element(tree: &AccessibilityTree, id: NodeId) -> &ElementData {
        match &tree.node(id).unwrap().content {
            Content::Element(element) => element,
            Content::Text(text) => panic!("{id} is the text {text:?}"),
        }
    }

    fn field(tree: &AccessibilityTree, id: NodeId) -> TextField {
        element(tree, id).text_field.clone().unwrap()
    }

    #[test]
    fn the_tree_starts_at_the_document_element_without_head() {
        let (document, _, tree) = built("");
        let head = document.tree().head_element(document.document()).unwrap();

        assert_eq!(tree.root(), Some(DOCUMENT_ELEMENT));
        assert_eq!(tree.node(DOCUMENT_ELEMENT).unwrap().children, [BODY]);
        assert!(tree.node(head).is_none());
    }

    #[test]
    fn a_document_element_with_display_none_leaves_the_tree_empty() {
        let (mut document, _) = page("");
        document
            .set_attribute(DOCUMENT_ELEMENT, "style", "display: none")
            .unwrap();

        let tree = document.accessibility_tree();

        assert_eq!(tree.root(), None);
        assert!(tree.node(BODY).is_none());
    }

    #[test]
    fn an_invisible_document_element_is_the_root_of_a_visible_descendant() {
        let (mut document, ids) = page(r#"<div id="t" style="visibility: visible"></div>"#);
        document
            .set_attribute(DOCUMENT_ELEMENT, "style", "visibility: hidden")
            .unwrap();

        let tree = document.accessibility_tree();

        assert_eq!(tree.root(), Some(DOCUMENT_ELEMENT));
        assert_eq!(tree.node(DOCUMENT_ELEMENT).unwrap().children, [ids["t"]]);
    }

    #[test]
    fn a_visible_body_is_a_child_of_an_invisible_document_element() {
        let (mut document, _) = page("");
        document
            .set_attribute(DOCUMENT_ELEMENT, "style", "visibility: hidden")
            .unwrap();
        document
            .set_attribute(BODY, "style", "visibility: visible")
            .unwrap();

        let tree = document.accessibility_tree();

        assert_eq!(tree.node(DOCUMENT_ELEMENT).unwrap().children, [BODY]);
    }

    #[test]
    fn a_document_element_with_role_none_stays_the_root() {
        let (mut document, _) = page("");
        document
            .set_attribute(DOCUMENT_ELEMENT, "role", "none")
            .unwrap();

        let tree = document.accessibility_tree();

        assert_eq!(tree.root(), Some(DOCUMENT_ELEMENT));
        assert_eq!(tree.node(DOCUMENT_ELEMENT).unwrap().children, [BODY]);
        assert_eq!(
            element(&tree, DOCUMENT_ELEMENT).role,
            Some(crate::Role::None)
        );
    }

    #[test]
    fn a_long_chain_of_owners_is_built_on_a_small_stack() {
        let build = || {
            let mut items = String::new();
            for n in 0..1000 {
                let next = n + 1;
                write!(items, r#"<li id="i{n}" aria-owns="i{next}"></li>"#).unwrap();
            }
            let (_, ids, tree) = built(&format!(r#"<ul>{items}<li id="i1000"></li></ul>"#));
            assert!(tree.node(ids["i1000"]).is_some());
        };

        // A role lookup that recursed up the owners would overflow this.
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(build)
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn a_document_without_a_document_element_has_an_empty_tree() {
        let (mut document, _) = page("");
        let parent = document.document();
        document
            .remove_child(&RecordingView::default(), parent, DOCUMENT_ELEMENT)
            .unwrap();

        assert_eq!(document.accessibility_tree().root(), None);
    }

    #[rstest]
    #[case::display_none(r#"<div id="t" style="display: none">x</div>"#)]
    #[case::aria_hidden(r#"<div aria-hidden="true"><div id="t">x</div></div>"#)]
    #[case::inert(r#"<div inert><div id="t">x</div></div>"#)]
    #[case::invisible(r#"<div id="t" style="visibility: hidden">x</div>"#)]
    #[case::collapsed(r#"<div id="t" style="visibility: collapse">x</div>"#)]
    #[case::role_none(r#"<div id="t" role="none"></div>"#)]
    #[case::empty_alt(r#"<img id="t" alt="">"#)]
    fn an_excluded_element_and_its_text_are_not_members(#[case] markup: &str) {
        let (document, ids, tree) = built(markup);

        assert!(tree.node(ids["t"]).is_none());
        if let Some(text) = document.tree().first_child(ids["t"]) {
            assert!(tree.node(text).is_none());
        }
    }

    #[test]
    fn the_focused_button_under_aria_hidden_is_a_member() {
        let (mut document, ids) =
            page(r#"<div id="h" aria-hidden="true"><button id="t">x</button></div>"#);
        document.request_focus(ids["t"], false);

        let tree = document.accessibility_tree();

        assert!(tree.node(ids["h"]).is_none());
        assert_eq!(tree.node(ids["t"]).unwrap().parent, Some(BODY));
        assert_eq!(tree.focus(), Some(ids["t"]));
    }

    #[rstest]
    #[case::visible_child_of_an_invisible_element(
        r#"<div id="p" style="visibility: hidden"><span id="t" style="visibility: visible"></span></div>"#
    )]
    #[case::child_of_role_none(r#"<div id="p" role="none"><span id="t"></span></div>"#)]
    fn the_members_below_a_left_out_element_are_lifted(#[case] markup: &str) {
        let (_, ids, tree) = built(markup);

        assert!(tree.node(ids["p"]).is_none());
        assert_eq!(tree.node(ids["t"]).unwrap().parent, Some(BODY));
        assert_eq!(tree.node(BODY).unwrap().children, [ids["t"]]);
    }

    #[test]
    fn a_focusable_element_with_role_none_keeps_its_implicit_role() {
        let (_, ids, tree) = built(r#"<button id="t" role="none"></button>"#);

        assert_eq!(element(&tree, ids["t"]).role, Some(crate::Role::Button));
    }

    #[rstest]
    #[case::content_of_a_button(r#"<button id="p"><span id="t">x</span></button>"#)]
    #[case::content_of_a_textarea(r#"<textarea id="p">x</textarea>"#)]
    fn a_leaf_has_no_children(#[case] markup: &str) {
        let (_, ids, tree) = built(markup);

        assert_eq!(tree.node(ids["p"]).unwrap().children, [] as [NodeId; 0]);
    }

    #[rstest]
    #[case::focusable(r#"<button id="p"><span id="t" tabindex="0">x</span></button>"#)]
    #[case::global_attribute(r#"<button id="p"><span id="t" aria-label="y">x</span></button>"#)]
    fn a_marked_descendant_of_a_button_stays_a_member(#[case] markup: &str) {
        let (document, ids, tree) = built(markup);
        let text = document.tree().first_child(ids["t"]).unwrap();

        assert_eq!(tree.node(ids["p"]).unwrap().children, [ids["t"]]);
        assert!(tree.node(text).is_none());
    }

    #[test]
    fn children_and_parents_agree_in_tree_order() {
        let (document, ids, tree) = built(concat!(
            r#"<div id="t"><p id="a">x</p><div role="none"><span id="b"></span></div>"#,
            r#"<span id="c"></span></div>"#,
        ));
        let children = [ids["a"], ids["b"], ids["c"]];
        let text = document.tree().first_child(ids["a"]).unwrap();

        assert_eq!(tree.node(ids["t"]).unwrap().children, children);
        for child in children {
            assert_eq!(tree.node(child).unwrap().parent, Some(ids["t"]));
        }
        assert_eq!(tree.node(ids["a"]).unwrap().children, [text]);
        assert_eq!(
            tree.node(text).unwrap().content,
            Content::Text("x".to_owned())
        );
        assert_eq!(tree.node(text).unwrap().parent, Some(ids["a"]));
    }

    #[test]
    fn focus_is_the_focused_node() {
        let (mut document, ids) = page(r#"<button id="t"></button>"#);
        assert_eq!(document.accessibility_tree().focus(), None);

        document.request_focus(ids["t"], false);

        assert_eq!(document.accessibility_tree().focus(), Some(ids["t"]));
    }

    #[test]
    fn a_focused_node_that_is_no_member_is_not_the_focus() {
        let (mut document, ids) = page(r#"<textarea id="p"></textarea><button id="t"></button>"#);
        document
            .append_child(&RecordingView::default(), ids["p"], ids["t"])
            .unwrap();
        document.request_focus(ids["t"], false);

        assert_eq!(document.accessibility_tree().focus(), None);
    }

    #[rstest]
    #[case::button(r#"<button id="t"></button>"#, true)]
    #[case::tabindex(r#"<div id="t" tabindex="-1"></div>"#, true)]
    #[case::disabled_button(r#"<button id="t" disabled></button>"#, false)]
    #[case::div(r#"<div id="t"></div>"#, false)]
    fn focusable_is_the_focusable_area_of_html(#[case] markup: &str, #[case] want: bool) {
        let (_, ids, tree) = built(markup);

        assert_eq!(element(&tree, ids["t"]).focusable, want);
    }

    #[test]
    fn the_tree_is_kept_while_nothing_changes() {
        let (document, _, tree) = built("");

        assert!(Rc::ptr_eq(&tree, &document.accessibility_tree()));
    }

    #[test]
    fn an_attribute_change_gives_a_new_tree() {
        let (mut document, ids, tree) = built(r#"<button id="t"></button>"#);

        document.set_attribute(ids["t"], "aria-label", "n").unwrap();
        let next = document.accessibility_tree();

        assert!(!Rc::ptr_eq(&tree, &next));
        assert_eq!(element(&next, ids["t"]).name, "n");
    }

    #[test]
    fn a_text_edit_gives_a_new_tree() {
        let (mut document, ids, _) = built(r#"<input id="t">"#);

        document.seed_text_control_value(ids["t"], "");
        type_into(&mut document, ids["t"], "ab");

        assert_eq!(field(&document.accessibility_tree(), ids["t"]).value, "ab");
    }

    #[test]
    fn a_hover_that_changes_display_gives_a_new_tree() {
        let (mut document, ids, tree) = built(concat!(
            r#"<style>#p:hover span { display: none }</style>"#,
            r#"<div id="p"><span id="t"></span></div>"#,
        ));
        assert!(tree.node(ids["t"]).is_some());

        document.set_hover_path(&[ids["p"]]);

        assert!(document.accessibility_tree().node(ids["t"]).is_none());
    }

    #[test]
    fn a_custom_validity_message_gives_a_new_tree_with_the_invalid_state() {
        let (mut document, ids, tree) = built(r#"<input id="t"><input id="r" required value="v">"#);

        document.set_custom_validity(ids["t"], "no");
        document.set_custom_validity(ids["r"], "no");
        let next = document.accessibility_tree();

        assert_eq!(element(&tree, ids["t"]).states.invalid, None);
        assert_eq!(element(&next, ids["t"]).states.invalid, Some(Invalid::True));
        assert_eq!(element(&next, ids["r"]).states.invalid, None);
    }

    #[test]
    fn a_text_input_reports_its_text_and_selection() {
        let (mut document, ids) = page(r#"<input id="t" value="abcd">"#);
        document.edit_text_control(ids["t"], |state| state.select(1, 3));

        let field = field(&document.accessibility_tree(), ids["t"]);

        assert_eq!(
            (field.value.as_str(), field.anchor, field.caret),
            ("abcd", 1, 3)
        );
        assert!(!field.multiline && !field.password);
    }

    #[test]
    fn a_backward_selection_keeps_the_anchor_after_the_caret() {
        let (mut document, ids) = page(r#"<input id="t" value="abcd">"#);
        document.edit_text_control(ids["t"], |state| state.select(3, 1));

        let field = field(&document.accessibility_tree(), ids["t"]);

        assert_eq!((field.anchor, field.caret), (3, 1));
    }

    #[test]
    fn a_textarea_is_multiline_and_keeps_its_line_breaks() {
        let (_, ids, tree) = built("<textarea id=\"t\">a\nb</textarea>");

        let field = field(&tree, ids["t"]);

        assert_eq!((field.value.as_str(), field.multiline), ("a\nb", true));
    }

    #[test]
    fn a_password_is_masked_with_its_offsets() {
        let (mut document, ids) = page(r#"<input id="t" type="password">"#);
        document.seed_text_control_value(ids["t"], "");
        type_into(&mut document, ids["t"], "abe\u{301}\u{1F600}");
        document.edit_text_control(ids["t"], |state| state.select(2, 9));

        let field = field(&document.accessibility_tree(), ids["t"]);

        assert_eq!(field.value, "\u{2022}".repeat(6));
        assert_eq!((field.anchor, field.caret), (6, 18));
        assert!(field.password);
    }

    #[test]
    fn a_number_input_reports_text_that_is_no_number() {
        let (mut document, ids) = page(r#"<input id="t" type="number">"#);
        document.seed_text_control_value(ids["t"], "");
        type_into(&mut document, ids["t"], "1e");

        assert_eq!(field(&document.accessibility_tree(), ids["t"]).value, "1e");
    }

    #[test]
    fn an_input_without_a_text_state_is_empty() {
        let (_, ids, tree) = built(r#"<input id="t">"#);

        let field = field(&tree, ids["t"]);

        assert_eq!(
            (field.value.as_str(), field.anchor, field.caret),
            ("", 0, 0)
        );
    }

    #[test]
    fn a_div_has_no_text_field() {
        let (_, ids, tree) = built(r#"<div id="t"></div>"#);

        assert_eq!(element(&tree, ids["t"]).text_field, None);
    }

    #[test]
    fn an_owned_treeitem_takes_its_level_from_its_owners() {
        let (_, ids, tree) = built(concat!(
            r#"<div role="tree"><div role="treeitem" aria-level="2">"#,
            r#"<div role="group" aria-owns="t"></div></div></div>"#,
            r#"<div id="t" role="treeitem"></div>"#,
        ));

        assert_eq!(element(&tree, ids["t"]).properties.level, Some(3));
    }

    #[test]
    fn a_child_of_a_live_region_starts_none() {
        let (_, ids, tree) = built(r#"<div role="status"><p id="t"></p></div>"#);

        assert_eq!(element(&tree, ids["t"]).live, None);
    }

    #[rstest]
    #[case::descendant(
        r#"<div id="f" role="listbox" aria-activedescendant="t"><p><b id="t" role="option"></b></p></div>"#,
        true
    )]
    #[case::owned(concat!(
        r#"<div id="f" role="listbox" aria-activedescendant="t" aria-owns="t"></div>"#,
        r#"<div id="t" role="option"></div>"#
    ), true)]
    #[case::controlled(concat!(
        r#"<div id="f" role="combobox" aria-controls="l" aria-activedescendant="t"></div>"#,
        r#"<div id="l" role="listbox"><div id="t" role="option"></div></div>"#
    ), true)]
    #[case::controlled_itself(concat!(
        r#"<div id="f" role="combobox" aria-controls="t" aria-activedescendant="t"></div>"#,
        r#"<div id="t" role="listbox"></div>"#
    ), false)]
    #[case::controlled_element_without_support(concat!(
        r#"<div id="f" role="combobox" aria-controls="l" aria-activedescendant="t"></div>"#,
        r#"<div id="l"><div id="t" role="option"></div></div>"#
    ), false)]
    #[case::controlled_by_a_listbox(concat!(
        r#"<div id="f" role="listbox" aria-controls="l" aria-activedescendant="t"></div>"#,
        r#"<div id="l" role="listbox"><div id="t" role="option"></div></div>"#
    ), false)]
    #[case::outside(concat!(
        r#"<div id="f" role="listbox" aria-activedescendant="t"></div>"#,
        r#"<div id="t" role="option"></div>"#
    ), false)]
    #[case::itself(
        r#"<div id="f" role="listbox" aria-activedescendant="f"><b id="t"></b></div>"#,
        false
    )]
    #[case::hidden(
        r#"<div id="f" role="listbox" aria-activedescendant="t"><b id="t" role="option" hidden></b></div>"#,
        false
    )]
    #[case::missing(
        r#"<div id="f" role="listbox" aria-activedescendant="x"><b id="t" role="option"></b></div>"#,
        false
    )]
    #[case::unsupported_role(
        r#"<div id="f" aria-activedescendant="t"><b id="t" role="option"></b></div>"#,
        false
    )]
    fn the_active_descendant_is_one_that_the_focused_node_holds_or_controls(
        #[case] markup: &str,
        #[case] valid: bool,
    ) {
        let (mut document, ids) = page(markup);
        document.set_attribute(ids["f"], "tabindex", "0").unwrap();
        document.request_focus(ids["f"], false);
        let _ = document.plan_focus_frame();

        let tree = document.accessibility_tree();

        assert_eq!(tree.focus(), Some(ids["f"]));
        assert_eq!(tree.active_descendant(), valid.then(|| ids["t"]));
    }

    #[test]
    fn an_unfocused_node_has_no_active_descendant() {
        let (_, _, tree) =
            built(r#"<div aria-activedescendant="t"><b id="t" role="option"></b></div>"#);

        assert_eq!(tree.active_descendant(), None);
    }
}
