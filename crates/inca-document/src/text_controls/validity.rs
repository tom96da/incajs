// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document that give a text control its user validity and publish its value.

use inca_node::NodeId;
use inca_node::form::{InputKind, input_kind};

use crate::{DocumentState, TextControlState};

impl DocumentState {
    /// Starts the focus of the text control `node`: its text becomes the baseline of the next
    /// `change`.
    pub fn begin_text_control_focus(&mut self, node: NodeId) {
        // A range with no text yet reads its default, which is the baseline of its `change`.
        let range = self
            .tree
            .get(node)
            .is_some_and(|node| node.is_html("input") && input_kind(node) == InputKind::Range);
        if range {
            let value = self.text_control_value(node);
            self.edit_text_control(node, |state| state.set_value(&value));
        }
        self.edit_text_control(node, TextControlState::begin_focus);
    }

    /// Ends the focus of the text control `node`. Returns whether a `change` is due. A control
    /// that the user edited during the focus gets its user validity, with or without a `change`.
    /// Steps of the value alone give it only with a `change`.
    pub fn end_text_control_focus(&mut self, node: NodeId) -> bool {
        self.history.close();
        let ending = self.edit_text_control(node, TextControlState::end_focus);
        if ending.edited {
            self.tree.set_user_validity(node, true);
        }
        ending.change
    }

    /// Moves the change baseline of the text control `node` to its text, for Enter and for a
    /// window that loses its activation. Returns whether a `change` is due. A due `change` gives
    /// the control its user validity, and so does an edit of a `leaving` window, whatever text it
    /// left. The validity is set before the caller fires the `change`.
    pub fn commit_text_control(&mut self, node: NodeId, leaving: bool) -> bool {
        let ending = self.edit_text_control(node, TextControlState::commit);
        if ending.change || (leaving && ending.edited) {
            self.tree.set_user_validity(node, true);
        }
        ending.change
    }

    /// Sets the custom validity message of the control `node`. The tree decides whether the text
    /// changed, and a change moves the revision.
    pub fn set_custom_validity(&mut self, node: NodeId, message: &str) {
        self.tree.set_custom_validity(node, message);
    }

    /// Copies the value of the text state of `node` into the tree, for the rules of form controls,
    /// with whether the last change of it was a user edit. The user validity stays as it is.
    pub(super) fn publish_control_state(&mut self, node: NodeId, user_edit: bool) {
        let Some(state) = self.text_controls.get(&node) else {
            return;
        };
        let text = state.value().to_owned();
        let value = if self.keeps_unparsed_text(node) {
            text
        } else {
            self.sanitized_value(node, &text)
        };
        self.tree.set_control_value(node, &value, user_edit);
    }

