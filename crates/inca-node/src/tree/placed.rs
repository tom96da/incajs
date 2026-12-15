// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where an insertion leaves its nodes: the top of the tree they entered and the nodes whose
//! place changes.

use super::{NodeId, NodeKind, VirtualTree};

/// Where an insertion left its nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// `None` when the parent is connected, otherwise the top of the parent's tree.
    pub top: Option<NodeId>,
    /// The nodes whose keeper changes, in pre-order for each inserted subtree.
    pub ids: Vec<NodeId>,
}

impl VirtualTree {
    /// The nodes an insertion moves, read before it, each with whether it is connected. A
    /// fragment stands for its children, each given as not connected.
    #[must_use]
    pub fn moving(&self, nodes: &[NodeId]) -> Vec<(NodeId, bool)> {
        let mut moving = Vec::new();
        for &id in nodes {
            match self.get(id) {
                Some(node) if node.kind() == NodeKind::Fragment => {
                    moving.extend(node.children().iter().map(|&child| (child, false)));
                }
                _ => moving.push((id, self.is_connected(id))),
            }
        }
        moving
    }

    /// The top of the tree of `id`: `None` for a connected node, otherwise the root of its parent
    /// chain, which is `id` itself without a parent and the content fragment inside a template.
    #[must_use]
    pub fn top_of(&self, id: NodeId) -> Option<NodeId> {
        if self.is_connected(id) {
            None
        } else {
            self.root_of(id).ok()
        }
    }

    /// Where the insertion of `moving` under `parent` left its nodes, read after it. A subtree that
    /// was connected and is connected now adds no id.
    #[must_use]
    pub fn placed(&self, parent: NodeId, moving: &[(NodeId, bool)]) -> Placed {
        let top = self.top_of(parent);
        let ids = moving
            .iter()
            .filter(|&&(id, was_connected)| !(was_connected && self.is_connected(id)))
            .flat_map(|&(id, _)| self.subtree(id))
            .collect();
        Placed { top, ids }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;

    /// A tree with a document that holds `attached`, and the detached `top > (a > a1, b)` and
    /// `other`.
    struct Rig {
        tree: VirtualTree,
        attached: NodeId,
        top: NodeId,
        a: NodeId,
        a1: NodeId,
        b: NodeId,
        other: NodeId,
    }

    fn rig() -> Rig {
        let mut tree = VirtualTree::new();
        let document = tree.create_node("#document").unwrap();
        tree.set_document(document);
        let [attached, top, a, a1, b, other] = [(); 6].map(|()| tree.create_node("div").unwrap());
        tree.append_child(document, attached).unwrap();
        tree.append_child(top, a).unwrap();
        tree.append_child(a, a1).unwrap();
        tree.append_child(top, b).unwrap();
        Rig {
            tree,
            attached,
            top,
            a,
            a1,
            b,
            other,
        }
    }

    #[test]
    fn moving_gives_the_children_of_a_fragment_as_not_connected() {
        let mut r = rig();
        let fragment = r.tree.create_node("#fragment").unwrap();
        r.tree.append_child(fragment, r.other).unwrap();

        let moving = r.tree.moving(&[fragment, r.attached, r.top]);

        assert_eq!(
            moving,
            [(r.other, false), (r.attached, true), (r.top, false)]
        );
    }

    #[test]
    fn placed_gives_no_top_under_a_connected_parent() {
        let r = rig();

        let placed = r.tree.placed(r.attached, &[(r.other, false)]);

        assert_eq!(placed.top, None);
    }

    #[test]
    fn placed_gives_the_root_under_a_detached_parent() {
        let r = rig();

        let placed = r.tree.placed(r.a, &[(r.other, false)]);

        assert_eq!(placed.top, Some(r.top));
    }

    #[test]
    fn placed_lists_no_id_for_a_connected_subtree_that_stays_connected() {
        let r = rig();

        let placed = r.tree.placed(r.attached, &[(r.attached, true)]);

        assert_eq!(placed.ids, []);
    }

    #[rstest]
    #[case::detached_into_the_document(true, false)]
    #[case::connected_into_a_detached_tree(false, true)]
    #[case::detached_between_detached_trees(false, false)]
    fn placed_lists_the_whole_subtree_unless_it_stays_connected(
        #[case] into_document: bool,
        #[case] was_connected: bool,
    ) {
        let r = rig();
        let parent = if into_document { r.attached } else { r.other };

        let placed = r.tree.placed(parent, &[(r.top, was_connected)]);

        assert_eq!(placed.ids, [r.top, r.a, r.a1, r.b]);
    }

    #[test]
    fn placed_leaves_the_content_of_a_template_out_of_the_ids() {
        let mut r = rig();
        let template = r.tree.create_node("template").unwrap();
        r.tree.append_child(r.top, template).unwrap();
        let content = r.tree.template_content(template).unwrap();

        let placed = r.tree.placed(r.attached, &[(r.top, false)]);

        assert!(!placed.ids.contains(&content));
        assert!(placed.ids.contains(&template));
    }
}
