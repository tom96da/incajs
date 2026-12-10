// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `label` elements of a labelable element.

use inca_node::form::{InputKind, input_kind};
use inca_node::tree::{AttributeValue, NodeId, VirtualNode, VirtualTree};

/// Whether `element` is a labelable element of HTML.
pub(crate) fn is_labelable(element: &VirtualNode) -> bool {
    [
        "button", "meter", "output", "progress", "select", "textarea",
    ]
    .iter()
    .any(|&name| element.is_html(name))
        || (element.is_html("input") && input_kind(element) != InputKind::Hidden)
}

/// The `label` elements of the tree of `control` whose labeled control is `control`, in tree
/// order. A `label` with `for` labels the first element of the tree with that ID when it is
/// labelable, and one without `for` labels its first labelable descendant.
pub(crate) fn labels(tree: &VirtualTree, control: NodeId) -> Vec<NodeId> {
    let Some(element) = tree.get(control).filter(|node| is_labelable(node)) else {
        return Vec::new();
    };
    let root = tree.ancestors(control).last().unwrap_or(control);
    let own_id = element
        .attributes()
        .get("id")
        .map(AttributeValue::text)
        .filter(|id| tree.elements_with_ids(root, &[id.as_str()]).first() == Some(&control));
    tree.subtree(root)
        .into_iter()
        .filter(|&id| {
            tree.get(id)
                .filter(|node| node.is_html("label"))
                .is_some_and(|label| match label.attributes().get("for") {
                    Some(name) => own_id.as_deref() == Some(name.text().as_str()),
                    None => {
                        tree.subtree(id)
                            .into_iter()
                            .skip(1)
                            .find(|id| tree.get(*id).is_some_and(is_labelable))
                            == Some(control)
                    }
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::labels;
    use crate::tests::page;
    use rstest::rstest;

    #[rstest]
    #[case::not_labelable(r#"<label id="l" for="x">L</label><div id="x"></div>"#)]
    #[case::second_of_two_ids(r#"<label id="l" for="x">L</label><div id="x"></div><input id="x">"#)]
    #[case::hidden_input(r#"<label id="l" for="x">L</label><input id="x" type="hidden">"#)]
    fn a_label_for_an_element_that_is_not_labelable_labels_nothing(#[case] markup: &str) {
        let (document, ids) = page(markup);

        assert_eq!(labels(document.tree(), ids["x"]), []);
    }

    #[test]
    fn a_label_in_a_template_labels_nothing_outside_it() {
        let (document, ids) =
            page(r#"<template><label id="l" for="x">L</label></template><input id="x">"#);

        assert_eq!(labels(document.tree(), ids["x"]), []);
    }
}
