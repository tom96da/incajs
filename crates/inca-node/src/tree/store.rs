// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The store of the nodes: the document, the lookups and the walk between neighbours,
//! and the errors of the tree operations.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};

use super::{NodeId, VirtualNode, state};
use crate::form::OptionLists;
use crate::form::{SettledGroup, ValidityMemo};

/// How a [`VirtualTree`] operation fails. Returned as a `Result`, so a caller can turn it into whatever
/// handling it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeError {
    /// An id that doesn't, or no longer does, resolve to a node.
    NodeNotFound(NodeId),
    /// An attachment that would have made a node its own ancestor.
    WouldCycle(NodeId),
    /// Every id has been handed out.
    IdsExhausted,
    /// A text offset beyond the length of the data.
    IndexSize,
    /// A text node or a comment given as the parent of a child.
    LeafParent(NodeId),
    /// A reference or removed child that is not a child of the parent.
    NotAChild { parent: NodeId, child: NodeId },
    /// A document given as the node to insert.
    DocumentInserted(NodeId),
    /// A node the document cannot hold: text, a second element, or a fragment with either.
    DocumentChild(NodeId),
    /// A call that writes into the parent of a node, given a node that has no parent.
    NoParent(NodeId),
    /// A call that writes into the parent of a node whose parent is the document.
    DocumentParent(NodeId),
    /// A tag that starts with `#` and names no kind of node.
    UnknownTag,
    /// A call that reads or writes data, given a node that is no text node and no comment.
    NotCharacterData(NodeId),
    /// A call that works on text, given a node that is no text node.
    NotText(NodeId),
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TreeError::NodeNotFound(id) => write!(f, "unknown node id: {id}"),
            TreeError::WouldCycle(id) => {
                write!(
                    f,
                    "node {id} cannot be attached there because it would become its own ancestor"
                )
            }
            TreeError::IdsExhausted => write!(f, "node ids are exhausted. restart the app"),
            TreeError::IndexSize => write!(f, "the offset is beyond the length of the data"),
            TreeError::LeafParent(id) => write!(
                f,
                "node {id} cannot have children. insert into an element or a fragment"
            ),
            TreeError::NotAChild { parent, child } => write!(
                f,
                "node {child} is not a child of node {parent}. pass a child of the node you call it on"
            ),
            TreeError::DocumentInserted(_) => write!(
                f,
                "the document cannot be inserted because it is the top of the tree"
            ),
            TreeError::DocumentChild(_) => write!(
                f,
                "the document holds one element and no text. remove its element first or insert a single element"
            ),
            TreeError::NoParent(id) => write!(f, "node {id} has no parent to write into"),
            TreeError::DocumentParent(id) => write!(
                f,
                "node {id} is the element of the document. replace it through the document"
            ),
            TreeError::UnknownTag => write!(
                f,
                "the tag starts with # but names no kind of node. use #text, #comment, #document or #fragment"
            ),
            TreeError::NotCharacterData(id) => {
                write!(f, "node {id} holds no data. pass a text node or a comment")
            }
            TreeError::NotText(id) => write!(f, "node {id} is no text node. pass a text node"),
        }
    }
}

impl std::error::Error for TreeError {}

