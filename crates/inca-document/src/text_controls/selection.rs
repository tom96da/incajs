// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document that move or set the selection of a text control, and the
//! `select` and `selectionchange` events they queue.

use std::collections::HashSet;
use std::ops::Range;

use inca_node::NodeId;

use crate::{Direction, DocumentState, Motion, TextControlState};

/// Where a change of a text control comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    /// An edit of the typed text.
    Edit,
    /// A write of the value by a script.
    Write,
    /// A key, a platform select request or the focus of a Tab.
    User,
    /// A press or a move of the mouse that drags a selection.
    Drag,
    /// A script that sets the selection range.
    Script,
    /// A script that replaces a range of the text.
    RangeText,
}

/// An event a change of a selection queues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectionEvent {
    Select,
    SelectionChange,
}

impl SelectionEvent {
    fn name(self) -> &'static str {
        match self {
            Self::Select => "select",
            Self::SelectionChange => "selectionchange",
        }
    }
}

/// The `select` and `selectionchange` events that wait to be fired, in the order they were
/// queued. A node has at most one `selectionchange` waiting.
#[derive(Debug, Default)]
pub(crate) struct SelectionEvents {
    scheduled: HashSet<NodeId>,
    queue: Vec<(NodeId, SelectionEvent)>,
}

impl SelectionEvents {
    /// Drops the events of the freed `node`.
    pub(crate) fn forget(&mut self, node: NodeId) {
        self.scheduled.remove(&node);
        self.queue.retain(|&(queued, _)| queued != node);
    }
}

/// What a change of a selection compares: the bytes, the UTF-16 offsets and the direction.
type Snapshot = (Range<usize>, (u32, u32), Direction);

impl DocumentState {
    /// Runs `f` on the text state of the text control `node`, created on first use, for a change
    /// that comes from `source`. A change that is no edit and leaves another selection closes the
    /// open step of the history, and every change of the selection queues its events. An edit or a
    /// write, and any change of the value, publishes the value to the tree, as a user edit when
    /// `source` is an edit.
    pub(super) fn changed(
        &mut self,
        node: NodeId,
        source: Source,
        macos: bool,
        f: impl FnOnce(&mut TextControlState),
    ) {
        self.changed_text(node, source, macos, |state| {
            f(state);
            false
        });
    }

    /// Runs `f` as [`changed`](Self::changed) does, where `f` returns whether it replaced the
    /// text. A value write and a range replacement that replaced the text close the open step and
    /// queue `selectionchange` also when the offsets stay. Returns what `f` returned.
    pub(super) fn changed_text(
        &mut self,
        node: NodeId,
        source: Source,
        macos: bool,
        f: impl FnOnce(&mut TextControlState) -> bool,
    ) -> bool {
        let snapshot = |state: &TextControlState| -> Snapshot {
            (
                state.selection(),
                state.selection_utf16(),
                state.direction(macos),
            )
        };
        let Some(state) = self.text_state_mut(node) else {
            return false;
        };
        let before = snapshot(state);
        let replaced = f(state);
        let after = snapshot(state);
        let moved = after != before;
        let text_replaced = replaced && matches!(source, Source::Write | Source::RangeText);
        if (moved || text_replaced) && source != Source::Edit {
            self.history.close();
        }
        let published = self.tree.control_value(node);
        let must_publish = matches!(source, Source::Edit | Source::Write)
            || self
                .text_controls
                .get(&node)
                .is_some_and(|state| state.value() != published);
        if must_publish {
            self.publish_control_state(node, source == Source::Edit);
        }
        if !moved && !text_replaced {
            return replaced;
        }
        let events = &mut self.selection_events;
        if source == Source::User && !after.0.is_empty() {
            events.queue.push((node, SelectionEvent::Select));
        }
        if events.scheduled.insert(node) {
            events.queue.push((node, SelectionEvent::SelectionChange));
        }
        if moved && matches!(source, Source::Script | Source::RangeText) {
            events.queue.push((node, SelectionEvent::Select));
        }
        replaced
    }

