// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The rules for putting a node under a parent.

use super::{NodeId, NodeKind, TreeError, VirtualNode, VirtualTree};

impl VirtualTree {
    /// The checks of an insertion in DOM order:
    ///
    /// - the ids exist;
    /// - the parent is no leaf;
    /// - the node is no ancestor of the parent;
    /// - the reference is a child of the parent;
    /// - the node is no document;
    /// - a document parent keeps to one element and no text.
    ///
    /// `replaced` is the child the insertion removes. It changes nothing.
    pub(super) fn check_insertion(
        &self,
        parent_id: NodeId,
        node_id: NodeId,
        reference_id: Option<NodeId>,
        replaced: Option<NodeId>,
    ) -> Result<(), TreeError> {
        let parent = self
            .nodes
            .get(&parent_id)
            .ok_or(TreeError::NodeNotFound(parent_id))?;
        if !self.nodes.contains_key(&node_id) {
            return Err(TreeError::NodeNotFound(node_id));
        }
        if let Some(reference_id) = reference_id
            && !self.nodes.contains_key(&reference_id)
        {
            return Err(TreeError::NodeNotFound(reference_id));
        }
        if parent.is_character_data() {
            return Err(TreeError::LeafParent(parent_id));
        }
        if self.is_self_or_ancestor(node_id, parent_id) {
            return Err(TreeError::WouldCycle(node_id));
        }
        if let Some(reference_id) = reference_id
            && !parent.children.contains(&reference_id)
        {
            return Err(TreeError::NotAChild {
                parent: parent_id,
                child: reference_id,
            });
        }
        if self
            .nodes
            .get(&node_id)
            .is_some_and(VirtualNode::is_document)
        {
            return Err(TreeError::DocumentInserted(node_id));
        }
        if parent.is_document() {
            let kinds = self
                .nodes_to_move(node_id)
                .into_iter()
                .map(|id| self.nodes.get(&id).map(VirtualNode::kind));
            self.check_document_child(parent, kinds, |id| Some(id) != replaced, node_id)?;
        }
        Ok(())
    }

    /// The rules of a document parent: no text, at most one element in all. `kinds` are the kinds of
    /// the nodes that go in, with `None` for an unknown node. `stays` tells which children of the
    /// parent are still there after the insertion. `node_id` is the id of the error.
    pub(super) fn check_document_child(
        &self,
        parent: &VirtualNode,
        kinds: impl IntoIterator<Item = Option<NodeKind>>,
        stays: impl Fn(NodeId) -> bool,
        node_id: NodeId,
    ) -> Result<(), TreeError> {
        let (mut texts, mut elements) = (0, 0);
        for kind in kinds {
            match kind {
                Some(NodeKind::Text) => texts += 1,
                Some(NodeKind::Comment) | None => {}
                Some(_) => elements += 1,
            }
        }
        let held = parent.children.iter().filter(|&&id| stays(id)).any(|id| {
            self.nodes
                .get(id)
                .is_some_and(|n| n.kind() != NodeKind::Comment)
        });
        if texts > 0 || elements > 1 || (elements == 1 && held) {
            return Err(TreeError::DocumentChild(node_id));
        }
        Ok(())
    }

    /// The nodes an insertion of `node_id` moves: `node_id`, or the children of `node_id` when it
    /// is a fragment. An unknown id gives itself.
    #[must_use]
    pub fn nodes_to_move(&self, node_id: NodeId) -> Vec<NodeId> {
        match self.nodes.get(&node_id) {
            Some(node) if node.kind() == NodeKind::Fragment => node.children.clone(),
            _ => vec![node_id],
        }
    }