/// The hasher of the node map. The tree hands out the ids itself, so one multiplication spreads
/// them over the buckets.
#[derive(Debug, Default)]
pub(super) struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u32(u32::from(byte));
        }
    }

    fn write_u32(&mut self, id: u32) {
        self.0 = (self.0 ^ u64::from(id)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

/// Owns the whole retained tree. One instance per document.
/// Ids from one `VirtualTree` are meaningless in another.
// A memo of plain data, borrowed only while the tree computes it.
#[allow(clippy::disallowed_types)]
#[derive(Debug, Default)]
pub struct VirtualTree {
    pub(super) nodes: HashMap<NodeId, VirtualNode, BuildHasherDefault<IdHasher>>,
    pub(super) next_id: NodeId,
    pub(super) document: Option<NodeId>,
    pub(super) held: HashSet<NodeId>,
    pub(super) orphans: HashSet<NodeId>,
    /// The Radio `input`s whose checkedness is true, each with its group key at the last settle.
    pub(crate) checked_radios: HashMap<NodeId, SettledGroup>,
    /// The radio button groups and Radios whose checkedness changed since the last drain.
    pub(super) checked_changes: state::CheckedChanges,
    /// The `select`s whose list of options gained or lost an option since the last settle, each
    /// with whether a selected option is among the noted ones.
    pub(crate) selects_to_settle: Vec<(NodeId, bool)>,
    /// The `select`s the last settle left with one selected option, each with that option, and
    /// those it left with none where the display size asks for none.
    pub(crate) settled_selects: HashMap<NodeId, Option<NodeId>>,
    /// Bumped by every change to a node, a link or the document, so a cache built from the tree
    /// can tell that it is stale.
    pub(super) generation: u64,
    pub(super) interaction: state::InteractionState,
    /// The validity of the nodes of one generation, behind a cell since the matcher reads the
    /// tree by shared reference.
    pub(crate) validity: std::cell::RefCell<ValidityMemo>,
    /// The option lists of one generation, behind a cell for the same reason.
    pub(crate) option_lists: std::cell::RefCell<OptionLists>,
    /// How many times a form owner was looked up by the id a `form` attribute names, which walks
    /// the tree.
    #[cfg(test)]
    pub(crate) form_searches: std::cell::Cell<usize>,
}

impl VirtualTree {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The change counter: it grows with every change to a node, a link or the document, so a
    /// cache built from the tree can tell that it is stale.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Declares `id` the document that [`is_connected`](Self::is_connected) measures against.
    pub fn set_document(&mut self, id: NodeId) {
        self.generation += 1;
        self.document = Some(id);
        self.orphans.remove(&id);
        self.settle_radio_groups_of_new_document();
    }

    /// The document declared with [`set_document`](Self::set_document), if any.
    #[must_use]
    pub fn document(&self) -> Option<NodeId> {
        self.document
    }

    /// The first element child of the declared document, skipping comments. `None` while no
    /// document is declared or it has no element child.
    #[must_use]
    pub fn document_element(&self) -> Option<NodeId> {
        self.document_element_of(self.document?)
    }

    /// The document element of `document`: its first element child, skipping comments. `None`
    /// for an unknown id, a node that is no document, or a document with no element child.
    #[must_use]
    pub fn document_element_of(&self, document: NodeId) -> Option<NodeId> {
        let node = self.get(document).filter(|node| node.is_document())?;
        node.children()
            .iter()
            .copied()
            .find(|&id| self.get(id).is_some_and(VirtualNode::is_element))
    }

    /// The `html` element of `document`: its document element when that is an HTML `html`.
    #[must_use]
    pub fn html_element(&self, document: NodeId) -> Option<NodeId> {
        self.document_element_of(document)
            .filter(|&id| self.get(id).is_some_and(|node| node.is_html("html")))
    }

    /// The head element of `document`: the first HTML `head` child of its `html` element.
    #[must_use]
    pub fn head_element(&self, document: NodeId) -> Option<NodeId> {
        self.html_child(document, |node| node.is_html("head"))
    }

    /// The body element of `document`: the first child of its `html` element that is an HTML
    /// `body` or `frameset`.
    #[must_use]
    pub fn body_element(&self, document: NodeId) -> Option<NodeId> {
        self.html_child(document, |node| {
            node.is_html("body") || node.is_html("frameset")
        })
    }

    /// The first child of the `html` element of `document` that `wanted` accepts.
    fn html_child(
        &self,
        document: NodeId,
        wanted: impl Fn(&VirtualNode) -> bool,
    ) -> Option<NodeId> {
        self.get(self.html_element(document)?)?
            .children()
            .iter()
            .copied()
            .find(|&id| self.get(id).is_some_and(&wanted))
    }

    #[must_use]
    pub fn get(&self, id: NodeId) -> Option<&VirtualNode> {
        self.nodes.get(&id)
    }

    /// The ids of every node of the tree, attached or not, in no order.
    pub fn node_ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.nodes.keys().copied()
    }

    /// The node `id` for a change, and counts the change.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::NodeNotFound`] if `id` names no node.
    pub fn node_mut(&mut self, id: NodeId) -> Result<&mut VirtualNode, TreeError> {
        self.generation += 1;
        self.nodes.get_mut(&id).ok_or(TreeError::NodeNotFound(id))
    }

    /// `id` and its ancestors up to the root, nearest first. An id that names
    /// no node yields only itself.
    pub fn ancestors(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(Some(id), |&id| self.get(id).and_then(VirtualNode::parent))
    }

    /// The first child of `id`. `None` for a childless or unknown node.
    #[must_use]
    pub fn first_child(&self, id: NodeId) -> Option<NodeId> {
        self.get(id)?.children().first().copied()
    }

    /// The last child of `id`. `None` for a childless or unknown node.
    #[must_use]
    pub fn last_child(&self, id: NodeId) -> Option<NodeId> {
        self.get(id)?.children().last().copied()
    }

    /// The child of `id`'s parent right before `id`. `None` for the first child, a parentless
    /// node and an unknown node.
    #[must_use]
    pub fn previous_sibling(&self, id: NodeId) -> Option<NodeId> {
        let siblings = self.get(self.get(id)?.parent()?)?.children();
        let index = siblings.iter().position(|&child| child == id)?;
        siblings.get(index.checked_sub(1)?).copied()
    }

    /// The child of `id`'s parent right after `id`. `None` for the last child, a parentless
    /// node and an unknown node.
    #[must_use]
    pub fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        let siblings = self.get(self.get(id)?.parent()?)?.children();
        let index = siblings.iter().position(|&child| child == id)?;
        siblings.get(index + 1).copied()
    }

    /// The node right before `id`'s subtree in tree order: the last node of
    /// its previous sibling's subtree, or its parent when it is the first
    /// child. `None` for a node without a parent.
    #[must_use]
    pub fn preceding(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.get(id)?.parent()?;
        let siblings = self.get(parent)?.children();
        let index = siblings.iter().position(|&child| child == id)?;
        let Some(&previous) = index.checked_sub(1).and_then(|i| siblings.get(i)) else {
            return Some(parent);
        };
        let mut last = previous;
        while let Some(&child) = self.get(last).and_then(|node| node.children().last()) {
            last = child;
        }
        Some(last)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::{Fixture, HTML, SVG, node};
    use crate::tree::{COMMENT_TAG, DOCUMENT_TAG};
    use rstest::rstest;

    #[rstest]
    #[case::unknown_tag(
        TreeError::UnknownTag,
        "the tag starts with # but names no kind of node. use #text, #comment, #document or #fragment"
    )]
    #[case::not_character_data(
        TreeError::NotCharacterData(7),
        "node 7 holds no data. pass a text node or a comment"
    )]
    #[case::not_text(TreeError::NotText(7), "node 7 is no text node. pass a text node")]
    #[case::would_cycle(
        TreeError::WouldCycle(7),
        "node 7 cannot be attached there because it would become its own ancestor"
    )]
    #[case::leaf_parent(
        TreeError::LeafParent(7),
        "node 7 cannot have children. insert into an element or a fragment"
    )]
    #[case::document_inserted(
        TreeError::DocumentInserted(7),
        "the document cannot be inserted because it is the top of the tree"
    )]
    fn a_tree_error_has_a_message(#[case] error: TreeError, #[case] message: &str) {
        assert_eq!(error.to_string(), message);
    }

    #[test]
    fn ids_exhausted_has_a_message() {
        assert_eq!(
            TreeError::IdsExhausted.to_string(),
            "node ids are exhausted. restart the app"
        );
    }

    #[test]
    fn operations_on_unknown_ids_error_instead_of_panicking() {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("div").unwrap();

        assert_eq!(
            tree.append_child(node, 999).unwrap_err(),
            TreeError::NodeNotFound(999)
        );
        assert_eq!(
            tree.append_child(999, node).unwrap_err(),
            TreeError::NodeNotFound(999)
        );
        assert_eq!(
            tree.remove_child(999, node).unwrap_err(),
            TreeError::NodeNotFound(999)
        );
        assert_eq!(
            tree.set_attribute(999, "k", "v").unwrap_err(),
            TreeError::NodeNotFound(999)
        );
    }

    #[test]
    fn ancestors_lists_the_node_then_its_parents_up_to_the_root() {
        let mut tree = VirtualTree::new();
        let root = tree.create_node("div").unwrap();
        let mid = tree.create_node("div").unwrap();
        let leaf = tree.create_node("div").unwrap();
        tree.append_child(root, mid).unwrap();
        tree.append_child(mid, leaf).unwrap();

        assert_eq!(tree.ancestors(leaf).collect::<Vec<_>>(), [leaf, mid, root]);
        assert_eq!(tree.ancestors(root).collect::<Vec<_>>(), [root]);
    }

    #[test]
    fn ancestors_of_an_unknown_id_yields_only_that_id() {
        let tree = VirtualTree::new();
        assert_eq!(tree.ancestors(7).collect::<Vec<_>>(), [7]);
    }

    /// `parent` holds `a`, `b`, `c`. `lone_parent` holds `lone`. `loose` has no parent. The last
    /// entry is an id no node has.
    fn linked_tree() -> (VirtualTree, [NodeId; 8]) {
        let mut tree = VirtualTree::new();
        let [parent, a, b, c, lone_parent, lone, loose] =
            [(); 7].map(|()| tree.create_node("div").unwrap());
        for child in [a, b, c] {
            tree.append_child(parent, child).unwrap();
        }
        tree.append_child(lone_parent, lone).unwrap();
        (tree, [parent, a, b, c, lone_parent, lone, loose, 999])
    }

    const PARENT: usize = 0;
    const A: usize = 1;
    const B: usize = 2;
    const C: usize = 3;
    const LONE_PARENT: usize = 4;
    const LONE: usize = 5;
    const LOOSE: usize = 6;
    const UNKNOWN: usize = 7;

    #[rstest]
    #[case::first(A, Some(B))]
    #[case::middle(B, Some(C))]
    #[case::last(C, None)]
    #[case::only(LONE, None)]
    #[case::detached(LOOSE, None)]
    #[case::unknown(UNKNOWN, None)]
    fn next_sibling_is_the_child_after(#[case] node: usize, #[case] want: Option<usize>) {
        let (tree, ids) = linked_tree();

        assert_eq!(tree.next_sibling(ids[node]), want.map(|at| ids[at]));
    }

    #[rstest]
    #[case::first(A, None)]
    #[case::middle(B, Some(A))]
    #[case::last(C, Some(B))]
    #[case::only(LONE, None)]
    #[case::detached(LOOSE, None)]
    #[case::unknown(UNKNOWN, None)]
    fn previous_sibling_is_the_child_before(#[case] node: usize, #[case] want: Option<usize>) {
        let (tree, ids) = linked_tree();

        assert_eq!(tree.previous_sibling(ids[node]), want.map(|at| ids[at]));
    }

    #[rstest]
    #[case::several(PARENT, Some(A))]
    #[case::only(LONE_PARENT, Some(LONE))]
    #[case::childless(LOOSE, None)]
    #[case::unknown(UNKNOWN, None)]
    fn first_child_is_the_first_of_the_children(#[case] node: usize, #[case] want: Option<usize>) {
        let (tree, ids) = linked_tree();

        assert_eq!(tree.first_child(ids[node]), want.map(|at| ids[at]));
    }

    #[rstest]
    #[case::several(PARENT, Some(C))]
    #[case::only(LONE_PARENT, Some(LONE))]
    #[case::childless(LOOSE, None)]
    #[case::unknown(UNKNOWN, None)]
    fn last_child_is_the_last_of_the_children(#[case] node: usize, #[case] want: Option<usize>) {
        let (tree, ids) = linked_tree();

        assert_eq!(tree.last_child(ids[node]), want.map(|at| ids[at]));
    }

    #[test]
    fn preceding_is_none_without_a_parent() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("div").unwrap();

        assert_eq!(tree.preceding(id), None);
    }

    #[test]
    fn preceding_of_a_first_child_is_its_parent() {
        let mut tree = VirtualTree::new();
        let parent = tree.create_node("div").unwrap();
        let child = tree.create_node("div").unwrap();
        tree.append_child(parent, child).unwrap();

        assert_eq!(tree.preceding(child), Some(parent));
    }

    #[test]
    fn preceding_is_the_last_node_before_the_subtree() {
        let mut tree = VirtualTree::new();
        let parent = tree.create_node("div").unwrap();
        let first = tree.create_node("div").unwrap();
        let inner = tree.create_node("div").unwrap();
        let deepest = tree.create_node("div").unwrap();
        let second = tree.create_node("div").unwrap();
        tree.append_child(parent, first).unwrap();
        tree.append_child(first, inner).unwrap();
        tree.append_child(inner, deepest).unwrap();
        tree.append_child(parent, second).unwrap();

        assert_eq!(tree.preceding(second), Some(deepest));
    }

    #[test]
    fn a_declared_document_is_no_orphan() {
        let mut tree = VirtualTree::new();
        let document = tree.create_node(DOCUMENT_TAG).unwrap();
        tree.set_document(document);

        tree.sweep();

        assert!(tree.get(document).is_some());
    }

    #[test]
    fn the_document_element_skips_a_leading_comment() {
        let (mut f, document) = Fixture::with_document();
        let comment = node(&mut f.tree, COMMENT_TAG);
        f.tree
            .insert_before(document, comment, Some(f.root))
            .unwrap();

        assert_eq!(f.tree.document_element_of(document), Some(f.root));
        assert_eq!(f.tree.document_element(), Some(f.root));
    }

    /// A document that is not declared, holding an HTML `html`. Returns the document and `html`.
    fn html_document(tree: &mut VirtualTree) -> (NodeId, NodeId) {
        let document = node(tree, DOCUMENT_TAG);
        let html = node(tree, "html");
        tree.append_child(document, html).unwrap();
        (document, html)
    }

    /// Appends a new HTML element `tag` to `parent`.
    fn child(tree: &mut VirtualTree, parent: NodeId, tag: &str) -> NodeId {
        let id = node(tree, tag);
        tree.append_child(parent, id).unwrap();
        id
    }

    #[rstest]
    #[case::svg_html(Some(SVG), "html")]
    #[case::div(Some(HTML), "div")]
    fn there_is_no_html_element_when_the_document_element_is_no_html_html(
        #[case] namespace: Option<&str>,
        #[case] tag: &str,
    ) {
        let mut tree = VirtualTree::new();
        let document = node(&mut tree, DOCUMENT_TAG);
        let element = tree.create_element_ns(namespace, None, tag).unwrap();
        tree.append_child(document, element).unwrap();

        assert_eq!(tree.html_element(document), None);
    }

    #[test]
    fn the_head_element_is_the_first_head_child_of_html() {
        let mut tree = VirtualTree::new();
        let (document, html) = html_document(&mut tree);
        let body = child(&mut tree, html, "body");
        child(&mut tree, body, "head");
        let head = child(&mut tree, html, "head");
        child(&mut tree, html, "head");

        assert_eq!(tree.head_element(document), Some(head));
    }

    #[rstest]
    #[case::body("body")]
    #[case::frameset("frameset")]
    fn the_body_element_is_the_first_body_or_frameset_child_of_html(#[case] first: &str) {
        let mut tree = VirtualTree::new();
        let (document, html) = html_document(&mut tree);
        child(&mut tree, html, "head");
        let body = child(&mut tree, html, first);
        child(&mut tree, html, "body");
        child(&mut tree, html, "frameset");

        assert_eq!(tree.body_element(document), Some(body));
    }

    // The element holds `html > (head, body)`, so each lookup finds a node once it takes an
    // element for a document.
    #[rstest]
    #[case::document_element_of_unknown_id(VirtualTree::document_element_of, |_| 999)]
    #[case::document_element_of_element(VirtualTree::document_element_of, |div| div)]
    #[case::head_of_unknown_id(VirtualTree::head_element, |_| 999)]
    #[case::head_of_element(VirtualTree::head_element, |div| div)]
    #[case::body_of_unknown_id(VirtualTree::body_element, |_| 999)]
    #[case::body_of_element(VirtualTree::body_element, |div| div)]
    fn a_lookup_from_an_unknown_id_or_an_element_is_none(
        #[case] lookup: fn(&VirtualTree, NodeId) -> Option<NodeId>,
        #[case] pick: fn(NodeId) -> NodeId,
    ) {
        let mut tree = VirtualTree::new();
        let div = node(&mut tree, "div");
        let html = child(&mut tree, div, "html");
        child(&mut tree, html, "head");
        child(&mut tree, html, "body");

        assert_eq!(lookup(&tree, pick(div)), None);
    }

    #[rstest]
    #[case::head(VirtualTree::head_element)]
    #[case::body(VirtualTree::body_element)]
    fn a_lookup_in_a_document_without_html_is_none(
        #[case] lookup: fn(&VirtualTree, NodeId) -> Option<NodeId>,
    ) {
        let mut tree = VirtualTree::new();
        let document = node(&mut tree, DOCUMENT_TAG);
        let div = child(&mut tree, document, "div");
        child(&mut tree, div, "head");
        child(&mut tree, div, "body");

        assert_eq!(lookup(&tree, document), None);
    }

    #[test]
    fn set_document_keeps_only_the_last_checked_radio_it_connects() {
        let (mut f, _) = Fixture::with_document();
        let other = node(&mut f.tree, "div");
        let [a, b] = [(); 2].map(|()| {
            let radio = node(&mut f.tree, "input");
            for (key, value) in [("type", "radio"), ("name", "g"), ("checked", "")] {
                f.tree.set_attribute(radio, key, value).unwrap();
            }
            f.tree.append_child(other, radio).unwrap();
            radio
        });

        f.tree.set_document(other);

        assert_eq!([a, b].map(|id| f.tree.checkedness(id)), [false, true]);
    }

    #[test]
    fn there_is_no_document_element_among_only_comments() {
        let mut tree = VirtualTree::new();
        let document = tree.create_node(DOCUMENT_TAG).unwrap();
        let comment = tree.create_node(COMMENT_TAG).unwrap();
        tree.append_child(document, comment).unwrap();
        tree.set_document(document);

        assert_eq!(tree.document_element(), None);
    }
}
