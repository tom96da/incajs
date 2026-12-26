// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Holding, releasing, sweeping and destroying nodes.

use std::collections::{HashMap, HashSet};

use super::{NodeId, TreeError, VirtualTree};
use crate::form::Touched;

impl VirtualTree {
    /// Keeps `id` and its subtree out of [`sweep`](Self::sweep) while it has
    /// no parent. Holding a held, attached or document node changes nothing
    /// visible. [`destroy_node`](Self::destroy_node) ends the hold.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::NodeNotFound`] if `id` names no node.
    pub fn hold(&mut self, id: NodeId) -> Result<(), TreeError> {
        if !self.nodes.contains_key(&id) {
            return Err(TreeError::NodeNotFound(id));
        }
        self.held.insert(id);
        self.orphans.remove(&id);
        Ok(())
    }

    /// Ends the hold of `id`. A parentless node other than the document
    /// becomes an orphan. An unknown or unheld `id` changes nothing.
    pub fn release(&mut self, id: NodeId) {
        if self.held.remove(&id) {
            self.orphan_if_free(id);
        }
    }

    /// Whether a [`sweep`](Self::sweep) would free a node.
    #[must_use]
    pub fn has_orphans(&self) -> bool {
        !self.orphans.is_empty()
    }

    /// Frees every orphan with its subtree, as
    /// [`destroy_node`](Self::destroy_node) does, and returns every freed id.
    pub fn sweep(&mut self) -> Vec<NodeId> {
        let mut orphans: Vec<NodeId> = self.orphans.drain().collect();
        orphans.sort_unstable();
        orphans
            .into_iter()
            .flat_map(|id| self.destroy_node(id))
            .collect()
    }

    /// Marks `id` an orphan when it is a parentless node, not the document, not held and not the
    /// content of a template.
    pub(super) fn orphan_if_free(&mut self, id: NodeId) {
        let free = self
            .nodes
            .get(&id)
            .is_some_and(|n| n.parent.is_none() && n.owner.is_none())
            && self.document != Some(id)
            && !self.held.contains(&id);
        if free {
            self.orphans.insert(id);
        }
    }

    /// Whether `id` is the document or its parent chain reaches it. Always true while no document
    /// is declared. With one, a destroyed or unknown id is not connected.
    #[must_use]
    pub fn is_connected(&self, id: NodeId) -> bool {
        let Some(document) = self.document else {
            return true;
        };
        let mut current = Some(id);
        while let Some(id) = current {
            if id == document {
                return self.nodes.contains_key(&id);
            }
            current = self.nodes.get(&id).and_then(|node| node.parent);
        }
        false
    }

    /// Frees `id` and its whole subtree, detaching it from its parent first,
    /// and returns every freed id, `id` among them.
    ///
    /// The subtree goes too because a caller removing a node holds that
    /// node's id and nothing below it. Also ends the hold of every freed id.
    /// A template frees its content with it. The document stays, detached, with everything
    /// below it. An unknown `id` and the content of a template free
    /// nothing and return an empty `Vec`: destroying twice is a no-op, not an error.
    pub fn destroy_node(&mut self, id: NodeId) -> Vec<NodeId> {
        if self.nodes.get(&id).is_none_or(|node| node.owner.is_some()) {
            return Vec::new();
        }
        self.generation += 1;
        self.detach(id);

        let mut freed = Vec::new();
        let mut touched = Touched::default();
        // The document stays, detached, and the Radios below it lose the ancestors that went.
        let mut kept = Vec::new();
        let mut pending = vec![id];
        while let Some(current) = pending.pop() {
            if self.document == Some(current) {
                self.detach(current);
                kept.push(current);
            } else if let Some(node) = self.nodes.remove(&current) {
                touched.add_id_of_freed(&node);
                pending.extend(node.children.iter().copied());
                pending.extend(node.content);
                self.held.remove(&current);
                self.orphans.remove(&current);
                self.checked_radios.remove(&current);
                self.settled_selects.remove(&current);
                freed.push(current);
            }
        }
        touched.merge(Touched::subtrees(self, kept));
        self.settle_radio_groups_touching(&touched);
        self.settle_selects();
        freed
    }
}

