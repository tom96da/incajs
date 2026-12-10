// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The undo history of the text controls of a document, as steps over byte ranges of a value.

use std::collections::VecDeque;
use std::ops::Range;

use inca_node::NodeId;

use super::payload::{Edit, InputType};
use super::selection::Direction;

/// The most steps the undo stack holds.
const MAX_STEPS: usize = 1000;

/// The identity of a step. A step keeps it while it moves between the undo and the redo stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepId(u64);

/// What undo and redo do to the value and the selection of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Effect {
    /// Undo and redo replace the text of the step.
    Live,
    /// Undo and redo change neither the value nor the selection.
    Inert,
    /// Undo keeps the value and collapses the selection to `0..0`. Only on the undo stack.
    InertUndo,
}

/// The kind of edit that joins an open step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Class {
    Typing,
    Composition,
    Backspace,
    Delete,
}

impl Class {
    /// The class of `edit`, `None` for an edit that is a step of its own.
    fn of(edit: &Edit) -> Option<Self> {
        match edit.input_type {
            InputType::InsertText if edit.range.is_empty() => Some(Self::Typing),
            InputType::InsertCompositionText => Some(Self::Composition),
            InputType::DeleteContentBackward => Some(Self::Backspace),
            InputType::DeleteContentForward => Some(Self::Delete),
            _ => None,
        }
    }
}

/// One undoable change of the value of the text control `node`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Step {
    id: StepId,
    node: NodeId,
    /// Where the changed region starts.
    start: usize,
    removed: String,
    inserted: String,
    /// The selection and its direction before the first edit of the step.
    before: Range<usize>,
    direction: Direction,
    /// The length of the value that a write put in front of the step, 0 without one.
    base: usize,
    effect: Effect,
}

/// The undo and redo stacks of a document, over all its text controls.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct History {
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    /// The node and class of the step that the next edit may join.
    open: Option<(NodeId, Class)>,
    next: u64,
}

/// `range` cut to `value`, each end on a char boundary at or below it.
fn cut(value: &str, range: Range<usize>) -> Range<usize> {
    value.floor_char_boundary(range.start)..value.floor_char_boundary(range.end)
}

/// The edit of `input_type` that changes no text and leaves `selection`.
pub(crate) fn unchanged(input_type: InputType, selection: Range<usize>) -> Edit {
    Edit {
        input_type,
        range: selection.start..selection.start,
        text: String::new(),
        selection,
        composition: None,
        data: None,
        before_input_type: input_type,
    }
}

impl History {
    /// The node of the step that undo takes next.
    pub(crate) fn undo_node(&self) -> Option<NodeId> {
        self.undo.back().map(|step| step.node)
    }

    /// The node of the step that redo takes next.
    pub(crate) fn redo_node(&self) -> Option<NodeId> {
        self.redo.last().map(|step| step.node)
    }

    /// Records `edit` of the text control `node`. `removed` is the text of the range of `edit`,
    /// `before` the selection and `direction` its direction before it. An edit joins the open
    /// step when both are of one class on one node and the edit touches the region of the step.
    pub(crate) fn record(
        &mut self,
        node: NodeId,
        edit: &Edit,
        removed: &str,
        before: Range<usize>,
        direction: Direction,
    ) {
        let class = Class::of(edit);
        let joined = class.is_some_and(|class| self.open == Some((node, class)))
            && self.undo.back_mut().is_some_and(|step| {
                let touches = edit.range.end >= step.start
                    && edit.range.start <= step.start + step.inserted.len();
                if touches {
                    Self::merge(step, edit, removed);
                }
                touches
            });
        if !joined {
            let id = StepId(self.next);
            self.next += 1;
            self.undo.push_back(Step {
                id,
                node,
                start: edit.range.start,
                removed: removed.to_owned(),
                inserted: edit.text.clone(),
                before,
                direction,
                base: 0,
                effect: Effect::Live,
            });
            if self.undo.len() > MAX_STEPS {
                self.undo.pop_front();
            }
        }
        self.redo.clear();
        let ends_composition = class == Some(Class::Composition) && edit.composition.is_none();
        self.open = class
            .filter(|_| !ends_composition)
            .map(|class| (node, class));
    }

