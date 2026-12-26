// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document on the text states of its text controls.

use inca_node::form::{ValueMode, input_kind};
use inca_node::{AttributeValue, NodeId};

use crate::text::StepId;
use crate::{
    Direction, DocumentState, Edit, InputType, RangeError, SelectionMode, TextControlState, Words,
};

mod history;
mod limit;
mod mask;
mod sanitize;
mod selection;
mod step;
mod text_area;
mod validity;
pub(crate) use mask::is_password_input;
pub use mask::{masked_offset, masked_offsets, password_mask};
pub(crate) use selection::SelectionEvents;
use selection::Source;

/// Why a write of the value of an `input` is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueModeError {
    /// A file `input` takes only an empty text.
    Filename,
}

impl DocumentState {
    /// The text state of the text control `node`, `None` before its first use.
    #[must_use]
    pub fn text_control(&self, node: NodeId) -> Option<&TextControlState> {
        self.text_controls.get(&node)
    }

    /// The value of the text control `node` as a script reads it: its text after the value
    /// sanitization of its type, so a Number or date `input` that holds text that is no number
    /// reads empty, and a Range `input` that has no text reads its default.
    #[must_use]
    pub fn text_control_value(&self, node: NodeId) -> String {
        let text = self.text_control(node).map_or("", TextControlState::value);
        self.sanitized_value(node, text)
    }

    /// Sets the typed text of the text control `node` to what the sanitization of its type makes of
    /// `value`, for a script write, creating its text state on first use and setting its dirty
    /// flag. The undo history of `node` follows the new text.
    pub fn set_text_control_value(&mut self, node: NodeId, value: &str) {
        self.write_value(node, value, Source::Write, TextControlState::mark_dirty);
    }

    /// Writes the sanitized `value` as a change from `source`, with the state marked by `mark`.
    /// The undo history of `node` follows the new text.
    fn write_value(
        &mut self,
        node: NodeId,
        value: &str,
        source: Source,
        mark: fn(&mut TextControlState),
    ) {
        let old = self
            .text_control(node)
            .map(|state| state.value().to_owned());
        let value = self.sanitized_value(node, value);
        let replaced = self.changed_text(node, source, |state| {
            mark(state);
            state.set_value(&value)
        });
        if replaced && let Some(state) = self.text_controls.get(&node) {
            self.history
                .rewritten(node, &old.unwrap_or_default(), state.value());
        }
    }

    /// The value of the `input` `node` as a script reads it, by the value mode of its type. A
    /// node that is no `input` reads empty.
    #[must_use]
    pub fn input_value(&self, node: NodeId) -> String {
        let Some(input) = self.tree.get(node).filter(|node| node.is_html("input")) else {
            return String::new();
        };
        let attribute = || input.attributes().get("value").map(AttributeValue::text);
        match input_kind(input).value_mode() {
            ValueMode::Value => self.text_control_value(node),
            ValueMode::Default => attribute().unwrap_or_default(),
            ValueMode::DefaultOn => attribute().unwrap_or_else(|| "on".to_owned()),
            ValueMode::Filename => String::new(),
        }
    }

    /// Writes `value` into the `input` `node` for a script, by the value mode of its type: its
    /// typed text, or its `value` attribute. A node that is no `input` keeps what it has.
    ///
    /// # Errors
    ///
    /// [`ValueModeError::Filename`] for a non-empty `value` on a file `input`.
    pub fn set_input_value(&mut self, node: NodeId, value: &str) -> Result<(), ValueModeError> {
        let Some(input) = self.tree.get(node).filter(|node| node.is_html("input")) else {
            return Ok(());
        };
        match input_kind(input).value_mode() {
            ValueMode::Value => self.set_text_control_value(node, value),
            // The node is in the tree, so the write cannot fail.
            ValueMode::Default | ValueMode::DefaultOn => {
                let _ = self.set_attribute(node, "value", value);
            }
            ValueMode::Filename if !value.is_empty() => return Err(ValueModeError::Filename),
            ValueMode::Filename => {}
        }
        Ok(())
    }

