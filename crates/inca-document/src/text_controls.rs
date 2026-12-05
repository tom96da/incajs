// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document on the text states of its text controls.

use inca_node::input_text::whole_word;
use inca_node::{AttributeValue, NodeId};

use crate::{DocumentState, Edit, TextControlState, Words};

mod selection;
use selection::Source;

impl DocumentState {
    /// The text state of the text control `node`, `None` before its first use.
    #[must_use]
    pub fn text_control(&self, node: NodeId) -> Option<&TextControlState> {
        self.text_controls.get(&node)
    }

    /// Sets the typed text of the text control `node` to `value` for a script write, creating its
    /// text state on first use. `macos` tells whether the platform keeps a selection with no
    /// direction.
    pub fn set_text_control_value(&mut self, node: NodeId, value: &str, macos: bool) {
        self.changed(node, Source::Write, macos, |state| state.set_value(value));
    }

    /// Gives the text control `node` the typed text `value` it starts with, creating its text
    /// state on first use.
    pub fn seed_text_control_value(&mut self, node: NodeId, value: &str) {
        self.edit_text_control(node, |state| state.set_value(value));
    }

    /// Writes `edit` into the text state of the text control `node` as it is.
    pub fn apply_text_control_edit(&mut self, node: NodeId, edit: &Edit, macos: bool) {
        self.changed(node, Source::Edit, macos, |state| state.apply(edit));
    }

    /// Ends the composition of the text control `node` and keeps its text. Returns the composed
    /// text, `None` without a composition.
    pub fn unmark_text_control(&mut self, node: NodeId) -> Option<String> {
        self.edit_text_control(node, |state| {
            let composed = state
                .composition()
                .map(|range| state.value()[range].to_owned());
            state.unmark();
            composed
        })
    }

    /// Ends the focus of the text control `node`. Returns whether a `change` is due.
    pub fn end_text_control_focus(&mut self, node: NodeId) -> bool {
        self.edit_text_control(node, TextControlState::end_focus)
    }

    /// How the text control `node` cuts its value into words: as one word for an `input` of a
    /// type that gives a whole word, else by the word stops.
    #[must_use]
    pub fn text_control_words(&self, node: NodeId) -> Words {
        let whole = self.tree.get(node).is_some_and(|node| {
            let kind = node.attributes().get("type").map(AttributeValue::text);
            node.is_html("input") && whole_word(kind.as_deref())
        });
        if whole {
            Words::Whole
        } else {
            Words::Segmented
        }
    }

    /// Runs `edit` on the text state of the text control `node`, created on first use, and returns
    /// what `edit` returns. It queues no event and publishes nothing, which the operations of the
    /// document do.
    pub fn edit_text_control<R>(
        &mut self,
        node: NodeId,
        edit: impl FnOnce(&mut TextControlState) -> R,
    ) -> R {
        edit(self.text_controls.entry(node).or_default())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::ops::Range;

    use crate::{Direction, InputType, Motion};
    use rstest::rstest;

    const NODE: NodeId = 7;

    /// A document whose text control `NODE` holds `value` with `anchor` to `focus` selected.
    fn document_of(value: &str, anchor: usize, focus: usize) -> DocumentState {
        let mut document = DocumentState::default();
        document.seed_text_control_value(NODE, value);
        document.edit_text_control(NODE, |state| state.select(anchor, focus));
        document
    }

    fn state_of(document: &DocumentState) -> &TextControlState {
        document.text_control(NODE).unwrap()
    }

    #[test]
    fn seeding_a_value_puts_the_caret_at_its_end() {
        let mut document = DocumentState::default();
        document.seed_text_control_value(NODE, "ab");

        assert_eq!(state_of(&document).value(), "ab");
        assert_eq!(state_of(&document).selection(), 2..2);
    }

    #[test]
    fn writing_a_value_replaces_the_text() {
        let mut document = document_of("ab", 0, 1);
        document.set_text_control_value(NODE, "xyz", false);

        assert_eq!(state_of(&document).value(), "xyz");
        assert_eq!(state_of(&document).selection(), 3..3);
    }

    #[test]
    fn an_applied_edit_is_written_as_it_is() {
        let mut document = document_of("abcd", 3, 1);
        let edit = state_of(&document)
            .insert("x", InputType::InsertText)
            .unwrap();
        document.apply_text_control_edit(NODE, &edit, false);

        assert_eq!(state_of(&document).value(), "axd");
        assert_eq!(state_of(&document).selection(), 2..2);
        assert_eq!(state_of(&document).direction(true), Direction::None);
    }

    #[rstest]
    #[case::linux(false, 2..4)]
    #[case::macos(true, 0..4)]
    fn moving_the_caret_extends_by_the_platform_rule(
        #[case] macos: bool,
        #[case] want: Range<usize>,
    ) {
        let mut document = document_of("abcd", 2, 0);
        document.move_text_control_caret(NODE, Motion::End, true, macos);

        assert_eq!(state_of(&document).selection(), want);
    }

    #[test]
    fn moving_the_caret_without_extend_collapses_the_selection() {
        let mut document = document_of("abcd", 1, 3);
        document.move_text_control_caret(NODE, Motion::Back, false, false);

        assert_eq!(state_of(&document).selection(), 1..1);
    }

    #[test]
    fn selecting_bytes_selects_the_range() {
        let mut document = document_of("abcd", 0, 0);
        document.select_text_control_bytes(NODE, 1..3, false);

        assert_eq!(state_of(&document).selection(), 1..3);
        assert_eq!(state_of(&document).direction(true), Direction::Forward);
    }

    #[test]
    fn selecting_all_selects_the_whole_text() {
        let mut document = document_of("abc", 1, 1);
        document.select_all_text_control(NODE, false);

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
        document.apply_text_control_edit(NODE, &edit, false);

        assert_eq!(document.unmark_text_control(NODE).as_deref(), Some("k"));
    }

    #[test]
    fn unmarking_ends_the_composition_and_keeps_its_text() {
        let mut document = document_of("ab", 2, 2);
        let edit = state_of(&document).compose(None, "k", None);
        document.apply_text_control_edit(NODE, &edit, false);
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
        document.edit_text_control(NODE, TextControlState::begin_focus);
        let edit = state_of(&document)
            .insert("x", InputType::InsertText)
            .unwrap();
        document.apply_text_control_edit(NODE, &edit, false);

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
}
