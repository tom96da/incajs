// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `label` elements of a labelable element.

use std::collections::HashMap;
use std::rc::Rc;

use inca_node::form::{InputKind, input_kind};
use inca_node::tree::{AttributeValue, NodeId, VirtualNode, VirtualTree};

use crate::DocumentState;

/// Whether `element` is a labelable element of HTML.
pub(crate) fn is_labelable(element: &VirtualNode) -> bool {
    [
        "button", "meter", "output", "progress", "select", "textarea",
    ]
    .iter()
    .any(|&name| element.is_html(name))
        || (element.is_html("input") && input_kind(element) != InputKind::Hidden)
}

/// The `label` elements of each element that has one, in one tree.
pub(crate) type Labels = HashMap<NodeId, Vec<NodeId>>;

impl DocumentState {
    /// The `label` elements of the tree of `control` whose labeled control is `control`, in tree
    /// order. The labels of the tree last asked about are kept until the document changes.
    #[must_use]
    pub fn labels(&self, control: NodeId) -> Vec<NodeId> {
        if !self.tree.get(control).is_some_and(is_labelable) {
            return Vec::new();
        }
        self.labels_of_tree(control)
            .get(&control)
            .cloned()
            .unwrap_or_default()
    }

    /// The labeled control of the element `label`, `None` for a `label` that labels nothing.
    pub(crate) fn labeled_control(&self, label: NodeId) -> Option<NodeId> {
        self.labels_of_tree(label)
            .iter()
            .find_map(|(&control, labels)| labels.contains(&label).then_some(control))
    }

    /// The labels of the tree of `node`.
    fn labels_of_tree(&self, node: NodeId) -> Rc<Labels> {
        let root = self.tree.ancestors(node).last().unwrap_or(node);
        let key = (self.revision(), root);
        let mut cache = self.labels.borrow_mut();
        match &*cache {
            Some((revision, top, labels)) if (*revision, *top) == key => Rc::clone(labels),
            _ => {
                let labels = Rc::new(labels_under(&self.tree, root));
                *cache = Some((key.0, key.1, Rc::clone(&labels)));
                labels
            }
        }
    }
}

/// The labels of the tree under `root`. A `label` with `for` labels the first element of the tree
/// with that ID when it is labelable, and one without `for` labels its first labelable descendant.
fn labels_under(tree: &VirtualTree, root: NodeId) -> Labels {
    let ids = tree.subtree(root);
    let labelable = |&id: &NodeId| tree.get(id).is_some_and(is_labelable);
    let mut first_with_id = HashMap::new();
    for &id in &ids {
        if let Some(name) = tree
            .get(id)
            .and_then(|node| node.attributes().get("id"))
            .map(AttributeValue::text)
            .filter(|name| !name.is_empty())
        {
            first_with_id.entry(name).or_insert(id);
        }
    }
    let mut labels = Labels::new();
    for &id in &ids {
        let Some(label) = tree.get(id).filter(|node| node.is_html("label")) else {
            continue;
        };
        let control = match label.attributes().get("for") {
            Some(name) => first_with_id.get(&name.text()).copied().filter(labelable),
            None => tree.subtree(id).into_iter().skip(1).find(labelable),
        };
        if let Some(control) = control {
            labels.entry(control).or_default().push(id);
        }
    }
    labels
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::page;
    use rstest::rstest;

    #[rstest]
    #[case::not_labelable(r#"<label id="l" for="x">L</label><div id="x"></div>"#)]
    #[case::second_of_two_ids(r#"<label id="l" for="x">L</label><div id="x"></div><input id="x">"#)]
    #[case::hidden_input(r#"<label id="l" for="x">L</label><input id="x" type="hidden">"#)]
    fn a_label_for_an_element_that_is_not_labelable_labels_nothing(#[case] markup: &str) {
        let (document, ids) = page(markup);

        assert_eq!(document.labels(ids["x"]), []);
    }

    #[test]
    fn the_labels_of_a_control_follow_a_change_of_for() {
        let (mut document, ids) = page(r#"<label id="l" for="x">L</label><input id="x">"#);
        assert_eq!(document.labels(ids["x"]), [ids["l"]]);

        document.set_attribute(ids["l"], "for", "y").unwrap();

        assert_eq!(document.labels(ids["x"]), []);
    }

    #[test]
    fn a_label_in_a_template_labels_nothing_outside_it() {
        let (document, ids) =
            page(r#"<template><label id="l" for="x">L</label></template><input id="x">"#);

        assert_eq!(document.labels(ids["x"]), []);
    }
}