/// A node that leaves its place, as it was before the tree call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Removal {
    /// The node that leaves.
    pub id: NodeId,
    /// Whether the node had a parent before the call.
    pub attached: bool,
    /// The node right before its subtree in tree order that does not leave in the same call.
    pub before: Option<NodeId>,
}

impl VirtualTree {
    /// Records where each of `ids` sits before a tree call moves or removes it. The `before` of a
    /// node is the node right before its subtree in tree order. While that node is one of `ids` or
    /// lies below one of them, the walk goes on before that one.
    #[must_use]
    pub fn removals(&self, ids: &[NodeId]) -> Vec<Removal> {
        let removal = |id: NodeId, before: Option<NodeId>| Removal {
            id,
            attached: self.get(id).is_some_and(|node| node.parent().is_some()),
            before,
        };
        if let [id] = ids {
            return vec![removal(*id, self.preceding(*id))];
        }
        let listed: HashSet<NodeId> = ids.iter().copied().collect();
        let mut results: HashMap<NodeId, Option<NodeId>> = HashMap::new();
        ids.iter()
            .map(|&id| {
                let before = self.before_past(id, &listed, &results);
                results.insert(id, before);
                removal(id, before)
            })
            .collect()
    }

    /// The node right before the subtree of `id` that is neither in `listed` nor below one of
    /// them. `results` holds the answers of the listed nodes read so far.
    fn before_past(
        &self,
        id: NodeId,
        listed: &HashSet<NodeId>,
        results: &HashMap<NodeId, Option<NodeId>>,
    ) -> Option<NodeId> {
        let mut found = self.preceding(id)?;
        loop {
            let Some(inside) = self.ancestors(found).find(|node| listed.contains(node)) else {
                return Some(found);
            };
            if let Some(&known) = results.get(&inside) {
                return known;
            }
            found = self.preceding(inside)?;
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::tests::{Fixture, node};
    use rstest::rstest;

    /// `p > (a > a1, b > b1, c > c1, l > x)`, with each node found by its name.
    fn family() -> (VirtualTree, HashMap<&'static str, NodeId>) {
        let mut tree = VirtualTree::new();
        let mut ids = HashMap::new();
        for (name, parent) in [
            ("p", None),
            ("a", Some("p")),
            ("b", Some("p")),
            ("c", Some("p")),
            ("l", Some("p")),
            ("a1", Some("a")),
            ("b1", Some("b")),
            ("c1", Some("c")),
            ("x", Some("l")),
        ] {
            let id = tree.create_node("div").unwrap();
            if let Some(parent) = parent {
                tree.append_child(ids[parent], id).unwrap();
            }
            ids.insert(name, id);
        }
        (tree, ids)
    }

    #[rstest]
    #[case::siblings_with_children(&["a", "b", "c"], "c", "p")]
    #[case::siblings_in_reverse_order(&["c", "b"], "c", "a1")]
    #[case::a_node_below_a_listed_node(&["l", "x"], "x", "c1")]
    #[case::one_node(&["b"], "b", "a1")]
    fn removals_take_each_before_past_the_listed_nodes(
        #[case] listed: &[&str],
        #[case] node: &str,
        #[case] expected: &str,
    ) {
        let (tree, ids) = family();
        let listed: Vec<NodeId> = listed.iter().map(|name| ids[name]).collect();

        let removals = tree.removals(&listed);

        let found = removals.iter().find(|entry| entry.id == ids[node]);
        assert_eq!(found.unwrap().before, Some(ids[expected]));
    }

    #[test]
    fn a_removal_tells_whether_the_node_had_a_parent() {
        let (tree, ids) = family();

        let removals = tree.removals(&[ids["p"], ids["a"]]);

        assert_eq!(
            removals.iter().map(|r| r.attached).collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    fn destroy_frees_the_whole_subtree() {
        let mut tree = VirtualTree::new();
        let root = tree.create_node("div").unwrap();
        let branch = tree.create_node("div").unwrap();
        let leaf = tree.create_node("#text").unwrap();
        tree.append_child(root, branch).unwrap();
        tree.append_child(branch, leaf).unwrap();

        let mut freed = tree.destroy_node(branch);
        freed.sort_unstable();

        assert_eq!(
            freed,
            vec![branch, leaf],
            "a descendant is unreachable once its root is gone, so it must go too"
        );
        assert!(tree.get(branch).is_none());
        assert!(tree.get(leaf).is_none());
        assert_eq!(tree.get(root).unwrap().children(), []);
    }

    #[test]
    fn destroy_is_a_no_op_the_second_time_and_for_an_unknown_id() {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("div").unwrap();

        assert_eq!(tree.destroy_node(node), vec![node]);
        assert_eq!(tree.destroy_node(node), []);
        assert_eq!(tree.destroy_node(9999), []);
    }

    #[test]
    fn a_tree_without_a_document_connects_every_id() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("div").unwrap();
        assert!(tree.is_connected(id));
        assert!(tree.is_connected(999));
    }

    #[test]
    fn a_destroyed_node_is_not_connected_under_a_document() {
        let (mut f, _) = Fixture::with_document();
        let child = f.add(f.root, "div", "child");
        f.tree.destroy_node(child);
        assert!(!f.tree.is_connected(child));
    }

    #[test]
    fn an_unknown_id_is_not_connected_under_a_document() {
        let (f, _) = Fixture::with_document();
        assert!(!f.tree.is_connected(999));
    }

    fn orphan_pair(tree: &mut VirtualTree) -> (NodeId, NodeId) {
        let parent = tree.create_node("div").unwrap();
        let child = tree.create_node("span").unwrap();
        tree.append_child(parent, child).unwrap();
        (parent, child)
    }

    #[test]
    fn sweep_frees_an_orphan_and_its_subtree() {
        let mut tree = VirtualTree::new();
        let (parent, child) = orphan_pair(&mut tree);

        assert_eq!(tree.sweep(), [parent, child]);
        assert!(tree.get(parent).is_none());
        assert!(tree.get(child).is_none());
        assert!(!tree.has_orphans());
    }

    #[test]
    fn an_insert_before_the_sweep_saves_the_node() {
        let (mut f, _) = Fixture::with_document();
        let (parent, child) = orphan_pair(&mut f.tree);
        f.tree.append_child(f.root, parent).unwrap();

        assert_eq!(f.tree.sweep(), []);
        assert!(f.tree.get(parent).is_some());
        assert!(f.tree.get(child).is_some());
    }

    #[test]
    fn a_held_parentless_node_survives_until_it_is_released() {
        let mut tree = VirtualTree::new();
        let (parent, child) = orphan_pair(&mut tree);
        tree.hold(parent).unwrap();

        assert_eq!(tree.sweep(), []);
        assert!(tree.get(child).is_some());

        tree.release(parent);
        assert!(tree.has_orphans());
        assert_eq!(tree.sweep(), [parent, child]);
    }

    #[test]
    fn a_held_attached_node_stays_after_it_is_detached() {
        let (mut f, _) = Fixture::with_document();
        let node = f.add(f.root, "div", "node");
        f.tree.hold(node).unwrap();
        f.tree.remove_child(f.root, node).unwrap();

        assert_eq!(f.tree.sweep(), []);
        assert!(f.tree.get(node).is_some());
    }

    #[test]
    fn destroy_node_clears_the_hold_and_the_orphan_entry() {
        let mut tree = VirtualTree::new();
        let held = tree.create_node("div").unwrap();
        let loose = tree.create_node("div").unwrap();
        tree.hold(held).unwrap();

        assert_eq!(tree.destroy_node(held), [held]);
        assert_eq!(tree.destroy_node(loose), [loose]);

        assert!(!tree.has_orphans());
        assert_eq!(tree.sweep(), []);
        assert!(!tree.held.contains(&held));
    }

    #[test]
    fn an_empty_orphan_set_sweeps_nothing() {
        let mut tree = VirtualTree::new();
        assert!(!tree.has_orphans());
        assert_eq!(tree.sweep(), []);
    }

    #[test]
    fn release_of_an_attached_node_makes_no_orphan() {
        let (mut f, _) = Fixture::with_document();
        let node = f.add(f.root, "div", "node");
        f.tree.hold(node).unwrap();

        f.tree.release(node);

        assert!(!f.tree.has_orphans());
    }

    #[test]
    fn the_document_is_never_an_orphan() {
        let (mut f, document) = Fixture::with_document();
        f.tree.hold(document).unwrap();
        f.tree.release(document);

        assert!(!f.tree.has_orphans());
        assert_eq!(f.tree.sweep(), []);
        assert!(f.tree.get(document).is_some());
    }

    #[test]
    fn hold_of_an_unknown_id_errors() {
        let mut tree = VirtualTree::new();
        assert_eq!(tree.hold(7), Err(TreeError::NodeNotFound(7)));
    }

    #[test]
    fn a_detached_node_is_an_orphan_until_it_is_inserted() {
        let (mut f, _) = Fixture::with_document();
        let node = f.add(f.root, "div", "node");
        assert!(!f.tree.has_orphans());

        f.tree.remove_child(f.root, node).unwrap();

        assert!(f.tree.has_orphans());
        assert_eq!(f.tree.sweep(), [node]);
    }

    #[test]
    fn a_held_node_under_a_swept_orphan_is_freed_with_it() {
        let mut tree = VirtualTree::new();
        let (parent, child) = orphan_pair(&mut tree);
        tree.hold(child).unwrap();

        assert_eq!(tree.sweep(), [parent, child]);
        assert!(tree.held.is_empty());

        tree.release(child);
        assert!(!tree.has_orphans());
    }

    #[test]
    fn releasing_the_content_leaves_it_unswept() {
        let mut tree = VirtualTree::new();
        let template = node(&mut tree, "template");
        let content = tree.template_content(template).unwrap();
        tree.hold(content).unwrap();

        tree.release(content);

        assert!(!tree.orphans.contains(&content));
    }

    #[test]
    fn sweeping_a_template_frees_its_content_and_the_nodes_in_it() {
        let mut tree = VirtualTree::new();
        let template = node(&mut tree, "template");
        let content = tree.template_content(template).unwrap();
        let inner = node(&mut tree, "span");
        tree.append_child(content, inner).unwrap();

        let mut freed = tree.sweep();
        freed.sort_unstable();

        assert_eq!(freed, [template, content, inner]);
        assert!(tree.get(content).is_none());
    }

    #[test]
    fn destroying_the_content_frees_nothing() {
        let mut tree = VirtualTree::new();
        let template = node(&mut tree, "template");
        let content = tree.template_content(template).unwrap();

        assert_eq!(tree.destroy_node(content), []);
        assert!(tree.get(content).is_some());
    }

    #[test]
    fn a_chain_under_the_document_is_connected() {
        let (mut f, _) = Fixture::with_document();
        let mid = f.add(f.root, "div", "mid");
        let leaf = f.add(mid, "div", "leaf");

        assert!(f.tree.is_connected(leaf));
    }

    #[test]
    fn the_document_is_connected() {
        let (f, document) = Fixture::with_document();

        assert!(f.tree.is_connected(document));
    }

    #[test]
    fn the_document_element_removed_takes_its_subtree_out_of_connection() {
        let (mut f, document) = Fixture::with_document();
        let child = f.add(f.root, "div", "child");

        f.tree.remove_child(document, f.root).unwrap();

        assert!(!f.tree.is_connected(child));
    }

    #[test]
    fn the_document_element_appended_again_connects_its_subtree() {
        let (mut f, document) = Fixture::with_document();
        let child = f.add(f.root, "div", "child");
        f.tree.remove_child(document, f.root).unwrap();

        f.tree.append_child(document, f.root).unwrap();

        assert!(f.tree.is_connected(child));
    }

    #[test]
    fn destroying_the_document_frees_nothing_and_keeps_it() {
        let (mut f, document) = Fixture::with_document();

        let freed = f.tree.destroy_node(document);

        assert_eq!(freed, []);
        assert!(f.tree.get(document).is_some());
    }

    #[test]
    fn the_sweep_frees_a_removed_body_and_keeps_the_document() {
        let (mut f, document) = Fixture::with_document();
        let body = f.add(f.root, "body", "body");
        f.tree.remove_child(f.root, body).unwrap();

        assert_eq!(f.tree.sweep(), [body]);
        assert!(f.tree.get(document).is_some());
    }
}
