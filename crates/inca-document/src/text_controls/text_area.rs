// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations that keep the value of a `textarea` in step with its children, and the creation
//! of the text state of a text control.

use std::collections::HashSet;

use inca_node::input_text::LineBreaks;
use inca_node::{InsertArg, NodeId, NodeKind, Placement, VirtualNode};

use crate::{DocumentState, TextControlState};

/// The text that a `textarea` keeps once a tree call has taken children out of it.
pub(crate) struct Taken {
    /// The parents of the nodes that the call takes out of their place.
    parents: Vec<NodeId>,
    /// Each clean `textarea` with a text state among them, with the text of the children left.
    left: Vec<(NodeId, String)>,
}

impl DocumentState {
    /// The text state of the text control `node`, made on first use with the line breaks of the
    /// element. `None` for a node that is not in the tree, so that a destroyed node gets no state
    /// again.
    pub(super) fn text_state_mut(&mut self, node: NodeId) -> Option<&mut TextControlState> {
        let element = self.tree.get(node)?;
        let lines = element.text_control().unwrap_or(LineBreaks::Strip);
        self.changes += 1;
        Some(
            self.text_controls
                .entry(node)
                .or_insert_with(|| TextControlState::new(lines)),
        )
    }

    /// The parents of `nodes` as they are before a tree call takes the nodes out of their place,
    /// and for each clean `textarea` among them with a text state the text of the children that
    /// the call leaves. `nodes` are the nodes the call moves or removes.
    pub(crate) fn taking(&self, nodes: &[NodeId]) -> Taken {
        let taken: HashSet<NodeId> = nodes.iter().copied().collect();
        let mut parents = Vec::new();
        let mut left = Vec::new();
        for &id in nodes {
            let Some(parent) = self.tree.get(id).and_then(VirtualNode::parent) else {
                continue;
            };
            if parents.contains(&parent) {
                continue;
            }
            parents.push(parent);
            let clean = self.text_control(parent).is_some_and(|s| !s.dirty());
            let Some(area) = self.tree.get(parent).filter(|n| n.is_html("textarea")) else {
                continue;
            };
            if clean {
                let text = area
                    .children()
                    .iter()
                    .filter(|child| !taken.contains(child))
                    .filter_map(|&child| self.tree.get(child))
                    .filter(|child| child.kind() == NodeKind::Text)
                    .map(VirtualNode::data)
                    .collect();
                left.push((parent, text));
            }
        }
        Taken { parents, left }
    }

    /// Finishes a tree call that took the children of [`taking`](Self::taking) out of their
    /// place: the clean `textarea` they left holds the text of the children left, then the step
    /// that follows a change of children runs for the old parents and for `parents`.
    pub(crate) fn taken(&mut self, taken: &Taken, parents: &[NodeId]) {
        for (node, text) in &taken.left {
            self.set_clean_value(*node, text);
        }
        let touched: Vec<NodeId> = taken.parents.iter().chain(parents).copied().collect();
        self.sync_text_areas(&touched);
        self.mark_children_dirty(&touched);
    }

    /// Gives the copy `node` of a text control the text state `state` and publishes its value, as
    /// the copy of a control that no user edited.
    pub(crate) fn adopt_text_state(&mut self, node: NodeId, state: TextControlState) {
        self.text_controls.insert(node, state);
        self.publish_control_state(node, false);
    }

    /// The nodes that an insertion of `nodes` at `placement` of `target` can take out of their
    /// place.
    pub(crate) fn moved_by(
        &self,
        target: NodeId,
        placement: Placement,
        nodes: &[InsertArg],
    ) -> Vec<NodeId> {
        let mut moved: Vec<NodeId> = nodes
            .iter()
            .filter_map(|arg| match arg {
                InsertArg::Node(id) => Some(*id),
                InsertArg::Text(_) => None,
            })
            .collect();
        match placement {
            Placement::ReplaceWith => moved.push(target),
            Placement::ReplaceChildren => {
                if let Some(node) = self.tree.get(target) {
                    moved.extend_from_slice(node.children());
                }
            }
            _ => {}
        }
        moved
    }

    /// The step that follows a change of the character data of the text node `node`.
    pub(crate) fn sync_parent_text_area(&mut self, node: NodeId) {
        if let Some(parent) = self.tree.get(node).and_then(VirtualNode::parent) {
            self.sync_text_areas(&[parent]);
        }
    }