    /// Takes the events that wait to be fired, in the order they were queued, and lets
    /// each node schedule a `selectionchange` again.
    pub fn take_selection_events(&mut self) -> Vec<(NodeId, &'static str)> {
        self.selection_events.scheduled.clear();
        self.selection_events
            .queue
            .drain(..)
            .map(|(node, event)| (node, event.name()))
            .collect()
    }

    /// Moves the caret of the text control `node` by `motion`, and the selection end with it
    /// while `extend` holds. `macos` makes Shift+Home and Shift+End keep the far end.
    pub fn move_text_control_caret(
        &mut self,
        node: NodeId,
        motion: Motion,
        extend: bool,
        macos: bool,
    ) {
        self.changed(node, Source::User, macos, |state| {
            state.motion(motion, extend, macos);
        });
    }

    /// Selects from the byte `anchor` to the byte `focus` of the text control `node`. The caret
    /// sits at `focus`, so a `focus` before `anchor` selects backward.
    pub fn select_text_control_bytes(
        &mut self,
        node: NodeId,
        anchor: usize,
        focus: usize,
        macos: bool,
    ) {
        self.changed(node, Source::User, macos, |state| {
            state.select(anchor, focus);
        });
    }

    /// Selects the whole text of the text control `node`.
    pub fn select_all_text_control(&mut self, node: NodeId, macos: bool) {
        self.changed(node, Source::User, macos, TextControlState::select_all);
    }

    /// Puts the caret of the text control `node` at the byte `offset` for a press or a move of
    /// the mouse, and keeps the anchor while `extend` holds. `upstream` tells that the caret sits
    /// at the end of a soft row when `offset` ends one.
    pub fn place_text_control_caret(
        &mut self,
        node: NodeId,
        offset: usize,
        extend: bool,
        upstream: bool,
        macos: bool,
    ) {
        self.changed(node, Source::Drag, macos, |state| {
            state.place(offset, extend, upstream);
        });
    }

    /// Queues `select` for the text control `node` at the release of a drag, when the drag left a
    /// selection. Returns whether it queued the event.
    pub fn end_text_control_drag(&mut self, node: NodeId) -> bool {
        let selected = self
            .text_control(node)
            .is_some_and(|state| !state.selection().is_empty());
        if selected {
            self.selection_events
                .queue
                .push((node, SelectionEvent::Select));
        }
        selected
    }

    /// Whether `select` or `selectionchange` events wait to be fired.
    #[must_use]
    pub fn has_selection_events(&self) -> bool {
        !self.selection_events.queue.is_empty()
    }

