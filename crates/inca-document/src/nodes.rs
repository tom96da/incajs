// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tree changes that create, copy, move, remove and free nodes and that write their data and
//! the hover and pressed paths, each with the steps that follow it, and the release of freed
//! nodes.

use inca_node::{InsertArg, Inserted, NodeId, Placement, Removal, TreeError, VirtualNode};

use crate::{DocumentState, Released, TextControlState, View};

impl DocumentState {
    /// Creates a node named `local_name`. See
    /// [`VirtualTree::create_node`](inca_node::VirtualTree::create_node).
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::create_node`](inca_node::VirtualTree::create_node).
    pub fn create_node(&mut self, local_name: impl Into<String>) -> Result<NodeId, TreeError> {
        self.tree.create_node(local_name)
    }

    /// Creates the element `local_name` in `namespace` with `prefix`. See
    /// [`VirtualTree::create_element_ns`](inca_node::VirtualTree::create_element_ns).
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::create_element_ns`](inca_node::VirtualTree::create_element_ns).
    pub fn create_element_ns(
        &mut self,
        namespace: Option<&str>,
        prefix: Option<&str>,
        local_name: impl Into<String>,
    ) -> Result<NodeId, TreeError> {
        self.tree.create_element_ns(namespace, prefix, local_name)
    }

    /// Copies `node_id`, with its descendants when `deep`, and returns the copy. A copy of an HTML
    /// `input` or `textarea` takes the typed text and the dirty flag of its original, with its
    /// caret at the start.
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::clone_subtree`](inca_node::VirtualTree::clone_subtree).
    pub fn clone_node(&mut self, node_id: NodeId, deep: bool) -> Result<NodeId, TreeError> {
        let made = self.tree.clone_subtree(node_id, deep)?;
        for &(original, copy) in &made {
            let is_text_control = self
                .tree
                .get(copy)
                .is_some_and(|node| node.text_control().is_some());
            let state = self.text_control(original).map(TextControlState::cloned);
            if let (true, Some(state)) = (is_text_control, state) {
                self.adopt_text_state(copy, state);
            }
        }
        made.first()
            .map(|&(_, copy)| copy)
            .ok_or(TreeError::NodeNotFound(node_id))
    }

    /// Keeps `node_id` from the sweep while it has no parent. See
    /// [`VirtualTree::hold`](inca_node::VirtualTree::hold).
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::hold`](inca_node::VirtualTree::hold).
    pub fn hold(&mut self, node_id: NodeId) -> Result<(), TreeError> {
        self.tree.hold(node_id)
    }

    /// Ends the hold of `node_id`. See [`VirtualTree::release`](inca_node::VirtualTree::release).
    pub fn release(&mut self, node_id: NodeId) {
        self.tree.release(node_id);
        self.changes += 1;
    }

    /// Replaces the data of the text node or comment `node_id`. See
    /// [`VirtualTree::set_data`](inca_node::VirtualTree::set_data).
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::set_data`](inca_node::VirtualTree::set_data).
    pub fn set_data(&mut self, node_id: NodeId, data: impl Into<String>) -> Result<(), TreeError> {
        self.tree.set_data(node_id, data)?;
        self.sync_parent_text_area(node_id);
        Ok(())
    }

    /// Replaces `count` units of the data of `node_id` from `offset` with `data`. See
    /// [`VirtualTree::replace_data`](inca_node::VirtualTree::replace_data).
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::replace_data`](inca_node::VirtualTree::replace_data).
    pub fn replace_data(
        &mut self,
        node_id: NodeId,
        offset: u32,
        count: u32,
        data: &str,
    ) -> Result<(), TreeError> {
        self.tree.replace_data(node_id, offset, count, data)?;
        self.sync_parent_text_area(node_id);
        Ok(())
    }

    /// Splits the text node `node_id` at `offset` and returns the new node with the rest. See
    /// [`VirtualTree::split_text`](inca_node::VirtualTree::split_text).
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::split_text`](inca_node::VirtualTree::split_text).
    pub fn split_text(&mut self, node_id: NodeId, offset: u32) -> Result<NodeId, TreeError> {
        let split = self.tree.split_text(node_id, offset)?;
        self.sync_parent_text_area(node_id);
        Ok(split)
    }

    /// Stores the hover path: the deepest hovered container and its ancestors. An empty path
    /// clears it. Returns whether the set changed.
    pub fn set_hover_path(&mut self, path: &[NodeId]) -> bool {
        self.tree.set_hover_path(path)
    }

    /// Stores the pressed path, like [`Self::set_hover_path`].
    pub fn set_active_path(&mut self, path: &[NodeId]) -> bool {
        self.tree.set_active_path(path)
    }

    /// Appends `node_id` to the children of `parent_id` and settles the nodes that move. Returns
    /// the position of the first inserted node.
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::insert_before`](inca_node::VirtualTree::insert_before).
    pub fn append_child(
        &mut self,
        view: &dyn View,
        parent_id: NodeId,
        node_id: NodeId,
    ) -> Result<usize, TreeError> {
        self.insert_before(view, parent_id, node_id, None)
    }

    /// Inserts `node_id` under `parent_id` before `reference_id`, or last without one, and settles
    /// the nodes that move. Returns the position of the first inserted node.
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::insert_before`](inca_node::VirtualTree::insert_before).
    pub fn insert_before(
        &mut self,
        view: &dyn View,
        parent_id: NodeId,
        node_id: NodeId,
        reference_id: Option<NodeId>,
    ) -> Result<usize, TreeError> {
        let taking = self.taking(&[node_id]);
        let (position, left) = self.tree.insert_before(parent_id, node_id, reference_id)?;
        self.taken(&taking, &[parent_id]);
        settle(self, view, &left);
        Ok(position)
    }

    /// Takes `child_id` out of `parent_id` and settles it.
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::remove_child`](inca_node::VirtualTree::remove_child).
    pub fn remove_child(
        &mut self,
        view: &dyn View,
        parent_id: NodeId,
        child_id: NodeId,
    ) -> Result<(), TreeError> {
        let left = self.tree.remove_child(parent_id, child_id)?;
        self.sync_text_areas(&[parent_id]);
        self.mark_children_dirty(&[parent_id]);
        settle(self, view, &left);
        Ok(())
    }

    /// Puts `node_id` in the place of `child_id` under `parent_id` and settles the nodes that
    /// leave their place.
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::replace_child`](inca_node::VirtualTree::replace_child).
    pub fn replace_child(
        &mut self,
        view: &dyn View,
        parent_id: NodeId,
        node_id: NodeId,
        child_id: NodeId,
    ) -> Result<(), TreeError> {
        let taking = self.taking(&[child_id, node_id]);
        let (_, left) = self.tree.replace_child(parent_id, node_id, child_id)?;
        self.taken(&taking, &[parent_id]);
        settle(self, view, &left);
        Ok(())
    }

    /// Checks and applies the insertion of `nodes` at `placement` of `node_id`, and settles the
    /// nodes that leave their place. Returns `None` without a change for `Before`, `After` and
    /// `ReplaceWith` on a node without a parent.
    ///
    /// # Errors
    ///
    /// The error of the plan or of the insertion. A failed plan changes nothing.
    pub fn insert_nodes(
        &mut self,
        view: &dyn View,
        node_id: NodeId,
        placement: Placement,
        nodes: &[InsertArg],
    ) -> Result<Option<Inserted>, TreeError> {
        let Some(insertion) = self.tree.plan_insertion(node_id, placement, nodes)? else {
            return Ok(None);
        };
        let moved = self.moved_by(node_id, placement, nodes);
        let new_parent = match placement {
            Placement::Before | Placement::After | Placement::ReplaceWith => {
                self.tree.get(node_id).and_then(VirtualNode::parent)
            }
            Placement::Append | Placement::Prepend | Placement::ReplaceChildren => Some(node_id),
        };
        let taking = self.taking(&moved);
        let inserted = self.tree.apply_insertion(insertion)?;
        self.taken(&taking, &new_parent.into_iter().collect::<Vec<_>>());
        settle(self, view, &inserted.removals);
        Ok(Some(inserted))
    }

    /// Frees `node_id` with its subtree, moves the Tab start off it and drops the state of the
    /// freed nodes in `view` and in the document, their listeners included.
    pub fn destroy_node(&mut self, view: &mut dyn View, node_id: NodeId) -> Released {
        self.drop_popup_in(node_id);
        let before = self.tree.preceding(node_id);
        self.move_tab_start(node_id, before);
        let taking = self.taking(&[node_id]);
        let freed = self.tree.destroy_node(node_id);
        self.taken(&taking, &[]);
        self.focus.recheck_radio_owners(&self.tree);
        let callbacks = free_ids(self, view, &freed);
        Released {
            nodes: freed,
            ..self.released(callbacks, [])
        }
    }

    /// Frees every orphan with its subtree and drops the state of the freed nodes in `view` and in
    /// the document, their listeners included. Returns the freed nodes with what their listeners
    /// leave to the JS side, or `None` when nothing was freed.
    pub fn sweep(&mut self, view: &mut dyn View) -> Option<Released> {
        let nodes = self.tree.sweep();
        if nodes.is_empty() {
            return None;
        }
        let callbacks = free_ids(self, view, &nodes);
        Some(Released {
            nodes,
            ..self.released(callbacks, [])
        })
    }

    /// Drops the document state of freed nodes and returns the callback ids their listeners held.
    pub(crate) fn forget(&mut self, ids: &[NodeId]) -> Vec<u32> {
        for &id in ids {
            self.warnings.forget(id);
            self.forms.forget(id);
            self.text_controls.remove(&id);
            self.history.forget(id);
            self.selection_events.forget(id);
            self.focus.forget(id);
            self.reveals.forget(id);
        }
        self.listeners.release_nodes(ids)
    }
}

/// Runs the steps that follow a tree change that took `removals` out of the tree. A node that had
/// a parent drops the focus it held with the reveals a focus asked for, moves the Tab start and
/// drops the undo steps of every text control of its subtree. Every node queues a focus re-check
/// and resets the scroll offsets of its subtree in `view`.
pub(crate) fn settle(state: &mut DocumentState, view: &dyn View, removals: &[Removal]) {
    for removal in removals {
        if removal.attached {
            state.drop_focus_in(removal.id);
            state.move_tab_start(removal.id, removal.before);
            state.drop_popup_in(removal.id);
            for node in state.tree.subtree_with_content(removal.id) {
                state.history.forget(node);
            }
        }
        state.mark_focus_dirty(removal.id);
        view.reset_scroll(&state.tree, removal.id);
    }
    // A move out and back in one turn leaves the owner equal again, so each change checks it.
    state.focus.recheck_radio_owners(&state.tree);
}

/// Drops the per-node state of the freed nodes `ids` in `view` and in `state`. Returns the callback
/// ids their listeners held.
pub(crate) fn free_ids(state: &mut DocumentState, view: &mut dyn View, ids: &[NodeId]) -> Vec<u32> {
    view.forget(ids);
    state.forget(ids)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::history::{depth, typed};
    use crate::tests::{
        BODY, NODE_IN_TREE, RecordingView, append_text, input_document, rooted_tree,
        textarea_document,
    };
    use crate::{Align, EventTargetId, Reveal, RevealOrigin};
    use inca_node::VirtualTree;
    use inca_node::form::is_placeholder_shown;
    use rstest::rstest;

    /// Settles `removals` on a document over `tree` whose focus `prepare` sets up first.
    fn settled(
        tree: VirtualTree,
        removals: &[Removal],
        prepare: impl FnOnce(&mut DocumentState),
    ) -> DocumentState {
        let mut state = DocumentState::from_tree(tree);
        prepare(&mut state);
        settle(&mut state, &RecordingView::default(), removals);
        state
    }

    /// The text, the selection and the dirty flag of the text control `node`.
    fn shown(document: &DocumentState, node: NodeId) -> (String, std::ops::Range<usize>, bool) {
        let state = document.text_control(node).unwrap();
        (state.value().to_owned(), state.selection(), state.dirty())
    }

    #[rstest]
    #[case::clean(false, "abc")]
    #[case::dirty(true, "xyz")]
    fn cloning_a_textarea_copies_the_text_state_with_the_caret_at_the_start(
        #[case] dirty: bool,
        #[case] want: &str,
    ) {
        let mut document = textarea_document();
        append_text(&mut document, NODE_IN_TREE, "abc");
        if dirty {
            document.set_text_control_value(NODE_IN_TREE, "xyz");
        }

        let copy = document.clone_node(NODE_IN_TREE, false).unwrap();

        assert_eq!(shown(&document, copy), (want.to_owned(), 0..0, dirty));
    }

    #[test]
    fn a_dirty_copy_of_a_textarea_ignores_a_change_of_its_children() {
        let mut document = textarea_document();
        document.set_text_control_value(NODE_IN_TREE, "xyz");
        let copy = document.clone_node(NODE_IN_TREE, false).unwrap();

        append_text(&mut document, copy, "more");

        assert_eq!(document.text_control(copy).unwrap().value(), "xyz");
    }

    #[test]
    fn cloning_an_input_puts_the_caret_at_the_start() {
        let mut document = input_document("abcx");
        let copy = document.clone_node(NODE_IN_TREE, false).unwrap();

        assert_eq!(shown(&document, copy), ("abcx".to_owned(), 0..0, false));
    }

    #[test]
    fn cloning_an_input_schedules_no_selection_event() {
        let mut document = input_document("abcx");
        document.clone_node(NODE_IN_TREE, false).unwrap();

        assert_eq!(document.take_selection_events(), vec![]);
    }

    #[test]
    fn cloning_an_input_records_no_history_step() {
        let mut document = input_document("abcx");
        document.clone_node(NODE_IN_TREE, false).unwrap();

        assert!(document.undo_edit().is_none());
    }

    #[test]
    fn a_copy_of_a_textarea_with_text_publishes_it_as_no_user_edit() {
        let mut document = textarea_document();
        append_text(&mut document, NODE_IN_TREE, "ab");
        let copy = document.clone_node(NODE_IN_TREE, false).unwrap();

        let control = document.tree().control_state(copy).unwrap();

        assert_eq!(control.value(), "ab");
        assert!(!control.is_user_edit() && !control.has_user_validity());
    }

    #[test]
    fn a_copy_of_a_textarea_with_text_does_not_match_placeholder_shown() {
        let mut document = textarea_document();
        document
            .set_attribute(NODE_IN_TREE, "placeholder", "p")
            .unwrap();
        append_text(&mut document, NODE_IN_TREE, "ab");
        let copy = document.clone_node(NODE_IN_TREE, false).unwrap();

        assert!(!is_placeholder_shown(document.tree(), copy));
    }

    #[test]
    fn cloning_a_textarea_without_a_text_state_makes_none() {
        let mut document = DocumentState::default();
        let area = document.create_node("textarea").unwrap();
        let copy = document.clone_node(area, false).unwrap();

        assert!(document.text_control(copy).is_none());
    }

    #[test]
    fn an_attached_node_that_leaves_moves_the_tab_start_to_its_before() {
        let (mut tree, ids) = rooted_tree(2);
        let removals = tree.removals(&[ids[1]]);
        tree.remove_child(BODY, ids[1]).unwrap();

        let state = settled(tree, &removals, |state| {
            state.press_start(ids[1], 0, None, false);
        });

        assert_eq!(state.focus().start_node(), Some(ids[0]));
    }

    #[test]
    fn an_attached_node_that_leaves_drops_the_focus_it_held() {
        let (mut tree, ids) = rooted_tree(2);
        let removals = tree.removals(&[ids[1]]);
        tree.remove_child(BODY, ids[1]).unwrap();

        let state = settled(tree, &removals, |state| state.observe_focus(Some(ids[1])));

        assert_eq!(state.focus().held_node(Some(ids[1])), None);
    }

    #[test]
    fn a_detached_node_leaves_the_tab_start_alone() {
        let (mut tree, _) = rooted_tree(1);
        let loose = tree.create_node("div").unwrap();
        let inner = tree.create_node("div").unwrap();
        tree.append_child(loose, inner).unwrap();
        let removals = tree.removals(&[loose]);

        let state = settled(tree, &removals, |state| {
            state.press_start(inner, 0, None, false);
        });

        assert_eq!(state.focus().start_node(), Some(inner));
    }

    #[test]
    fn a_removed_node_queues_a_focus_recheck() {
        let (tree, ids) = rooted_tree(1);
        let removals = tree.removals(&[ids[0]]);

        let mut state = settled(tree, &removals, |_| {});

        assert!(state.take_tab_dirty().contains(&ids[0]));
    }

    #[test]
    fn an_attached_node_that_leaves_drops_the_reveals_its_focus_asked_for() {
        let (mut tree, ids) = rooted_tree(1);
        let removals = tree.removals(&[ids[0]]);
        tree.remove_child(BODY, ids[0]).unwrap();

        let mut state = settled(tree, &removals, |state| {
            state.reveals.queue(Reveal::focus(ids[0]));
            state.queue_reveal(ids[0], Align::Start, Align::Start);
        });

        let origins: Vec<_> = state
            .take_reveals()
            .fresh
            .iter()
            .map(|r| r.origin)
            .collect();
        assert_eq!(origins, [RevealOrigin::Script]);
    }

    #[test]
    fn an_attached_node_that_leaves_loses_only_its_own_undo_steps() {
        let (mut tree, ids) = rooted_tree(2);
        let removals = tree.removals(&[ids[1]]);
        tree.remove_child(BODY, ids[1]).unwrap();

        let state = settled(tree, &removals, |state| {
            typed(&mut state.history, ids[0], 0, "x");
            typed(&mut state.history, ids[1], 0, "y");
        });

        assert_eq!(depth(&state.history), 1);
        assert_eq!(state.history.undo_edit("x", 1..1).unwrap().0, ids[0]);
    }

    #[test]
    fn an_attached_node_that_leaves_drops_the_undo_steps_of_its_subtree() {
        let (mut tree, ids) = rooted_tree(1);
        let inner = tree.create_node("input").unwrap();
        tree.append_child(ids[0], inner).unwrap();
        let removals = tree.removals(&[ids[0]]);
        tree.remove_child(BODY, ids[0]).unwrap();

        let state = settled(tree, &removals, |state| {
            typed(&mut state.history, inner, 0, "x");
        });

        assert_eq!(depth(&state.history), 0);
    }

    #[test]
    fn a_detached_node_that_leaves_keeps_its_undo_steps() {
        let (mut tree, _) = rooted_tree(1);
        let loose = tree.create_node("input").unwrap();
        let removals = tree.removals(&[loose]);

        let state = settled(tree, &removals, |state| {
            typed(&mut state.history, loose, 0, "x");
        });

        assert_eq!(depth(&state.history), 1);
    }

    #[test]
    fn settle_applies_the_removals_then_resets_the_scroll_of_each_node() {
        let (tree, ids) = rooted_tree(2);
        let removals = tree.removals(&[ids[0], ids[1]]);
        let mut state = DocumentState::from_tree(tree);
        let view = RecordingView::default();

        settle(&mut state, &view, &removals);

        assert_eq!(*view.resets.borrow(), ids);
        assert!(state.focus.take_tab_dirty().contains(&ids[0]));
    }

    #[test]
    fn free_ids_forgets_the_nodes_in_the_view_and_in_the_state() {
        let mut state = DocumentState::default();
        let mut view = RecordingView::default();

        let callbacks = free_ids(&mut state, &mut view, &[3, 4]);

        assert_eq!(view.forgotten, [3, 4]);
        assert_eq!(callbacks, []);
    }

    #[test]
    fn free_ids_drops_the_queued_selection_events_and_the_schedule_of_the_freed_nodes() {
        let mut state = crate::tests::inputs_document();
        let mut view = RecordingView::default();
        state.set_text_control_value(3, "x");
        state.set_text_control_value(4, "y");

        free_ids(&mut state, &mut view, &[3]);
        state.set_text_control_value(3, "z");

        assert_eq!(
            state.take_selection_events(),
            [(4, "selectionchange"), (3, "selectionchange")]
        );
    }

    #[test]
    fn free_ids_releases_the_listeners_of_the_freed_nodes_and_returns_their_callbacks() {
        let mut state = DocumentState::default();
        let mut view = RecordingView::default();
        let target = |id| EventTargetId::Node(id);
        state.add_plain_listener(target(3), "click", 1);
        state.add_plain_listener(target(4), "click", 2);
        state.add_plain_listener(target(5), "click", 3);

        let mut callbacks = free_ids(&mut state, &mut view, &[3, 4]);
        callbacks.sort_unstable();

        assert_eq!(callbacks, [1, 2]);
        assert_eq!(state.listeners().listeners_for(target(3), "click"), []);
        assert_eq!(state.listeners().listeners_for(target(4), "click"), []);
        assert_eq!(state.listeners().listeners_for(target(5), "click").len(), 1);
    }

    #[test]
    fn free_ids_drops_the_undo_steps_of_a_freed_text_control() {
        let mut state = crate::tests::text_document(3, "", 0, 0);
        state.seed_text_control_value(4, "");
        crate::tests::type_into(&mut state, 3, "a");
        crate::tests::type_into(&mut state, 4, "b");

        free_ids(&mut state, &mut RecordingView::default(), &[4]);

        assert_eq!(crate::tests::undo(&mut state), Some(3));
        assert_eq!(crate::tests::undo(&mut state), None);
    }

    #[test]
    fn free_ids_drops_the_queued_focus_check_of_a_freed_node() {
        let mut state = DocumentState::default();
        let mut view = RecordingView::default();
        state.focus.mark_tab_dirty(3);

        free_ids(&mut state, &mut view, &[3]);

        assert!(state.focus.take_tab_dirty().is_empty());
    }

    #[test]
    fn a_clone_of_an_edited_input_publishes_its_text_as_untouched() {
        let mut state = crate::tests::html_document().0;
        let input = state.create_node("input").unwrap();
        state.seed_text_control_value(input, "ab");
        crate::tests::type_into(&mut state, input, "c");
        state.tree.set_user_validity(input, true);

        let copy = state.clone_node(input, false).unwrap();

        let tree = state.tree();
        let control = tree.control_state(copy).unwrap();
        assert_eq!(control.value(), "abc");
        assert!(!control.is_user_edit() && !control.has_user_validity());
        assert!(tree.control_state(input).unwrap().has_user_validity());
    }
}