    /// Writes `value` into the text control `node` for a change of its default or of its
    /// children. This is no user edit and queues no selection event. The undo history of `node`
    /// follows a new text.
    pub(crate) fn set_clean_value(&mut self, node: NodeId, value: &str) {
        let old = self
            .text_control(node)
            .map_or_else(String::new, |state| state.value().to_owned());
        let replaced = self.edit_text_control(node, |state| state.set_default_value(value));
        if replaced && let Some(state) = self.text_controls.get(&node) {
            self.history.close();
            self.history.rewritten(node, &old, state.value());
        }
        self.publish_control_state(node, false);
    }

    /// Gives the `input` `node` the value of its `value` attribute, sanitized by its type, unless
    /// its dirty flag is set.
    pub(crate) fn apply_default_value(&mut self, node: NodeId) {
        let Some(input) = self.tree.get(node).filter(|node| node.is_html("input")) else {
            return;
        };
        if self.text_control(node).is_some_and(TextControlState::dirty) {
            return;
        }
        let value = input
            .attributes()
            .get("value")
            .map_or_else(String::new, AttributeValue::text);
        let value = self.sanitized_value(node, &value);
        self.set_clean_value(node, &value);
    }

    /// Replaces the range `range` (UTF-16 code units), else the selection, of the text control
    /// `node` with `replacement` for a script. The selection follows `mode`, the composition ends
    /// and the undo steps of `node` are dropped.
    ///
    /// # Errors
    ///
    /// [`RangeError::IndexSize`] when `range` starts after it ends.
    pub fn set_text_control_range_text(
        &mut self,
        node: NodeId,
        replacement: &str,
        range: Option<(u32, u32)>,
        mode: SelectionMode,
    ) -> Result<(), RangeError> {
        let Some(state) = self.text_state_mut(node) else {
            return Ok(());
        };
        let (edit, (start, end)) = state.range_text(replacement, range, mode)?;
        self.history.forget(node);
        self.changed_text(node, Source::RangeText, |state| {
            let replaced = state.value()[edit.range.clone()] != edit.text;
            state.splice(&edit);
            state.set_selection_range(start, end, Direction::None);
            replaced
        });
        Ok(())
    }

    /// Gives the text control `node` the typed text `value` it starts with, creating its text
    /// state on first use.
    pub fn seed_text_control_value(&mut self, node: NodeId, value: &str) {
        self.edit_text_control(node, |state| state.set_value(value));
        self.publish_control_state(node, false);
    }

    /// Writes `edit` into the text state of the text control `node` and records it in the undo
    /// history. An insertion is cut to the `maxlength` of `node`, or refused when nothing fits and
    /// it replaces no selection. `step` is the id that [`undo_edit`](Self::undo_edit) or
    /// [`redo_edit`](Self::redo_edit) gave for an undo or a redo, and `None` for every other edit.
    /// Returns the edit that was applied, `None` for a refused insertion and for an undo or a redo
    /// whose step is no longer the next one of `node`. A `readonly` or disabled `node` keeps its
    /// text and its selection under an undo or a redo, which still moves the step.
    pub fn apply_text_control_edit(
        &mut self,
        node: NodeId,
        edit: &Edit,
        step: Option<StepId>,
    ) -> Option<Edit> {
        if let Some(step) = step {
            return self.apply_history_edit(node, edit.input_type == InputType::HistoryUndo, step);
        }
        self.tree.get(node)?;
        let edit = &self.limit_edit(node, edit)?;
        let (removed, before, direction) =
            self.text_control(node)
                .map_or_else(Default::default, |state| {
                    (
                        state.value()[edit.range.clone()].to_owned(),
                        state.selection(),
                        state.stored_direction(),
                    )
                });
        self.history.record(node, edit, &removed, before, direction);
        self.changed(node, Source::Edit, |state| state.apply(edit));
        Some(edit.clone())
    }

    /// Ends the composition of the text control `node` and keeps its text. Returns the composed
    /// text, `None` without a composition.
    pub fn unmark_text_control(&mut self, node: NodeId) -> Option<String> {
        let composed = self.edit_text_control(node, |state| {
            let composed = state
                .composition()
                .map(|range| state.value()[range].to_owned());
            state.unmark();
            composed
        });
        if composed.is_some() {
            self.history.close();
        }
        composed
    }