    /// The step that follows a change of children or of character data: each `touched` node that
    /// is an HTML `textarea` gets its text state when it has none, and a clean one takes the text
    /// of its children as its value.
    pub(crate) fn sync_text_areas(&mut self, touched: &[NodeId]) {
        for &node in touched {
            if !self.tree.get(node).is_some_and(|n| n.is_html("textarea")) {
                continue;
            }
            let text = self.tree.child_text_content(node).unwrap_or_default();
            if self.text_state_mut(node).is_none_or(|state| state.dirty()) {
                continue;
            }
            self.set_clean_value(node, &text);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::platform::force_macos;
    use std::ops::Range;

    use inca_node::form::is_placeholder_shown;
    use inca_node::{InsertArg, Placement};
    use rstest::rstest;

    use super::*;
    use crate::tests::{
        NODE_IN_TREE as AREA, RecordingView, append_text, lines_at, stateless_textarea_document,
        textarea_document, type_into,
    };
    use crate::{Direction, InputType};

    /// A clean `textarea` holding `text` as one child, selected from `selection.start` to
    /// `selection.end`, with the events of its set-up taken. Returns the child.
    fn area_holding(text: &str, selection: Range<usize>) -> (DocumentState, NodeId) {
        let mut document = textarea_document();
        let child = append_text(&mut document, AREA, text);
        document.edit_text_control(AREA, |state| state.select(selection.start, selection.end));
        document.take_selection_events();
        (document, child)
    }

    fn value(document: &DocumentState) -> &str {
        document.text_control(AREA).unwrap().value()
    }

    fn selection(document: &DocumentState) -> Range<usize> {
        document.text_control(AREA).unwrap().selection()
    }

    fn direction(document: &DocumentState) -> Direction {
        document.text_control(AREA).unwrap().stored_direction()
    }

    /// Selects `selection` backward and takes the events of the selection.
    fn select_backward(document: &mut DocumentState, selection: Range<usize>) {
        document.edit_text_control(AREA, |state| state.select(selection.end, selection.start));
        document.take_selection_events();
    }

    #[test]
    fn a_node_that_is_not_in_the_tree_gets_no_text_state() {
        let mut document = DocumentState::default();

        document.begin_text_control_focus(9999);

        assert!(document.text_control(9999).is_none());
    }

    #[test]
    fn a_first_child_text_gives_a_textarea_its_state_and_value() {
        let mut document = stateless_textarea_document();
        append_text(&mut document, AREA, "a\r\nb");

        assert_eq!(value(&document), "a\nb");
        assert!(!document.text_control(AREA).unwrap().dirty());
    }

    #[rstest]
    #[case::macos(true)]
    #[case::other(false)]
    fn a_first_child_text_sets_the_value_on_each_platform(#[case] macos: bool) {
        let _platform = force_macos(macos);
        let mut document = stateless_textarea_document();
        append_text(&mut document, AREA, "a");

        assert_eq!(value(&document), "a");
    }

    #[test]
    fn a_script_value_normalizes_line_breaks() {
        let mut document = textarea_document();
        document.set_text_control_value(AREA, "a\r\nb\rc");

        assert_eq!(value(&document), "a\nb\nc");
    }

    #[test]
    fn a_script_value_sets_the_dirty_flag() {
        let mut document = textarea_document();
        document.set_text_control_value(AREA, "a");

        assert!(document.text_control(AREA).unwrap().dirty());
    }

    #[test]
    fn appending_a_text_to_an_empty_textarea_ends_placeholder_shown() {
        let mut document = textarea_document();
        document.set_attribute(AREA, "placeholder", "p").unwrap();
        assert!(is_placeholder_shown(document.tree(), AREA));

        append_text(&mut document, AREA, "ab");

        assert!(!is_placeholder_shown(document.tree(), AREA));
    }

    #[rstest]
    #[case::shorter("xy", 1..2)]
    #[case::longer("hello!", 1..3)]
    fn a_new_child_text_clamps_a_backward_selection_without_an_event(
        #[case] data: &str,
        #[case] want: Range<usize>,
    ) {
        let (mut document, child) = area_holding("hello", 0..0);
        select_backward(&mut document, 1..3);
        document.set_data(child, data).unwrap();

        assert_eq!(
            (selection(&document), direction(&document)),
            (want, Direction::Backward)
        );
        assert_eq!(document.take_selection_events(), vec![]);
    }

    #[test]
    fn the_same_child_text_keeps_the_undo_steps_live() {
        let (mut document, child) = area_holding("hello", 5..5);
        let edit = lines_at("hel", 3..3)
            .insert("lo", InputType::InsertText)
            .unwrap();
        document
            .history
            .record(AREA, &edit, "", 3..3, Direction::None);
        document.set_data(child, "hello").unwrap();

        let (_, _, undo) = document.undo_edit().unwrap();

        assert_eq!(undo.range, 3..5);
    }

    #[test]
    fn a_new_child_text_turns_the_undo_steps_inert() {
        let (mut document, child) = area_holding("hello", 5..5);
        let edit = lines_at("hel", 3..3)
            .insert("lo", InputType::InsertText)
            .unwrap();
        document
            .history
            .record(AREA, &edit, "", 3..3, Direction::None);
        document.set_data(child, "other").unwrap();

        let (_, _, undo) = document.undo_edit().unwrap();

        assert_eq!(undo.range, 0..0);
    }

    #[test]
    fn a_dirty_textarea_keeps_its_value_when_its_children_change() {
        let (mut document, child) = area_holding("hello", 5..5);
        type_into(&mut document, AREA, "!");
        document.set_data(child, "other").unwrap();
        append_text(&mut document, AREA, "more");

        assert_eq!(value(&document), "hello!");
    }

    #[test]
    fn a_text_moved_out_of_a_textarea_empties_its_value() {
        let (mut document, child) = area_holding("hello", 0..0);
        select_backward(&mut document, 1..3);
        let div = document.create_node("div").unwrap();
        document
            .append_child(&RecordingView::default(), div, child)
            .unwrap();

        assert_eq!(
            (value(&document), direction(&document)),
            ("", Direction::Backward)
        );
        assert_eq!(document.take_selection_events(), vec![]);
    }

    #[test]
    fn a_destroyed_text_child_empties_the_value_of_a_textarea() {
        let (mut document, child) = area_holding("hello", 0..0);
        drop(document.destroy_node(&mut RecordingView::default(), child));

        assert_eq!(value(&document), "");
    }

    #[test]
    fn a_change_of_the_children_of_a_div_makes_no_text_state() {
        let mut document = DocumentState::default();
        let div = document.create_node("div").unwrap();
        append_text(&mut document, div, "x");

        assert!(document.text_control(div).is_none());
    }

    #[test]
    fn replacing_the_children_with_a_longer_text_ends_at_the_start() {
        let (mut document, _) = area_holding("hello", 1..3);
        document
            .insert_nodes(
                &RecordingView::default(),
                AREA,
                Placement::ReplaceChildren,
                &[InsertArg::Text("longer text".to_owned())],
            )
            .unwrap();

        assert_eq!(
            (value(&document), selection(&document)),
            ("longer text", 0..0)
        );
    }

    #[test]
    fn replacing_a_child_node_with_a_longer_text_ends_at_the_start() {
        let (mut document, child) = area_holding("hello", 1..3);
        let longer = document.create_node(inca_node::tree::TEXT_TAG).unwrap();
        document.set_data(longer, "longer text").unwrap();
        document
            .replace_child(&RecordingView::default(), AREA, longer, child)
            .unwrap();

        assert_eq!(
            (value(&document), selection(&document)),
            ("longer text", 0..0)
        );
    }

    #[test]
    fn replacing_a_child_with_its_text_node_ends_at_the_start() {
        let (mut document, child) = area_holding("hello", 1..3);
        document
            .insert_nodes(
                &RecordingView::default(),
                child,
                Placement::ReplaceWith,
                &[InsertArg::Text("longer text".to_owned())],
            )
            .unwrap();

        assert_eq!(
            (value(&document), selection(&document)),
            ("longer text", 0..0)
        );
    }

    #[test]
    fn appending_a_text_keeps_the_selection() {
        let (mut document, _) = area_holding("hello", 1..3);
        append_text(&mut document, AREA, " world");

        assert_eq!(
            (value(&document), selection(&document)),
            ("hello world", 1..3)
        );
    }

    #[test]
    fn replacing_the_second_of_two_children_clamps_to_the_first() {
        let mut document = textarea_document();
        append_text(&mut document, AREA, "he");
        let second = append_text(&mut document, AREA, "llo");
        document.edit_text_control(AREA, |state| state.select(1, 4));
        let longer = document.create_node(inca_node::tree::TEXT_TAG).unwrap();
        document.set_data(longer, "longer").unwrap();
        document
            .replace_child(&RecordingView::default(), AREA, longer, second)
            .unwrap();

        assert_eq!((value(&document), selection(&document)), ("helonger", 1..2));
    }

    #[test]
    fn moving_a_child_to_the_end_clamps_the_selection_as_its_removal_does() {
        let mut document = textarea_document();
        let first = append_text(&mut document, AREA, "he");
        append_text(&mut document, AREA, "llo");
        document.edit_text_control(AREA, |state| state.select(1, 5));
        document
            .append_child(&RecordingView::default(), AREA, first)
            .unwrap();

        assert_eq!((value(&document), selection(&document)), ("llohe", 1..3));
    }

    #[test]
    fn replacing_the_children_of_a_dirty_textarea_keeps_its_value_and_selection() {
        let (mut document, _) = area_holding("hello", 1..3);
        document.edit_text_control(AREA, TextControlState::mark_dirty);
        document
            .insert_nodes(
                &RecordingView::default(),
                AREA,
                Placement::ReplaceChildren,
                &[InsertArg::Text("longer text".to_owned())],
            )
            .unwrap();

        assert_eq!((value(&document), selection(&document)), ("hello", 1..3));
    }

    #[test]
    fn replacing_the_children_of_a_div_makes_no_text_state() {
        let mut document = DocumentState::default();
        let div = document.create_node("div").unwrap();
        append_text(&mut document, div, "x");
        document
            .insert_nodes(
                &RecordingView::default(),
                div,
                Placement::ReplaceChildren,
                &[InsertArg::Text("y".to_owned())],
            )
            .unwrap();

        assert!(document.text_control(div).is_none());
    }
}
