// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The elements that `aria-owns` moves in the accessibility tree, and the children and parents
//! that follow from it.

use std::collections::HashMap;
use std::iter::successors;
use std::rc::Rc;

use inca_node::tree::{NodeId, VirtualTree};

use super::AriaReferences;
use crate::DocumentState;

/// The ownership that `aria-owns` resolves to.
#[derive(Debug, Default)]
pub(crate) struct Owns {
    owner_of: HashMap<NodeId, NodeId>,
    owned: HashMap<NodeId, Vec<NodeId>>,
}

impl DocumentState {
    /// The DOM children of `id` that no element owns, then the elements it owns.
    pub(super) fn accessibility_children(&self, id: NodeId) -> Vec<NodeId> {
        let owns = self.owns();
        self.tree.get(id).map_or_default(|node| {
            node.children()
                .iter()
                .filter(|child| !owns.owner_of.contains_key(child))
                .chain(owns.owned.get(&id).into_iter().flatten())
                .copied()
                .collect()
        })
    }

    /// The owner of `id`, else its DOM parent.
    pub(super) fn accessibility_parent(&self, id: NodeId) -> Option<NodeId> {
        parent_in(&self.tree, &self.owns(), id)
    }

    /// `id` and every node below it through the accessibility children, in pre-order.
    pub(super) fn accessibility_subtree(&self, id: NodeId) -> Vec<NodeId> {
        let mut ids = Vec::new();
        let mut pending = vec![id];
        while let Some(current) = pending.pop() {
            ids.push(current);
            pending.extend(self.accessibility_children(current).into_iter().rev());
        }
        ids
    }

    /// The ownership of the document, kept until the document or its interaction state changes.
    fn owns(&self) -> Rc<Owns> {
        let key = (self.revision(), self.tree.interaction_generation());
        if let Some((revision, interaction, owns)) = &*self.owns.borrow()
            && (*revision, *interaction) == key
        {
            return Rc::clone(owns);
        }
        let owns = Rc::new(self.resolve_owns());
        *self.owns.borrow_mut() = Some((key.0, key.1, Rc::clone(&owns)));
        owns
    }

    /// Takes the owners in tree order, and ignores each reference that ARIA does not resolve. It
    /// reads no role and no name, which both read the ownership.
    fn resolve_owns(&self) -> Owns {
        let tree = &self.tree;
        let mut owns = Owns::default();
        let Some(top) = tree.document_element() else {
            return owns;
        };
        let focused = self.focus.active_node(tree, &self.style);
        for owner in tree.subtree(top) {
            let Some(references) = tree.aria_elements(owner, "aria-owns") else {
                continue;
            };
            // No role of an ancestor excludes the owner, since `aria-owns` is a global attribute.
            // A text control is a leaf, so an element it owned would leave the tree.
            let in_text_control =
                successors(Some(owner), |&id| parent_in(tree, &owns, id)).any(|id| {
                    tree.get(id)
                        .is_some_and(|node| node.text_control().is_some())
                });
            if in_text_control || self.hidden_for(owner, focused) {
                continue;
            }
            for element in references {
                if owns.owner_of.contains_key(&element)
                    || successors(Some(owner), |&id| parent_in(tree, &owns, id))
                        .any(|id| id == element)
                    || tree
                        .ancestors(element)
                        .any(|id| self.hidden_for(id, focused))
                {
                    continue;
                }
                owns.owner_of.insert(element, owner);
                owns.owned.entry(owner).or_default().push(element);
            }
        }
        owns
    }
}