    /// How the text control `node` cuts its value into words: as one word for an `input` of a
    /// type that gives a whole word, else by the word stops.
    #[must_use]
    pub fn text_control_words(&self, node: NodeId) -> Words {
        let whole = self
            .tree
            .get(node)
            .is_some_and(|node| node.is_html("input") && input_kind(node).whole_word());
        if whole {
            Words::Whole
        } else {
            Words::Segmented
        }
    }

    /// Runs `edit` on the text state of the text control `node`, created on first use, and returns
    /// what `edit` returns, or the default of it for a node that is not in the tree. It queues no
    /// event and publishes nothing, which the operations of the document do.
    pub(crate) fn edit_text_control<R: Default>(
        &mut self,
        node: NodeId,
        edit: impl FnOnce(&mut TextControlState) -> R,
    ) -> R {
        self.text_state_mut(node).map_or_default(edit)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::platform::force_macos;
    use std::ops::Range;

    use crate::tests::{redo, text_document, type_into, undo};
    use crate::{Direction, InputType, Motion, SelectionMode, Unit};
    use rstest::rstest;

    pub(super) const NODE: NodeId = 7;

    /// A document whose text control `NODE` holds `value` with `anchor` to `focus` selected.
    pub(super) fn document_of(value: &str, anchor: usize, focus: usize) -> DocumentState {
        text_document(NODE, value, anchor, focus)
    }

    pub(super) fn state_of(document: &DocumentState) -> &TextControlState {
        document.text_control(NODE).unwrap()
    }

    #[test]
    fn seeding_a_value_puts_the_caret_at_its_end() {
        let mut document = crate::tests::inputs_document();
        document.seed_text_control_value(NODE, "ab");

        assert_eq!(state_of(&document).value(), "ab");
        assert_eq!(state_of(&document).selection(), 2..2);
    }

    #[test]
    fn writing_a_value_replaces_the_text() {
        let mut document = document_of("ab", 0, 1);
        document.set_text_control_value(NODE, "xyz");

        assert_eq!(state_of(&document).value(), "xyz");
        assert_eq!(state_of(&document).selection(), 3..3);
    }

    #[test]
    fn an_applied_edit_is_written_as_it_is() {
        let mut document = document_of("abcd", 3, 1);
        let edit = state_of(&document)
            .insert("x", InputType::InsertText)
            .unwrap();
        document.apply_text_control_edit(NODE, &edit, None);

        assert_eq!(state_of(&document).value(), "axd");
        assert_eq!(state_of(&document).selection(), 2..2);
        assert_eq!(state_of(&document).stored_direction(), Direction::None);
    }

    #[rstest]
    #[case::linux(false, 2..4)]
    #[case::macos(true, 0..4)]
    fn moving_the_caret_extends_by_the_platform_rule(
        #[case] macos: bool,
        #[case] want: Range<usize>,
    ) {
        let _platform = force_macos(macos);
        let mut document = document_of("abcd", 2, 0);
        document.move_text_control_caret(NODE, Motion::End, true);

        assert_eq!(state_of(&document).selection(), want);
    }

    #[test]
    fn moving_the_caret_without_extend_collapses_the_selection() {
        let mut document = document_of("abcd", 1, 3);
        document.move_text_control_caret(NODE, Motion::Back, false);

        assert_eq!(state_of(&document).selection(), 1..1);
    }

    #[test]
    fn selecting_bytes_selects_the_range() {
        let mut document = document_of("abcd", 0, 0);
        document.select_text_control_bytes(NODE, 1, 3);

        assert_eq!(state_of(&document).selection(), 1..3);
        assert_eq!(state_of(&document).stored_direction(), Direction::Forward);
    }

    #[test]
    fn selecting_all_selects_the_whole_text() {
        let mut document = document_of("abc", 1, 1);
        document.select_all_text_control(NODE);

        assert_eq!(state_of(&document).selection(), 0..3);
    }

    #[rstest]
    #[case::moves(1..3, 2, false, 2..2)]
    #[case::extends(1..1, 3, true, 1..3)]
    fn placing_the_caret_moves_or_extends_from_the_anchor(
        #[case] selection: Range<usize>,
        #[case] offset: usize,
        #[case] extend: bool,
        #[case] want: Range<usize>,
    ) {
        let mut document = document_of("abcd", selection.start, selection.end);
        document.place_text_control_caret(NODE, offset, extend, false);

        assert_eq!(state_of(&document).selection(), want);
    }

    #[test]
    fn unmarking_gives_the_composed_text() {
        let mut document = document_of("ab", 2, 2);
        let edit = state_of(&document).compose(None, "k", None);
        document.apply_text_control_edit(NODE, &edit, None);

        assert_eq!(document.unmark_text_control(NODE).as_deref(), Some("k"));
    }

    #[test]
    fn unmarking_ends_the_composition_and_keeps_its_text() {
        let mut document = document_of("ab", 2, 2);
        let edit = state_of(&document).compose(None, "k", None);
        document.apply_text_control_edit(NODE, &edit, None);
        document.unmark_text_control(NODE);

        assert_eq!(state_of(&document).composition(), None);
        assert_eq!(state_of(&document).value(), "abk");
    }

    #[test]
    fn unmarking_without_a_composition_gives_nothing() {
        let mut document = document_of("ab", 2, 2);

        assert_eq!(document.unmark_text_control(NODE), None);
    }

    #[test]
    fn ending_the_focus_after_an_edit_reports_a_change() {
        let mut document = document_of("ab", 2, 2);
        document.begin_text_control_focus(NODE);
        let edit = state_of(&document)
            .insert("x", InputType::InsertText)
            .unwrap();
        document.apply_text_control_edit(NODE, &edit, None);

        assert!(document.end_text_control_focus(NODE));
    }

    #[rstest]
    #[case::password("input", Some("password"), Words::Whole)]
    #[case::password_in_capitals("input", Some("PASSWORD"), Words::Whole)]
    #[case::text("input", Some("text"), Words::Segmented)]
    #[case::no_type("input", None, Words::Segmented)]
    #[case::not_an_input("div", Some("password"), Words::Segmented)]
    fn text_control_words_follow_the_element_and_its_type(
        #[case] tag: &str,
        #[case] kind: Option<&str>,
        #[case] want: Words,
    ) {
        let mut tree = crate::new_document_tree();
        let id = tree.create_node(tag).unwrap();
        if let Some(kind) = kind {
            tree.set_attribute(id, "type", kind).unwrap();
        }
        let state = DocumentState::from_tree(tree);

        assert_eq!(state.text_control_words(id), want);
    }

    /// The value and the selection of the text control `NODE`.
    pub(super) fn shown(document: &DocumentState) -> (&str, Range<usize>) {
        let state = state_of(document);
        (state.value(), state.selection())
    }

    /// Deletes backward at the caret of `NODE`.
    fn backspace(document: &mut DocumentState) {
        let edit = state_of(document).delete(false, Unit::Grapheme);
        document.apply_text_control_edit(NODE, &edit, None);
    }

    /// Moves the caret of `NODE` to `offset` as a key does.
    fn caret(document: &mut DocumentState, offset: usize) {
        document.select_text_control_bytes(NODE, offset, offset);
    }

    #[rstest]
    #[case::caret_before_the_redo(1, 1)]
    #[case::selected_before_the_redo(1, 3)]
    fn a_write_over_an_empty_text_puts_an_undone_step_after_the_new_text(
        #[case] anchor: usize,
        #[case] focus: usize,
    ) {
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "abc");
        undo(&mut document);
        document.set_text_control_value(NODE, "qrst");
        document.select_text_control_bytes(NODE, anchor, focus);

        redo(&mut document);
        assert_eq!(shown(&document), ("qrstabc", 7..7));
        undo(&mut document);
        assert_eq!(shown(&document), ("qrst", 0..0));
    }

