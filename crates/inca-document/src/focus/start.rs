// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where Tab starts while no node is focused.

use inca_node::tree::VirtualNode;
use inca_node::{NodeId, VirtualTree};

use super::FocusModel;

/// Where Tab starts while no node is focused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Start {
    /// A mouse press on `node`. `focusing` is the node the press focuses, until the model
    /// sees that focus.
    Press {
        node: NodeId,
        focusing: Option<NodeId>,
    },
    /// The node that took focus last.
    Focus(NodeId),
}

impl Start {
    pub(super) fn node(self) -> NodeId {
        match self {
            Self::Press { node, .. } | Self::Focus(node) => node,
        }
    }
}

/// Whether `node_id` is the document or a child of it. A tree without a document has none.
fn is_document_side(tree: &VirtualTree, node_id: NodeId) -> bool {
    tree.document().is_some_and(|document| {
        node_id == document || tree.get(node_id).and_then(VirtualNode::parent) == Some(document)
    })
}

impl FocusModel {
    /// Records a mouse press on `node_id` as where Tab starts while no node is
    /// focused. `focusing` is the node the press focuses, `None` when it
    /// focuses none or that node already holds focus. A press on `top`
    /// clears the start.
    pub fn press_start(&mut self, node_id: NodeId, top: NodeId, focusing: Option<NodeId>) {
        self.start = (node_id != top).then_some(Start::Press {
            node: node_id,
            focusing,
        });
    }

    /// The node Tab starts from while no node is focused.
    #[cfg(test)]
    pub(crate) fn start_node(&self) -> Option<NodeId> {
        self.start.map(Start::node)
    }

    /// Moves where Tab starts off `node_id`'s subtree, which leaves its
    /// place in the tree, to `before`, the node right before that place
    /// ([`VirtualTree::preceding`] taken before the change). A start that
    /// lies outside the subtree stays. `before` being the document or one of its children, or
    /// `None`, clears the start.
    pub fn start_leaves(&mut self, tree: &VirtualTree, node_id: NodeId, before: Option<NodeId>) {
        let Some(start) = self.start else { return };
        if tree
            .ancestors(start.node())
            .any(|ancestor| ancestor == node_id)
        {
            self.start = before
                .filter(|&before| !is_document_side(tree, before))
                .map(|node| Start::Press {
                    node,
                    focusing: None,
                });
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use inca_style::StyleCache;

    use super::*;
    use crate::tests::{BODY, FakeWindow, apply_frame, rooted_tree};

    #[rstest::rstest]
    #[case::before_is_document(false)]
    #[case::before_is_comment_sibling(true)]
    fn a_start_in_html_clears_when_html_leaves_the_document(#[case] comment: bool) {
        let (mut tree, ids) = rooted_tree(1);
        let document = tree.document().unwrap();
        let html = tree.html_element(document).unwrap();
        if comment {
            let comment = tree.create_node("#comment").unwrap();
            tree.insert_before(document, comment, Some(html)).unwrap();
        }
        let mut registry = FocusModel::default();
        registry.press_start(ids[0], html, None);
        let before = tree.preceding(html);
        tree.remove_child(document, html).unwrap();

        registry.start_leaves(&tree, html, before);

        assert_eq!(registry.start, None);
    }

    #[test]
    fn a_start_clears_when_it_leaves_as_the_first_child_of_html() {
        let (mut tree, _) = rooted_tree(0);
        let html = tree.html_element(tree.document().unwrap()).unwrap();
        let child = tree.create_node("div").unwrap();
        tree.insert_before(html, child, tree.first_child(html))
            .unwrap();
        let mut registry = FocusModel::default();
        registry.press_start(child, html, None);

        registry.start_leaves(&tree, child, tree.preceding(child));

        assert_eq!(registry.start, None);
    }

    #[test]
    fn removing_the_pressed_container_moves_the_start_to_body_where_tab_goes_on() {
        let (mut tree, ids) = rooted_tree(1);
        let document = tree.document().unwrap();
        let html = tree.html_element(document).unwrap();
        let app = tree.create_node("div").unwrap();
        tree.insert_before(BODY, app, Some(ids[0])).unwrap();
        let pressed = tree.create_node("span").unwrap();
        tree.append_child(app, pressed).unwrap();
        let (mut registry, mut surface) = (FocusModel::default(), FakeWindow::default());
        registry.mark_tab_dirty(ids[0]);
        let _ = apply_frame(&mut registry, &tree, &mut surface);
        registry.press_start(pressed, html, None);
        let before = tree.preceding(app);
        tree.remove_child(BODY, app).unwrap();

        registry.start_leaves(&tree, app, before);
        let start = registry.start_node();
        registry.observe_node(surface.focus);
        let (target, _) = registry.plan_tab(&tree, &StyleCache::new(), document, false);

        assert_eq!((start, target), (Some(BODY), Some(ids[0])));
    }

    #[test]
    fn a_parentless_before_keeps_the_start() {
        let (mut tree, ids) = rooted_tree(1);
        let html = tree.html_element(tree.document().unwrap()).unwrap();
        let (child, loose) = (ids[0], tree.create_node("div").unwrap());
        let mut registry = FocusModel::default();
        registry.press_start(child, html, None);

        registry.start_leaves(&tree, child, Some(loose));

        assert_eq!(
            registry.start,
            Some(Start::Press {
                node: loose,
                focusing: None
            })
        );
    }
}