    /// Grows the region of `step` over the range of `edit` and replays `edit` into its inserted
    /// text.
    fn merge(step: &mut Step, edit: &Edit, removed: &str) {
        let end = step.start + step.inserted.len();
        let (low, high) = (edit.range.start, edit.range.end);
        let from = low.saturating_sub(step.start).min(step.inserted.len());
        let to = high.saturating_sub(step.start).min(step.inserted.len());
        if low < step.start {
            step.removed.insert_str(0, &removed[..step.start - low]);
            step.start = low;
        }
        if high > end {
            step.removed.push_str(&removed[end - low..]);
        }
        step.inserted.replace_range(from..to, &edit.text);
    }

    /// The edit that undoes the top undo step, given the `value` and `selection` of its node.
    /// The range and the selection are cut to `value`.
    pub(crate) fn undo_edit(
        &self,
        value: &str,
        selection: Range<usize>,
    ) -> Option<(NodeId, StepId, Edit)> {
        let step = self.undo.back()?;
        let edit = match step.effect {
            Effect::Live => {
                let range = cut(value, step.start..step.start + step.inserted.len());
                let mut after = value.to_owned();
                after.replace_range(range.clone(), &step.removed);
                let selection = if step.base > 0 && after.len() == step.base {
                    0..0
                } else {
                    cut(&after, step.before.clone())
                };
                Edit {
                    input_type: InputType::HistoryUndo,
                    range,
                    text: step.removed.clone(),
                    selection,
                    composition: None,
                    data: None,
                    before_input_type: InputType::HistoryUndo,
                }
            }
            Effect::Inert => unchanged(InputType::HistoryUndo, selection),
            Effect::InertUndo => unchanged(InputType::HistoryUndo, 0..0),
        };
        Some((step.node, step.id, edit))
    }

    /// The edit that redoes the top redo step, given the `value` and `selection` of its node.
    /// The range is cut to `value`.
    pub(crate) fn redo_edit(
        &self,
        value: &str,
        selection: Range<usize>,
    ) -> Option<(NodeId, StepId, Edit)> {
        let step = self.redo.last()?;
        let edit = if step.effect == Effect::Live {
            let range = cut(value, step.start..step.start + step.removed.len());
            let caret = range.start + step.inserted.len();
            Edit {
                input_type: InputType::HistoryRedo,
                range,
                text: step.inserted.clone(),
                selection: caret..caret,
                composition: None,
                data: None,
                before_input_type: InputType::HistoryRedo,
            }
        } else {
            unchanged(InputType::HistoryRedo, selection)
        };
        Some((step.node, step.id, edit))
    }

    /// Moves the top undo step to the redo stack when it has the id `id`, and closes the open
    /// step. Returns the direction of the step and its effect before the move.
    pub(crate) fn took_undo(&mut self, id: StepId) -> Option<(Direction, Effect)> {
        if self.undo.back()?.id != id {
            return None;
        }
        let mut step = self.undo.pop_back()?;
        let taken = (step.direction, step.effect);
        if step.effect == Effect::InertUndo {
            step.effect = Effect::Inert;
        }
        self.redo.push(step);
        self.open = None;
        Some(taken)
    }

    /// Moves the top redo step to the undo stack when it has the id `id`. Returns its effect.
    pub(crate) fn took_redo(&mut self, id: StepId) -> Option<Effect> {
        if self.redo.last()?.id != id {
            return None;
        }
        let step = self.redo.pop()?;
        let effect = step.effect;
        self.undo.push_back(step);
        Some(effect)
    }

    /// Closes the open step, so the next edit starts a step of its own.
    pub(crate) fn close(&mut self) {
        self.open = None;
    }

    /// Drops the steps of the text control `node`.
    pub(crate) fn forget(&mut self, node: NodeId) {
        self.undo.retain(|step| step.node != node);
        self.redo.retain(|step| step.node != node);
        self.close_for(node);
    }

    /// Closes the open step when it is a step of `node`.
    fn close_for(&mut self, node: NodeId) {
        if self.open.is_some_and(|(open, _)| open == node) {
            self.open = None;
        }
    }
}