    #[test]
    fn a_write_over_a_text_turns_the_redo_of_a_step_inert() {
        let mut document = document_of("abcd", 4, 4);
        backspace(&mut document);
        backspace(&mut document);
        undo(&mut document);
        document.set_text_control_value(NODE, "wxyz");

        redo(&mut document);
        assert_eq!(shown(&document), ("wxyz", 4..4));
        undo(&mut document);
        assert_eq!(shown(&document), ("wxyz", 4..4));
    }

    #[test]
    fn undoing_a_step_over_a_written_text_collapses_the_selection_to_the_start() {
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "abc");
        document.set_text_control_value(NODE, "xyz");

        undo(&mut document);
        assert_eq!(shown(&document), ("xyz", 0..0));
        document.select_text_control_bytes(NODE, 1, 2);
        redo(&mut document);

        assert_eq!(shown(&document), ("xyz", 1..2));
    }

    #[rstest]
    #[case::caret_kept(false)]
    #[case::caret_moved_between(true)]
    fn redoing_steps_after_a_write_puts_each_where_the_chain_puts_it(#[case] move_caret: bool) {
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "x");
        caret(&mut document, 0);
        caret(&mut document, 1);
        type_into(&mut document, NODE, "y");
        undo(&mut document);
        undo(&mut document);
        document.set_text_control_value(NODE, "qrst");
        caret(&mut document, 1);

        redo(&mut document);
        assert_eq!(shown(&document), ("qrstx", 5..5));
        if move_caret {
            caret(&mut document, 0);
        }
        redo(&mut document);
        assert_eq!(shown(&document), ("qrstxy", 6..6));
        undo(&mut document);
        assert_eq!(shown(&document), ("qrstx", 5..5));
        undo(&mut document);
        assert_eq!(shown(&document), ("qrst", 0..0));
    }

    #[test]
    fn a_second_write_turns_a_shifted_step_inert() {
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "x");
        caret(&mut document, 0);
        caret(&mut document, 1);
        type_into(&mut document, NODE, "y");
        undo(&mut document);
        undo(&mut document);
        document.set_text_control_value(NODE, "qrst");
        redo(&mut document);
        document.set_text_control_value(NODE, "mn");

        redo(&mut document);
        assert_eq!(shown(&document), ("mn", 2..2));
        undo(&mut document);
        assert_eq!(shown(&document), ("mn", 2..2));
        undo(&mut document);
        assert_eq!(shown(&document), ("mn", 0..0));
    }

    #[test]
    fn a_write_after_typing_and_a_backspace_keeps_both_steps_in_the_chain() {
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "ab");
        backspace(&mut document);
        undo(&mut document);
        undo(&mut document);
        document.set_text_control_value(NODE, "wxyz");

        redo(&mut document);
        assert_eq!(shown(&document), ("wxyzab", 6..6));
        redo(&mut document);
        assert_eq!(shown(&document), ("wxyza", 5..5));
        undo(&mut document);
        assert_eq!(shown(&document), ("wxyzab", 6..6));
        undo(&mut document);
        assert_eq!(shown(&document), ("wxyz", 0..0));
    }

    #[test]
    fn a_write_shifts_the_redo_steps_by_the_text_the_state_stores() {
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "abc");
        undo(&mut document);
        document.set_text_control_value(NODE, "qr\nst");

        redo(&mut document);
        assert_eq!(shown(&document), ("qrstabc", 7..7));
        undo(&mut document);
        assert_eq!(shown(&document), ("qrst", 0..0));
    }

    #[test]
    fn a_write_keeps_the_steps_of_another_text_control() {
        let other = NODE + 1;
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "x");
        document.seed_text_control_value(other, "");
        type_into(&mut document, other, "y");
        document.set_text_control_value(NODE, "z");

        assert_eq!(undo(&mut document), Some(other));
        assert_eq!(document.text_control(other).unwrap().value(), "");
    }

    #[test]
    fn a_write_of_the_same_text_keeps_every_step() {
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "x");
        document.set_text_control_value(NODE, "x");

        undo(&mut document);

        assert_eq!(shown(&document), ("", 0..0));
    }

    #[test]
    fn unmarking_closes_the_step_of_a_composition() {
        let mut document = document_of("ab", 2, 2);
        let compose = |document: &mut DocumentState, text: &str| {
            let edit = state_of(document).compose(None, text, None);
            document.apply_text_control_edit(NODE, &edit, None);
        };
        compose(&mut document, "k");
        document.unmark_text_control(NODE);
        compose(&mut document, "j");

        undo(&mut document);
        assert_eq!(shown(&document).0, "abk");
        undo(&mut document);
        assert_eq!(shown(&document).0, "ab");
    }

    #[test]
    fn unmarking_without_a_composition_keeps_the_open_step() {
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "a");
        document.unmark_text_control(NODE);
        type_into(&mut document, NODE, "b");

        undo(&mut document);
        assert_eq!(shown(&document).0, "");
    }

    #[test]
    fn ending_the_focus_closes_the_open_step() {
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "a");
        document.end_text_control_focus(NODE);
        type_into(&mut document, NODE, "b");

        undo(&mut document);
        assert_eq!(shown(&document).0, "a");
        undo(&mut document);
        assert_eq!(shown(&document).0, "");
    }

    pub(super) fn state_of_node(
        document: &DocumentState,
        node: NodeId,
    ) -> (String, Range<usize>, Direction) {
        let state = document.text_control(node).unwrap();
        (
            state.value().to_owned(),
            state.selection(),
            state.stored_direction(),
        )
    }

    const CHANGE: (NodeId, &str) = (NODE, "selectionchange");
    const SELECT: (NodeId, &str) = (NODE, "select");

    #[test]
    fn writing_a_new_text_over_the_same_offsets_schedules_selectionchange_only() {
        let mut document = document_of("abc", 3, 3);
        document.set_text_control_value(NODE, "xyz");

        assert_eq!(document.take_selection_events(), [CHANGE]);
    }

    #[test]
    fn writing_the_same_text_schedules_nothing() {
        let mut document = document_of("abc", 3, 3);
        document.set_text_control_value(NODE, "abc");

        assert_eq!(document.take_selection_events(), []);
    }

    /// A document with the text `ab` and the composition `k` after it, then `x` written over its
    /// first character.
    fn range_replaced_during_a_composition() -> DocumentState {
        let mut document = document_of("ab", 2, 2);
        let compose = state_of(&document).compose(None, "k", None);
        document.apply_text_control_edit(NODE, &compose, None);
        document
            .set_text_control_range_text(NODE, "x", Some((0, 1)), SelectionMode::End)
            .unwrap();
        document
    }

    #[test]
    fn replacing_a_range_ends_the_composition() {
        let document = range_replaced_during_a_composition();

        assert_eq!(shown(&document), ("xbk", 1..1));
        assert_eq!(state_of(&document).composition(), None);
    }

    #[test]
    fn replacing_a_range_drops_the_steps_of_the_node() {
        let mut document = range_replaced_during_a_composition();

        assert_eq!(undo(&mut document), None);
    }

    #[rstest]
    #[case::offsets_kept(SelectionMode::Preserve, vec![CHANGE])]
    #[case::offsets_changed(SelectionMode::Select, vec![CHANGE, SELECT])]
    fn replacing_a_range_queues_select_only_when_the_offsets_change(
        #[case] mode: SelectionMode,
        #[case] want: Vec<(NodeId, &str)>,
    ) {
        let mut document = document_of("abc", 0, 0);
        document
            .set_text_control_range_text(NODE, "x", Some((2, 2)), mode)
            .unwrap();
        document.take_selection_events();
        document
            .set_text_control_range_text(NODE, "y", Some((1, 2)), mode)
            .unwrap();

        assert_eq!(document.take_selection_events(), want);
    }

    #[test]
    fn replacing_a_range_with_its_own_text_changes_nothing() {
        let mut document = document_of("abc", 0, 0);
        document
            .set_text_control_range_text(NODE, "b", Some((1, 2)), SelectionMode::Preserve)
            .unwrap();

        assert_eq!(document.take_selection_events(), []);
    }

    #[test]
    fn replacing_a_range_is_no_edit_for_the_change_event() {
        let mut document = document_of("ab", 2, 2);
        document.begin_text_control_focus(NODE);
        document
            .set_text_control_range_text(NODE, "x", None, SelectionMode::End)
            .unwrap();

        assert!(!document.end_text_control_focus(NODE));
    }
}