    /// Sets the selection of the text control `node` to `start` to `end` in UTF-16 code units
    /// with `direction`, for a script.
    pub fn set_text_control_selection_range(
        &mut self,
        node: NodeId,
        start: u32,
        end: u32,
        direction: Direction,
        macos: bool,
    ) {
        self.changed(node, Source::Script, macos, |state| {
            state.set_selection_range(start, end, direction);
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::{text_document, type_into, undo};
    use rstest::rstest;

    const NODE: NodeId = 7;

    #[test]
    fn edits_do_not_close_the_open_step() {
        let mut document = text_document(NODE, "", 0, 0);
        type_into(&mut document, NODE, "a");
        type_into(&mut document, NODE, "b");

        undo(&mut document);

        assert_eq!(document.text_control(NODE).unwrap().value(), "");
    }

    #[test]
    fn a_user_selection_to_the_same_selection_keeps_the_open_step() {
        let mut document = text_document(NODE, "", 0, 0);
        type_into(&mut document, NODE, "a");
        document.select_text_control_bytes(NODE, 1, 1, false);
        type_into(&mut document, NODE, "b");

        undo(&mut document);

        assert_eq!(document.text_control(NODE).unwrap().value(), "");
    }

    #[test]
    fn a_user_selection_change_closes_the_open_step() {
        let mut document = text_document(NODE, "", 0, 0);
        type_into(&mut document, NODE, "a");
        document.select_text_control_bytes(NODE, 0, 0, false);
        document.select_text_control_bytes(NODE, 1, 1, false);
        type_into(&mut document, NODE, "b");

        undo(&mut document);

        assert_eq!(document.text_control(NODE).unwrap().value(), "a");
    }

    #[test]
    fn a_write_on_another_node_closes_the_open_step_with_the_offsets_kept() {
        let mut document = text_document(NODE, "", 0, 0);
        document.seed_text_control_value(NODE + 1, "abc");
        type_into(&mut document, NODE, "a");
        document.set_text_control_value(NODE + 1, "xyz", false);
        type_into(&mut document, NODE, "b");

        undo(&mut document);

        assert_eq!(document.text_control(NODE).unwrap().value(), "a");
    }

    const CHANGE: (NodeId, &str) = (NODE, "selectionchange");
    const SELECT: (NodeId, &str) = (NODE, "select");

    #[test]
    fn two_changes_schedule_one_selectionchange() {
        let mut document = text_document(NODE, "abc", 0, 0);
        document.select_text_control_bytes(NODE, 1, 1, false);
        document.select_text_control_bytes(NODE, 2, 2, false);

        assert_eq!(document.take_selection_events(), [CHANGE]);
    }

    #[test]
    fn an_unchanged_selection_schedules_nothing() {
        let mut document = text_document(NODE, "abc", 1, 2);
        document.select_text_control_bytes(NODE, 1, 2, false);

        assert_eq!(document.take_selection_events(), []);
    }

    #[test]
    fn an_edit_that_keeps_the_offsets_schedules_nothing() {
        let mut document = text_document(NODE, "abc", 1, 1);
        let edit = document
            .text_control(NODE)
            .unwrap()
            .delete(true, crate::Unit::Grapheme);
        document.apply_text_control_edit(NODE, &edit, None, false);

        assert_eq!(document.text_control(NODE).unwrap().value(), "ac");
        assert_eq!(document.take_selection_events(), []);
    }

    #[test]
    fn a_direction_change_alone_schedules_selectionchange() {
        let mut document = text_document(NODE, "abc", 0, 2);
        document.set_text_control_selection_range(NODE, 0, 2, Direction::Backward, false);

        assert_eq!(document.take_selection_events(), [CHANGE, SELECT]);
    }

    #[rstest]
    #[case::off_macos(false, vec![])]
    #[case::on_macos(true, vec![CHANGE, SELECT])]
    fn a_forward_collapsed_range_on_a_new_state_changes_the_direction_on_macos_only(
        #[case] macos: bool,
        #[case] want: Vec<(NodeId, &str)>,
    ) {
        let mut document = crate::tests::inputs_document();
        document.set_text_control_selection_range(NODE, 0, 0, Direction::Forward, macos);

        assert_eq!(document.take_selection_events(), want);
    }

    #[rstest]
    #[case::collapsed_range(1, 1, vec![CHANGE, SELECT])]
    #[case::extent(0, 2, vec![CHANGE, SELECT])]
    fn a_script_change_queues_select_after_selectionchange(
        #[case] start: u32,
        #[case] end: u32,
        #[case] want: Vec<(NodeId, &str)>,
    ) {
        let mut document = text_document(NODE, "abc", 0, 0);
        document.set_text_control_selection_range(NODE, start, end, Direction::Forward, false);

        assert_eq!(document.take_selection_events(), want);
    }

    #[test]
    fn a_script_range_that_changes_nothing_queues_nothing() {
        let mut document = text_document(NODE, "abc", 0, 0);
        document.set_text_control_selection_range(NODE, 0, 2, Direction::Forward, false);
        document.take_selection_events();
        document.set_text_control_selection_range(NODE, 0, 2, Direction::Forward, false);

        assert_eq!(document.take_selection_events(), []);
    }

    #[test]
    fn two_script_changes_queue_two_selects_and_one_selectionchange() {
        let mut document = text_document(NODE, "abc", 0, 0);
        document.set_text_control_selection_range(NODE, 0, 2, Direction::Forward, false);
        document.set_text_control_selection_range(NODE, 1, 2, Direction::Forward, false);

        assert_eq!(document.take_selection_events(), [CHANGE, SELECT, SELECT]);
    }

    #[rstest]
    #[case::non_empty(0, 2, vec![SELECT, CHANGE])]
    #[case::collapsed(1, 1, vec![CHANGE])]
    fn a_user_change_queues_select_before_selectionchange_for_a_non_empty_result(
        #[case] start: usize,
        #[case] end: usize,
        #[case] want: Vec<(NodeId, &str)>,
    ) {
        let mut document = text_document(NODE, "abc", 3, 3);
        document.select_text_control_bytes(NODE, start, end, false);

        assert_eq!(document.take_selection_events(), want);
    }

    #[test]
    fn a_focus_before_the_anchor_selects_backward() {
        let mut document = text_document(NODE, "abc", 0, 0);
        document.select_text_control_bytes(NODE, 3, 1, false);

        let state = document.text_control(NODE).unwrap();
        assert_eq!((state.anchor(), state.caret()), (3, 1));
    }

    #[test]
    fn extending_the_caret_by_a_key_queues_select_before_selectionchange() {
        let mut document = text_document(NODE, "abc", 0, 0);
        document.move_text_control_caret(NODE, Motion::End, true, false);

        assert_eq!(document.take_selection_events(), [SELECT, CHANGE]);
    }

    #[test]
    fn moving_the_caret_by_a_key_queues_selectionchange_only() {
        let mut document = text_document(NODE, "abc", 0, 0);
        document.move_text_control_caret(NODE, Motion::End, false, false);

        assert_eq!(document.take_selection_events(), [CHANGE]);
    }

    #[test]
    fn selecting_all_queues_select_before_selectionchange() {
        let mut document = text_document(NODE, "abc", 1, 1);
        document.select_all_text_control(NODE, false);

        assert_eq!(document.take_selection_events(), [SELECT, CHANGE]);
    }

    #[test]
    fn a_drag_queues_selectionchange_only() {
        let mut document = text_document(NODE, "abc", 0, 0);
        document.place_text_control_caret(NODE, 2, true, false, false);

        assert_eq!(document.take_selection_events(), [CHANGE]);
    }

    #[test]
    fn the_release_of_a_drag_that_left_a_selection_queues_select() {
        let mut document = text_document(NODE, "abc", 0, 0);
        document.place_text_control_caret(NODE, 2, true, false, false);
        document.take_selection_events();

        assert!(document.end_text_control_drag(NODE));

        assert_eq!(document.take_selection_events(), [SELECT]);
    }

    #[test]
    fn the_release_of_a_drag_that_left_a_caret_queues_nothing() {
        let mut document = text_document(NODE, "abc", 0, 0);
        document.place_text_control_caret(NODE, 2, false, false, false);
        document.take_selection_events();

        assert!(!document.end_text_control_drag(NODE));

        assert_eq!(document.take_selection_events(), []);
    }

    #[test]
    fn an_edit_a_write_and_an_undo_queue_no_select() {
        let mut document = text_document(NODE, "", 0, 0);
        type_into(&mut document, NODE, "a");
        assert_eq!(document.take_selection_events(), [CHANGE]);

        document.set_text_control_value(NODE, "xyz", false);
        assert_eq!(document.take_selection_events(), [CHANGE]);

        undo(&mut document);
        assert_eq!(document.take_selection_events(), [CHANGE]);
    }

    #[test]
    fn taking_the_events_empties_the_queue() {
        let mut document = text_document(NODE, "abc", 0, 0);
        document.select_text_control_bytes(NODE, 1, 1, false);
        document.take_selection_events();

        assert_eq!(document.take_selection_events(), []);
    }

    #[test]
    fn a_change_after_taking_the_events_schedules_again() {
        let mut document = text_document(NODE, "abc", 0, 0);
        document.select_text_control_bytes(NODE, 1, 1, false);
        document.take_selection_events();

        document.select_text_control_bytes(NODE, 2, 2, false);

        assert_eq!(document.take_selection_events(), [CHANGE]);
    }
}