impl History {
    /// Keeps the steps of `node` across a write of its value from `old` to `value`. Its undo
    /// steps turn inert. With an empty `old` its redo steps shift onto a segment that begins at
    /// the end of `value`, else they turn inert.
    pub(crate) fn rewritten(&mut self, node: NodeId, old: &str, value: &str) {
        for step in self.undo.iter_mut().filter(|step| step.node == node) {
            step.effect = Effect::InertUndo;
        }
        for step in self.redo.iter_mut().filter(|step| step.node == node) {
            if old.is_empty() {
                if step.effect == Effect::Live {
                    step.base = value.len();
                    step.start += step.base;
                    step.before = step.before.start + step.base..step.before.end + step.base;
                }
            } else {
                step.effect = Effect::Inert;
            }
        }
        self.close_for(node);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::history::*;
    use rstest::rstest;

    /// Records a deletion of `removed` at `at`.
    fn deleted(history: &mut History, input_type: InputType, at: usize, removed: &str) {
        let edit = edit(input_type, at..at + removed.len(), "");
        let before = at + removed.len()..at + removed.len();
        history.record(A, &edit, removed, before, Direction::None);
    }

    /// Records `text` over `removed` at `at` as a paste.
    fn pasted(history: &mut History, at: usize, removed: &str, text: &str) {
        let edit = edit(InputType::InsertFromPaste, at..at + removed.len(), text);
        history.record(A, &edit, removed, at..at, Direction::None);
    }

    /// Records a composition update that puts `text` over `range`, marked while `composing`.
    fn composed(
        history: &mut History,
        range: Range<usize>,
        removed: &str,
        text: &str,
        composing: bool,
    ) {
        let mut edit = edit(InputType::InsertCompositionText, range.clone(), text);
        edit.composition = composing.then_some(range.start..range.start + text.len());
        history.record(A, &edit, removed, range.start..range.start, Direction::None);
    }

    /// The range of the undo edit over a value long enough to hold every step.
    fn undo_range(history: &History) -> Range<usize> {
        history.undo_edit(&"x".repeat(3000), 0..0).unwrap().2.range
    }

    #[test]
    fn consecutive_typing_joins_one_step_whatever_it_types() {
        let mut history = History::default();
        for (at, text) in ["a", " ", "b"].into_iter().enumerate() {
            typed(&mut history, A, at, text);
        }

        let (node, _, edit) = history.undo_edit("a b", 3..3).unwrap();
        assert_eq!((node, edit.range, edit.text.as_str()), (A, 0..3, ""));
        assert_eq!(depth(&history), 1);
    }

    #[test]
    fn undoing_joined_backspaces_restores_the_text_in_order() {
        let mut history = History::default();
        deleted(&mut history, InputType::DeleteContentBackward, 3, "d");
        deleted(&mut history, InputType::DeleteContentBackward, 2, "c");

        let (_, _, edit) = history.undo_edit("ab", 2..2).unwrap();
        assert_eq!((edit.range, edit.text.as_str()), (2..2, "cd"));
        assert_eq!(edit.selection, 4..4);
        assert_eq!(depth(&history), 1);
    }

    #[test]
    fn undoing_joined_deletes_restores_the_text_in_order() {
        let mut history = History::default();
        deleted(&mut history, InputType::DeleteContentForward, 1, "b");
        deleted(&mut history, InputType::DeleteContentForward, 1, "c");

        let (_, _, edit) = history.undo_edit("ad", 1..1).unwrap();
        assert_eq!((edit.range, edit.text.as_str()), (1..1, "bc"));
        assert_eq!(depth(&history), 1);
    }

    #[test]
    fn composition_updates_join_one_step() {
        let mut history = History::default();
        composed(&mut history, 2..2, "", "k", true);
        composed(&mut history, 2..3, "k", "か", true);

        assert_eq!(undo_range(&history), 2..5);
        assert_eq!(depth(&history), 1);
    }

    #[test]
    fn the_edit_that_ends_a_composition_closes_the_step() {
        let mut history = History::default();
        composed(&mut history, 2..2, "", "か", true);
        composed(&mut history, 2..5, "か", "か", false);
        composed(&mut history, 5..5, "", "か", true);

        assert_eq!(undo_range(&history), 5..8);
        assert_eq!(depth(&history), 2);
    }

    #[rstest]
    #[case::paste(InputType::InsertFromPaste, 0..0)]
    #[case::cut(InputType::DeleteByCut, 0..1)]
    #[case::word_delete(InputType::DeleteWordBackward, 0..1)]
    #[case::typing_over_a_selection(InputType::InsertText, 0..1)]
    fn some_edits_are_steps_of_their_own(
        #[case] input_type: InputType,
        #[case] range: Range<usize>,
    ) {
        let mut history = History::default();
        let removed = "x".repeat(range.len());
        for _ in 0..2 {
            let edit = edit(input_type, range.clone(), "x");
            history.record(A, &edit, &removed, 0..0, Direction::None);
        }

        assert_eq!(depth(&history), 2);
    }

    #[test]
    fn typing_then_backspace_are_two_steps() {
        let mut history = History::default();
        typed(&mut history, A, 0, "a");
        deleted(&mut history, InputType::DeleteContentBackward, 0, "a");

        assert_eq!(depth(&history), 2);
    }

    #[test]
    fn typing_in_another_node_is_a_step_of_its_own() {
        let mut history = History::default();
        typed(&mut history, A, 0, "a");
        typed(&mut history, B, 0, "b");
        typed(&mut history, A, 1, "c");

        assert_eq!(depth(&history), 3);
    }

    #[rstest]
    #[case::before_the_region(3, 0)]
    #[case::after_the_region(0, 5)]
    fn an_edit_outside_the_region_opens_a_new_step(#[case] first: usize, #[case] second: usize) {
        let mut history = History::default();
        typed(&mut history, A, first, "a");
        typed(&mut history, A, second, "b");

        assert_eq!(depth(&history), 2);
    }

    #[test]
    fn closing_makes_the_next_typing_a_new_step() {
        let mut history = History::default();
        typed(&mut history, A, 0, "a");
        history.close();
        typed(&mut history, A, 1, "b");

        assert_eq!(depth(&history), 2);
    }

    #[test]
    fn a_new_step_clears_the_redo_stack() {
        let mut history = History::default();
        typed(&mut history, A, 0, "a");
        took_undo(&mut history);
        assert!(history.redo_edit("", 0..0).is_some());
        typed(&mut history, A, 0, "b");

        assert!(history.redo_edit("", 0..0).is_none());
    }

    #[test]
    fn the_undo_stack_drops_its_oldest_step_past_the_maximum() {
        let mut history = History::default();
        for at in 0..=MAX_STEPS {
            pasted(&mut history, at, "", "p");
        }

        assert_eq!(depth(&history), MAX_STEPS);
        for _ in 1..MAX_STEPS {
            took_undo(&mut history);
        }
        assert_eq!(undo_range(&history), 1..2);
    }

    #[test]
    fn the_undo_stack_holds_a_thousand_steps() {
        assert_eq!(MAX_STEPS, 1000);
    }

    #[rstest]
    #[case::nothing_replaced("", 4, "abcd", 4..4, "", 4..4)]
    #[case::a_selection_replaced("bc", 1, "ad", 1..1, "bc", 1..3)]
    fn a_commit_that_inserts_nothing_keeps_its_step(
        #[case] replaced: &str,
        #[case] at: usize,
        #[case] value: &str,
        #[case] range: Range<usize>,
        #[case] text: &str,
        #[case] redone: Range<usize>,
    ) {
        let mut history = History::default();
        composed(&mut history, at..at + replaced.len(), replaced, "x", true);
        composed(&mut history, at..at + 1, "x", "", false);

        let (_, id, undo) = history.undo_edit(value, 0..0).unwrap();
        assert_eq!((undo.range, undo.text.as_str()), (range, text));
        history.took_undo(id);
        let (_, _, redo) = history.redo_edit("abcd", 0..0).unwrap();
        assert_eq!((redo.range, redo.text.as_str()), (redone, ""));
    }

    #[test]
    fn undo_gives_the_range_the_removed_text_and_the_selection_before() {
        let mut history = History::default();
        let edit = edit(InputType::InsertFromPaste, 1..3, "xy");
        history.record(B, &edit, "bc", 1..3, Direction::Backward);

        let (node, _, undo) = history.undo_edit("axyd", 3..3).unwrap();
        assert_eq!(node, B);
        assert_eq!(undo.input_type, InputType::HistoryUndo);
        assert_eq!((undo.range, undo.text.as_str()), (1..3, "bc"));
        assert_eq!(undo.selection, 1..3);
        assert_eq!((undo.composition, undo.data), (None, None));
    }

    #[test]
    fn redo_gives_the_range_the_inserted_text_and_a_caret_after_it() {
        let mut history = History::default();
        pasted(&mut history, 1, "bc", "xy");
        took_undo(&mut history);

        let (node, _, redo) = history.redo_edit("abcd", 0..0).unwrap();
        assert_eq!(node, A);
        assert_eq!(redo.input_type, InputType::HistoryRedo);
        assert_eq!((redo.range, redo.text.as_str()), (1..3, "xy"));
        assert_eq!(redo.selection, 3..3);
        assert_eq!((redo.composition, redo.data), (None, None));
    }

    #[test]
    fn an_empty_history_has_nothing_to_undo_or_redo() {
        let history = History::default();

        assert!(history.undo_edit("", 0..0).is_none());
        assert!(history.redo_edit("", 0..0).is_none());
    }

    #[test]
    fn taking_an_undo_step_gives_its_direction() {
        let mut history = History::default();
        let cut = edit(InputType::DeleteByCut, 1..3, "");
        history.record(A, &cut, "bc", 1..3, Direction::Backward);
        assert_eq!(took_undo(&mut history).0, Direction::Backward);
    }

    #[test]
    fn a_step_stays_live_through_an_undo_and_a_redo() {
        let mut history = History::default();
        pasted(&mut history, 1, "bc", "");
        assert_eq!(took_undo(&mut history).1, Effect::Live);
        let (_, id, _) = history.redo_edit("abc", 0..0).unwrap();
        assert_eq!(history.took_redo(id), Some(Effect::Live));
        assert_eq!(depth(&history), 1);
    }

    #[test]
    fn taking_an_undo_step_closes_the_open_step() {
        let mut history = History::default();
        pasted(&mut history, 0, "", "p");
        typed(&mut history, A, 1, "a");
        took_undo(&mut history);
        typed(&mut history, A, 1, "b");

        assert_eq!(undo_range(&history), 1..2);
        assert_eq!(depth(&history), 2);
    }

    #[test]
    fn taking_a_step_that_is_not_the_next_one_changes_nothing() {
        let mut history = History::default();
        pasted(&mut history, 0, "", "p");
        typed(&mut history, B, 9, "z");
        took_undo(&mut history);

        for mut history in [history, History::default()] {
            let before = history.clone();
            assert_eq!(history.took_undo(StepId(99)), None);
            assert_eq!(history.took_redo(StepId(99)), None);
            assert_eq!(history, before);
        }
    }

    #[rstest]
    #[case::redo_past_the_value("bc", "", 1..3, "a", 1..1, 1)]
    #[case::redo_inside_a_char("xy", "", 0..2, "zé", 0..1, 0)]
    #[case::redo_caret_after_the_inserted_text("xy", "ab", 2..4, "k", 1..1, 3)]
    fn redo_cuts_its_range_to_the_value(
        #[case] removed: &str,
        #[case] inserted: &str,
        #[case] range: Range<usize>,
        #[case] value: &str,
        #[case] want: Range<usize>,
        #[case] caret: usize,
    ) {
        let mut history = History::default();
        let edit = edit(InputType::InsertFromPaste, range.clone(), inserted);
        history.record(A, &edit, removed, 0..0, Direction::None);
        took_undo(&mut history);

        let (_, _, redo) = history.redo_edit(value, 0..0).unwrap();
        assert_eq!((redo.range, redo.selection), (want, caret..caret));
    }

    #[rstest]
    #[case::range_past_the_value("a", 1..3, 1..1, 1..3)]
    #[case::selection_past_the_value("a", 5..7, 1..1, 3..3)]
    fn undo_cuts_its_range_and_selection_to_the_value(
        #[case] value: &str,
        #[case] before: Range<usize>,
        #[case] range: Range<usize>,
        #[case] selection: Range<usize>,
    ) {
        let mut history = History::default();
        let edit = edit(InputType::InsertFromPaste, 1..3, "xy");
        history.record(A, &edit, "bc", before, Direction::None);

        let (_, _, undo) = history.undo_edit(value, 0..0).unwrap();
        assert_eq!((undo.range, undo.selection), (range, selection));
    }

    #[test]
    fn undo_cuts_its_selection_inside_a_char_down_to_its_start() {
        let mut history = History::default();
        let paste = edit(InputType::InsertFromPaste, 0..1, "q");
        history.record(A, &paste, "zé", 2..2, Direction::None);

        let (_, _, undo) = history.undo_edit("q", 0..0).unwrap();
        assert_eq!((undo.range, undo.selection), (0..1, 1..1));
    }

    #[test]
    fn forgetting_a_node_loses_only_its_own_steps() {
        let mut history = History::default();
        pasted(&mut history, 0, "", "p");
        typed(&mut history, B, 0, "b");
        pasted(&mut history, 1, "", "q");
        typed(&mut history, B, 2, "c");
        took_undo(&mut history);

        history.forget(B);

        assert_eq!(depth(&history), 2);
        assert!(history.redo_edit("", 0..0).is_none());
        assert_eq!(history.undo_edit("", 0..0).unwrap().0, A);
    }

    #[test]
    fn forgetting_the_node_of_the_open_step_closes_it() {
        let mut history = History::default();
        pasted(&mut history, 0, "", "p");
        typed(&mut history, B, 1, "b");
        history.forget(B);
        typed(&mut history, B, 1, "c");

        assert_eq!(history.undo_edit("p", 0..0).unwrap().0, B);
        assert_eq!(depth(&history), 2);
    }

    /// A step of `A` on the undo stack, a step of `A` on the redo stack and a step of `B`.
    fn history_around_a_write() -> History {
        let mut history = History::default();
        typed(&mut history, B, 0, "b");
        typed(&mut history, A, 0, "x");
        history.close();
        typed(&mut history, A, 1, "y");
        took_undo(&mut history);
        history
    }

    #[test]
    fn a_write_over_an_empty_text_shifts_the_redo_steps_of_its_node_only() {
        let mut history = history_around_a_write();
        history.rewritten(A, "", "qrst");

        let (_, _, redo) = history.redo_edit("qrstx", 5..5).unwrap();
        assert_eq!((redo.range, redo.text.as_str()), (5..5, "y"));
        assert_eq!(redo.selection, 6..6);
        let (_, id, undo) = history.undo_edit("qrstx", 5..5).unwrap();
        assert_changes_nothing(&undo, 0..0);
        history.took_undo(id);
        let (node, _, undo) = history.undo_edit("b", 1..1).unwrap();
        assert_eq!((node, undo.range, undo.selection), (B, 0..1, 0..0));
    }

    #[test]
    fn a_write_closes_the_open_step_of_its_node() {
        let mut history = History::default();
        typed(&mut history, A, 0, "a");
        history.rewritten(A, "a", "q");
        typed(&mut history, A, 1, "b");

        assert_eq!(depth(&history), 2);
    }

    #[rstest]
    #[case::unshifted(&[("x", "wxyz")], "wxyz")]
    #[case::shifted(&[("", "qrst"), ("qrstx", "mn")], "mn")]
    fn a_write_over_a_text_turns_the_redo_steps_of_its_node_inert(
        #[case] writes: &[(&str, &str)],
        #[case] value: &str,
    ) {
        let mut history = history_around_a_write();
        for (old, new) in writes {
            history.rewritten(A, old, new);
        }

        let (_, _, redo) = history.redo_edit(value, 2..2).unwrap();
        assert_changes_nothing(&redo, 2..2);
    }

    #[test]
    fn undoing_an_inert_undo_step_leaves_an_inert_step_on_redo() {
        let mut history = history_around_a_write();
        history.rewritten(A, "x", "wxyz");
        assert_eq!(
            took_undo(&mut history),
            (Direction::None, Effect::InertUndo)
        );

        let (_, _, redo) = history.redo_edit("wxyz", 3..3).unwrap();
        assert_changes_nothing(&redo, 3..3);
    }

    #[test]
    fn undoing_an_inert_step_changes_nothing_but_the_stack() {
        let mut history = history_around_a_write();
        history.rewritten(A, "x", "wxyz");
        let (_, id, _) = history.redo_edit("wxyz", 0..0).unwrap();
        history.took_redo(id);

        let (_, _, undo) = history.undo_edit("wxyz", 2..3).unwrap();
        assert_changes_nothing(&undo, 2..3);
    }

    #[test]
    fn undoing_a_shifted_step_restores_its_shifted_selection_before() {
        let mut history = History::default();
        typed(&mut history, A, 0, "x");
        history.close();
        typed(&mut history, A, 1, "y");
        took_undo(&mut history);
        took_undo(&mut history);
        history.rewritten(A, "", "qrst");
        for _ in 0..2 {
            let (_, id, _) = history.redo_edit("qrst", 0..0).unwrap();
            history.took_redo(id);
        }

        let (_, id, undo) = history.undo_edit("qrstxy", 6..6).unwrap();
        assert_eq!((undo.range, undo.selection), (5..6, 5..5));
        history.took_undo(id);
        let (_, _, undo) = history.undo_edit("qrstx", 5..5).unwrap();
        assert_eq!((undo.range, undo.selection), (4..5, 0..0));
    }
}