    /// Whether the rules of form controls read the text of `node` as it was typed: a Number or
    /// date `input` keeps text that is no number, which is bad input.
    fn keeps_unparsed_text(&self, node: NodeId) -> bool {
        self.tree
            .get(node)
            .filter(|node| node.is_html("input"))
            .is_some_and(|node| {
                let kind = input_kind(node);
                kind.has_range_limits() && kind != InputKind::Range
            })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::Unit;
    use crate::tests::{NODE_IN_TREE, input_document, type_into};
    use rstest::rstest;

    /// The value, the user-edit flag and the user validity that the tree holds for `node`.
    fn published(document: &DocumentState, node: NodeId) -> (String, bool, bool) {
        let tree = document.tree();
        let state = tree.control_state(node);
        (
            tree.control_value(node).to_owned(),
            state.is_some_and(inca_node::ControlState::is_user_edit),
            state.is_some_and(inca_node::ControlState::has_user_validity),
        )
    }

    /// Focuses the `input` `NODE_IN_TREE` holding `text`.
    fn focused_input(text: &str) -> DocumentState {
        let mut document = input_document(text);
        document.begin_text_control_focus(NODE_IN_TREE);
        document
    }

    /// Deletes backward at the caret of `NODE_IN_TREE`.
    fn erase(document: &mut DocumentState) {
        let edit = state_of_node_state(document).delete(false, Unit::Grapheme);
        document.apply_text_control_edit(NODE_IN_TREE, &edit, None);
    }

    fn state_of_node_state(document: &DocumentState) -> &TextControlState {
        document.text_control(NODE_IN_TREE).unwrap()
    }

    #[test]
    fn a_blur_after_a_commit_of_a_value_edited_back_sets_the_user_validity() {
        let mut document = focused_input("");
        type_into(&mut document, NODE_IN_TREE, "x");
        erase(&mut document);

        assert!(!document.commit_text_control(NODE_IN_TREE, false));
        assert!(!published(&document, NODE_IN_TREE).2);
        assert!(!document.end_text_control_focus(NODE_IN_TREE));
        assert!(published(&document, NODE_IN_TREE).2);
    }

    #[rstest]
    #[case::typed(true)]
    #[case::written_by_a_script(false)]
    fn an_email_with_white_space_around_it_is_valid_whatever_wrote_it(#[case] typed: bool) {
        let mut document = input_document("");
        document
            .set_attribute(NODE_IN_TREE, "type", "email")
            .unwrap();
        if typed {
            type_into(&mut document, NODE_IN_TREE, " a@b ");
        } else {
            document.set_text_control_value(NODE_IN_TREE, " a@b ");
        }

        assert!(inca_node::form::is_valid(document.tree(), NODE_IN_TREE));
        assert_eq!(published(&document, NODE_IN_TREE).0, "a@b");
    }

    #[rstest]
    #[case::changed_text("x", true)]
    #[case::same_text("", false)]
    fn setting_a_custom_validity_moves_the_revision_only_for_a_new_text(
        #[case] message: &str,
        #[case] moves: bool,
    ) {
        let mut document = input_document("");
        let revision = document.revision();
        document.set_custom_validity(NODE_IN_TREE, message);

        assert_eq!(document.revision() != revision, moves);
    }

    #[test]
    fn seeding_a_value_publishes_it_as_no_user_edit() {
        let document = input_document("ab");

        assert_eq!(
            published(&document, NODE_IN_TREE),
            ("ab".into(), false, false)
        );
    }

    #[test]
    fn a_user_edit_publishes_the_value_as_a_user_edit() {
        let mut document = input_document("ab");
        type_into(&mut document, NODE_IN_TREE, "x");

        assert_eq!(
            published(&document, NODE_IN_TREE),
            ("abx".into(), true, false)
        );
    }

    #[test]
    fn a_script_write_publishes_the_value_and_clears_the_user_edit() {
        let mut document = input_document("ab");
        type_into(&mut document, NODE_IN_TREE, "x");
        document.set_text_control_value(NODE_IN_TREE, "z");

        assert_eq!(
            published(&document, NODE_IN_TREE),
            ("z".into(), false, false)
        );
    }

    #[test]
    fn a_script_write_of_the_typed_text_clears_the_user_edit() {
        let mut document = input_document("ab");
        type_into(&mut document, NODE_IN_TREE, "x");
        document.set_text_control_value(NODE_IN_TREE, "abx");

        assert_eq!(
            published(&document, NODE_IN_TREE),
            ("abx".into(), false, false)
        );
    }

    #[test]
    fn a_user_edit_that_leaves_the_text_sets_the_user_edit() {
        let mut document = input_document("ab");
        document.select_text_control_bytes(NODE_IN_TREE, 0, 1);
        type_into(&mut document, NODE_IN_TREE, "a");

        assert_eq!(
            published(&document, NODE_IN_TREE),
            ("ab".into(), true, false)
        );
    }

    #[test]
    fn a_selection_change_publishes_nothing() {
        let mut document = input_document("ab");
        type_into(&mut document, NODE_IN_TREE, "x");
        let generation = document.tree().generation();
        document.select_text_control_bytes(NODE_IN_TREE, 0, 1);

        assert_eq!(document.tree().generation(), generation);
        assert_eq!(
            published(&document, NODE_IN_TREE),
            ("abx".into(), true, false)
        );
    }

    #[test]
    fn ending_the_focus_after_an_edit_sets_the_user_validity() {
        let mut document = focused_input("ab");
        type_into(&mut document, NODE_IN_TREE, "x");

        document.end_text_control_focus(NODE_IN_TREE);

        assert!(published(&document, NODE_IN_TREE).2);
    }

    #[test]
    fn ending_the_focus_after_an_edit_back_sets_the_user_validity_without_a_change() {
        let mut document = focused_input("ab");
        type_into(&mut document, NODE_IN_TREE, "x");
        erase(&mut document);

        assert!(!document.end_text_control_focus(NODE_IN_TREE));
        assert!(published(&document, NODE_IN_TREE).2);
    }

    #[test]
    fn ending_the_focus_after_an_edit_and_a_script_write_sets_the_user_validity() {
        let mut document = focused_input("ab");
        type_into(&mut document, NODE_IN_TREE, "x");
        document.set_text_control_value(NODE_IN_TREE, "z");
        document.end_text_control_focus(NODE_IN_TREE);

        assert_eq!(
            published(&document, NODE_IN_TREE),
            ("z".into(), false, true)
        );
    }

    #[rstest]
    #[case::no_edit(false)]
    #[case::script_write(true)]
    fn ending_the_focus_without_an_edit_leaves_the_user_validity(#[case] write: bool) {
        let mut document = focused_input("ab");
        if write {
            document.set_text_control_value(NODE_IN_TREE, "z");
        }
        document.end_text_control_focus(NODE_IN_TREE);

        assert!(!published(&document, NODE_IN_TREE).2);
    }

    #[test]
    fn the_user_validity_stays_after_a_focus_without_an_edit() {
        let mut document = focused_input("ab");
        type_into(&mut document, NODE_IN_TREE, "x");
        document.end_text_control_focus(NODE_IN_TREE);
        document.begin_text_control_focus(NODE_IN_TREE);
        document.end_text_control_focus(NODE_IN_TREE);

        assert!(published(&document, NODE_IN_TREE).2);
    }

    #[rstest]
    #[case::enter_after_an_edit(false, false, true, true)]
    #[case::enter_after_an_edit_back(false, true, false, false)]
    #[case::leaving_after_an_edit(true, false, true, true)]
    #[case::leaving_after_an_edit_back(true, true, false, true)]
    fn committing_sets_the_user_validity_by_the_change_and_the_leave(
        #[case] leaving: bool,
        #[case] edited_back: bool,
        #[case] change: bool,
        #[case] valid: bool,
    ) {
        let mut document = focused_input("ab");
        type_into(&mut document, NODE_IN_TREE, "x");
        if edited_back {
            erase(&mut document);
        }

        assert_eq!(document.commit_text_control(NODE_IN_TREE, leaving), change);
        assert_eq!(published(&document, NODE_IN_TREE).2, valid);
    }

    #[rstest]
    #[case::enter(false)]
    #[case::leaving(true)]
    fn committing_without_an_edit_leaves_the_user_validity(#[case] leaving: bool) {
        let mut document = focused_input("ab");

        assert!(!document.commit_text_control(NODE_IN_TREE, leaving));
        assert!(!published(&document, NODE_IN_TREE).2);
    }
}