fn parent_in(tree: &VirtualTree, owns: &Owns, id: NodeId) -> Option<NodeId> {
    owns.owner_of
        .get(&id)
        .copied()
        .or_else(|| tree.get(id)?.parent())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::DocumentState;
    use crate::tests::{BODY, RecordingView, page};
    use inca_node::tree::NodeId;
    use rstest::rstest;
    use std::collections::HashMap;

    fn children(document: &DocumentState, id: NodeId) -> Vec<NodeId> {
        document
            .accessibility_tree()
            .node(id)
            .unwrap()
            .children
            .clone()
    }

    fn parent(document: &DocumentState, id: NodeId) -> Option<NodeId> {
        document.accessibility_tree().node(id).unwrap().parent
    }

    fn ids_of(ids: &HashMap<String, NodeId>, names: &[&str]) -> Vec<NodeId> {
        names.iter().map(|&name| ids[name]).collect()
    }

    #[rstest]
    #[case::after_the_dom_children_in_token_order(
        r#"<div id="o" aria-owns="y x"><p id="a"></p></div><p id="x"></p><p id="y"></p>"#,
        &["a", "y", "x"]
    )]
    #[case::an_own_child(
        r#"<div id="o" aria-owns="a"><p id="a"></p><p id="b"></p></div>"#,
        &["b", "a"]
    )]
    #[case::a_missing_id(r#"<div id="o" aria-owns="no x"></div><p id="x"></p>"#, &["x"])]
    fn an_owner_has_its_dom_children_then_the_owned_elements(
        #[case] markup: &str,
        #[case] want: &[&str],
    ) {
        let (document, ids) = page(markup);

        assert_eq!(children(&document, ids["o"]), ids_of(&ids, want));
    }

    #[test]
    fn an_owned_element_leaves_its_dom_place_for_its_owner() {
        let (document, ids) = page(r#"<div id="o" aria-owns="x"></div><p id="x"></p>"#);

        assert_eq!(parent(&document, ids["x"]), Some(ids["o"]));
        assert_eq!(children(&document, BODY), [ids["o"]]);
    }

    #[test]
    fn the_first_owner_in_dom_order_keeps_an_element() {
        let (document, ids) = page(concat!(
            r#"<div id="a" aria-owns="x"></div><div id="b" aria-owns="x"></div>"#,
            r#"<p id="x"></p>"#,
        ));

        assert_eq!(parent(&document, ids["x"]), Some(ids["a"]));
        assert_eq!(children(&document, ids["b"]), [] as [NodeId; 0]);
    }

    #[rstest]
    #[case::itself(r#"<div id="o" aria-owns="o"></div>"#, "o", BODY)]
    #[case::its_dom_parent(r#"<div id="p"><div id="o" aria-owns="p"></div></div>"#, "p", BODY)]
    fn a_reference_that_makes_a_cycle_is_ignored(
        #[case] markup: &str,
        #[case] element: &str,
        #[case] want: NodeId,
    ) {
        let (document, ids) = page(markup);

        assert_eq!(parent(&document, ids[element]), Some(want));
    }

    #[test]
    fn an_owner_cannot_be_owned_by_the_element_it_owns() {
        let (document, ids) =
            page(r#"<div id="a" aria-owns="b"></div><div id="b" aria-owns="a"></div>"#);

        assert_eq!(parent(&document, ids["a"]), Some(BODY));
        assert_eq!(parent(&document, ids["b"]), Some(ids["a"]));
    }

    #[rstest]
    #[case::display_none(r#"<p id="x" style="display: none"></p>"#)]
    #[case::under_aria_hidden(r#"<div aria-hidden="true"><p id="x"></p></div>"#)]
    #[case::under_an_invisible_element(
        r#"<div style="visibility: hidden"><p id="x" style="visibility: visible"></p></div>"#
    )]
    fn a_hidden_reference_stays_at_its_dom_place(#[case] referenced: &str) {
        let (document, ids) = page(&format!(r#"<div id="o" aria-owns="x"></div>{referenced}"#));

        assert_eq!(document.accessibility_children(ids["o"]), [] as [NodeId; 0]);
    }

    #[test]
    fn an_owner_under_aria_hidden_owns_nothing() {
        let (document, ids) =
            page(r#"<div aria-hidden="true"><div aria-owns="x"></div></div><p id="x"></p>"#);

        assert_eq!(parent(&document, ids["x"]), Some(BODY));
    }

    #[test]
    fn an_owner_inside_a_text_control_owns_nothing() {
        let (mut document, ids) = page(concat!(
            r#"<textarea id="a"></textarea><div id="o" aria-owns="x"></div>"#,
            r#"<p id="x"></p>"#,
        ));
        document
            .append_child(&RecordingView::default(), ids["a"], ids["o"])
            .unwrap();

        assert_eq!(parent(&document, ids["x"]), Some(BODY));
    }

    #[rstest]
    #[case::input(r#"<input id="o" aria-owns="x">"#)]
    #[case::textarea(r#"<textarea id="o" aria-owns="x"></textarea>"#)]
    fn a_text_control_owns_nothing(#[case] owner: &str) {
        let (document, ids) = page(&format!(r#"{owner}<p id="x"></p>"#));

        assert_eq!(parent(&document, ids["x"]), Some(BODY));
        assert_eq!(children(&document, ids["o"]), [] as [NodeId; 0]);
    }

    #[test]
    fn an_owner_moved_out_of_a_text_control_owns_its_references() {
        let (mut document, ids) = page(concat!(
            r#"<section aria-owns="o"></section><textarea id="a"></textarea>"#,
            r#"<div id="o" aria-owns="x"></div><p id="x"></p>"#,
        ));
        document
            .append_child(&RecordingView::default(), ids["a"], ids["o"])
            .unwrap();

        assert_eq!(parent(&document, ids["x"]), Some(ids["o"]));
    }

    #[test]
    fn an_owner_below_a_button_owns_its_references() {
        let (document, ids) = page(concat!(
            r#"<button><div id="o" aria-owns="x"></div></button>"#,
            r#"<p id="x" aria-label="n"></p>"#,
        ));

        assert_eq!(parent(&document, ids["x"]), Some(ids["o"]));
    }

    #[test]
    fn the_members_that_an_owner_with_no_role_owns_are_lifted() {
        let (document, ids) = page(r#"<div id="p"><img alt="" aria-owns="x"></div><p id="x"></p>"#);

        assert_eq!(children(&document, ids["p"]), [ids["x"]]);
    }

    #[test]
    fn an_element_owned_out_of_a_button_is_a_member() {
        let (document, ids) =
            page(r#"<div id="o" aria-owns="x"></div><button><span id="x"></span></button>"#);

        assert_eq!(parent(&document, ids["x"]), Some(ids["o"]));
    }

    #[test]
    fn elements_set_from_a_script_are_owned() {
        let (mut document, ids) = page(r#"<div id="o"></div><p id="x"></p>"#);
        document
            .set_aria_elements(ids["o"], "aria-owns", Some(vec![ids["x"]]))
            .unwrap();

        assert_eq!(parent(&document, ids["x"]), Some(ids["o"]));
    }

    #[test]
    fn a_change_of_aria_owns_gives_a_tree_with_the_new_owner() {
        let (mut document, ids) =
            page(r#"<div id="a" aria-owns="x"></div><div id="b"></div><p id="x"></p>"#);
        assert_eq!(parent(&document, ids["x"]), Some(ids["a"]));

        document.remove_attribute(ids["a"], "aria-owns").unwrap();
        document.set_attribute(ids["b"], "aria-owns", "x").unwrap();

        assert_eq!(parent(&document, ids["x"]), Some(ids["b"]));
    }
}