    /// Whether `candidate` is `of` itself or sits above it. The parentless content of a template
    /// continues at its template.
    pub(super) fn is_self_or_ancestor(&self, candidate: NodeId, of: NodeId) -> bool {
        let mut current = Some(of);
        while let Some(id) = current {
            if id == candidate {
                return true;
            }
            current = self
                .nodes
                .get(&id)
                .and_then(|node| node.parent.or(node.owner));
        }
        false
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::tests::{Fixture, children, family, node, not_a_child};
    use crate::tree::{COMMENT_TAG, FRAGMENT_TAG, TEXT_TAG};

    #[rstest]
    #[case::parent(|_: NodeId, child: NodeId| (999, child, None))]
    #[case::node(|parent: NodeId, _: NodeId| (parent, 999, None))]
    #[case::reference(|parent: NodeId, child: NodeId| (parent, child, Some(999)))]
    fn insert_before_unknown_ids_error(
        #[case] ids: fn(NodeId, NodeId) -> (NodeId, NodeId, Option<NodeId>),
    ) {
        let mut tree = VirtualTree::new();
        let parent = node(&mut tree, "div");
        let child = node(&mut tree, "span");
        let (parent, node_id, reference) = ids(parent, child);

        assert_eq!(
            tree.insert_before(parent, node_id, reference).unwrap_err(),
            TreeError::NodeNotFound(999)
        );
    }

    #[test]
    fn insert_before_throws_for_a_reference_that_is_not_a_child() {
        let mut tree = VirtualTree::new();
        let (parent, _) = family(&mut tree, 1);
        let (other, others) = family(&mut tree, 1);
        let reference = others[0];
        let extra = node(&mut tree, "span");

        assert_eq!(
            tree.insert_before(parent, extra, Some(reference))
                .unwrap_err(),
            not_a_child(parent, reference)
        );
        assert_eq!(tree.get(extra).unwrap().parent(), None);
        assert_eq!(children(&tree, other), others);
    }

    #[test]
    fn insert_before_checks_the_leaf_parent_before_the_reference() {
        let mut tree = VirtualTree::new();
        let leaf = node(&mut tree, TEXT_TAG);
        let extra = node(&mut tree, "span");
        let stray = node(&mut tree, "span");

        assert_eq!(
            tree.insert_before(leaf, extra, Some(stray)).unwrap_err(),
            TreeError::LeafParent(leaf)
        );
    }

    #[test]
    fn insert_before_checks_the_cycle_before_the_reference() {
        let mut tree = VirtualTree::new();
        let (parent, kids) = family(&mut tree, 1);
        let stray = node(&mut tree, "span");

        assert_eq!(
            tree.insert_before(kids[0], parent, Some(stray))
                .unwrap_err(),
            TreeError::WouldCycle(parent)
        );
    }

    #[test]
    fn insert_before_checks_the_reference_before_the_root() {
        let mut f = Fixture::new();
        let parent = node(&mut f.tree, "div");
        let stray = node(&mut f.tree, "span");

        assert_eq!(
            f.tree
                .insert_before(parent, f.root, Some(stray))
                .unwrap_err(),
            not_a_child(parent, stray)
        );
    }

    #[test]
    fn insert_before_checks_the_reference_before_the_adjustment() {
        let mut tree = VirtualTree::new();
        let (parent, _) = family(&mut tree, 1);
        let loose = node(&mut tree, "span");

        assert_eq!(
            tree.insert_before(parent, loose, Some(loose)).unwrap_err(),
            not_a_child(parent, loose)
        );
    }

    #[test]
    fn a_leaf_node_cannot_be_a_parent() {
        let mut tree = VirtualTree::new();
        let leaf = node(&mut tree, TEXT_TAG);
        let extra = node(&mut tree, "span");

        assert_eq!(
            tree.append_child(leaf, extra).unwrap_err(),
            TreeError::LeafParent(leaf)
        );
    }

    #[test]
    fn attaching_a_node_under_itself_is_refused() {
        let mut tree = VirtualTree::new();
        let one = node(&mut tree, "div");

        assert_eq!(
            tree.append_child(one, one).unwrap_err(),
            TreeError::WouldCycle(one)
        );
    }

    #[test]
    fn attaching_an_ancestor_under_its_descendant_is_refused() {
        let mut tree = VirtualTree::new();
        let (grandparent, kids) = family(&mut tree, 1);
        let child = node(&mut tree, "div");
        tree.append_child(kids[0], child).unwrap();

        assert_eq!(
            tree.append_child(child, grandparent).unwrap_err(),
            TreeError::WouldCycle(grandparent)
        );
        assert_eq!(children(&tree, grandparent), kids);
    }

    #[test]
    fn append_moves_a_child_that_is_already_in_the_parent_to_the_end() {
        let mut tree = VirtualTree::new();
        let (parent, kids) = family(&mut tree, 3);

        tree.append_child(parent, kids[0]).unwrap();

        assert_eq!(children(&tree, parent), [kids[1], kids[2], kids[0]]);
    }

    #[rstest]
    #[case::template(|template: NodeId, _: NodeId, _: NodeId| template)]
    #[case::ancestor_of_the_template(|_: NodeId, ancestor: NodeId, _: NodeId| ancestor)]
    fn a_node_above_the_content_cannot_go_into_the_content(
        #[case] pick: fn(NodeId, NodeId, NodeId) -> NodeId,
    ) {
        let mut tree = VirtualTree::new();
        let ancestor = node(&mut tree, "div");
        let template = node(&mut tree, "template");
        let inside = node(&mut tree, "span");
        tree.append_child(ancestor, template).unwrap();
        let content = tree.template_content(template).unwrap();
        tree.append_child(content, inside).unwrap();
        let moved = pick(template, ancestor, inside);

        assert_eq!(
            tree.append_child(content, moved).unwrap_err(),
            TreeError::WouldCycle(moved)
        );
    }

    #[test]
    fn the_document_cannot_be_inserted() {
        let (mut f, document) = Fixture::with_document();
        let parent = node(&mut f.tree, "div");

        assert_eq!(
            f.tree.append_child(parent, document).unwrap_err(),
            TreeError::DocumentInserted(document)
        );
    }

    type Operand = fn(&mut VirtualTree) -> NodeId;

    fn fragment_of(tree: &mut VirtualTree, tags: &[&str]) -> NodeId {
        let fragment = node(tree, FRAGMENT_TAG);
        for tag in tags {
            let child = node(tree, tag);
            tree.append_child(fragment, child).unwrap();
        }
        fragment
    }

    #[rstest]
    #[case::second_element(|tree: &mut VirtualTree| node(tree, "div"))]
    #[case::text(|tree: &mut VirtualTree| node(tree, TEXT_TAG))]
    #[case::fragment_of_two_elements(|tree: &mut VirtualTree| fragment_of(tree, &["div", "span"]))]
    fn the_document_refuses(#[case] make: Operand) {
        let (mut f, document) = Fixture::with_document();
        let operand = make(&mut f.tree);

        assert_eq!(
            f.tree.append_child(document, operand).unwrap_err(),
            TreeError::DocumentChild(operand)
        );
        assert_eq!(children(&f.tree, document), [f.root]);
    }

    #[rstest]
    #[case::comment_before_root(|tree: &mut VirtualTree| node(tree, COMMENT_TAG), true)]
    #[case::fragment_of_comments(|tree: &mut VirtualTree| fragment_of(tree, &[COMMENT_TAG, COMMENT_TAG]), false)]
    fn the_document_takes(#[case] make: Operand, #[case] before_root: bool) {
        let (mut f, document) = Fixture::with_document();
        let operand = make(&mut f.tree);
        let reference = before_root.then_some(f.root);

        f.tree.insert_before(document, operand, reference).unwrap();

        assert_eq!(f.tree.document_element(), Some(f.root));
    }

    #[test]
    fn the_document_takes_an_element_after_its_element_left() {
        let (mut f, document) = Fixture::with_document();
        let comment = node(&mut f.tree, COMMENT_TAG);
        f.tree.append_child(document, comment).unwrap();
        f.tree.remove_child(document, f.root).unwrap();
        let next = node(&mut f.tree, "div");

        f.tree.append_child(document, next).unwrap();

        assert_eq!(f.tree.document_element(), Some(next));
    }

    #[test]
    fn the_root_can_be_replaced_in_the_document() {
        let (mut f, document) = Fixture::with_document();
        let operand = node(&mut f.tree, "div");

        f.tree.replace_child(document, operand, f.root).unwrap();

        assert_eq!(children(&f.tree, document), [operand]);
    }

    #[test]
    fn a_comment_cannot_be_replaced_by_an_element_beside_the_root() {
        let (mut f, document) = Fixture::with_document();
        let comment = node(&mut f.tree, COMMENT_TAG);
        f.tree.append_child(document, comment).unwrap();
        let element = node(&mut f.tree, "div");

        assert_eq!(
            f.tree
                .replace_child(document, element, comment)
                .unwrap_err(),
            TreeError::DocumentChild(element)
        );
    }
}
