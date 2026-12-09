// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The value sanitization of the text controls.

use inca_node::NodeId;
use inca_node::form::sanitize_value;
use inca_style::color_input_value;

use super::Source;
use crate::DocumentState;

impl DocumentState {
    /// Writes the value that the sanitization of the type of `node` makes of its text, after a
    /// change of that type. A node with no text state has an empty text. An unchanged text changes
    /// nothing.
    pub(crate) fn resanitize_text_control(&mut self, node: NodeId) {
        let old = self
            .text_control(node)
            .map_or_else(String::new, |state| state.value().to_owned());
        let value = self.sanitized_value(node, &old);
        if value != old {
            self.changed_text(node, Source::Write, cfg!(target_os = "macos"), |state| {
                state.set_value(&value)
            });
            self.history.rewritten(node, &old, &value);
        }
        // The published value depends on the type, also when its text stays.
        let user_edit = self
            .tree
            .control_state(node)
            .is_some_and(inca_node::ControlState::is_user_edit);
        self.publish_control_state(node, user_edit);
    }

    /// The value of `node` that the sanitization algorithm of its type makes of `value`.
    pub(crate) fn sanitized_value(&self, node: NodeId, value: &str) -> String {
        self.tree.get(node).map_or_else(
            || value.to_owned(),
            |node| sanitize_value(node, value, &color_input_value),
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::new_document_tree;
    use crate::tests::{NODE_IN_TREE, type_into, undo};
    use rstest::rstest;

    fn state_of_node(document: &DocumentState, node: NodeId) -> (String, std::ops::Range<usize>) {
        let state = document.text_control(node).unwrap();
        (state.value().to_owned(), state.selection())
    }

    /// A document whose `input` `NODE_IN_TREE` has the `type` `kind` and the attributes `more`.
    fn typed_input(kind: &str, more: &[(&str, &str)]) -> DocumentState {
        let mut tree = new_document_tree();
        let id = tree.create_node("input").unwrap();
        assert_eq!(id, NODE_IN_TREE);
        let mut document = DocumentState::from_tree(tree);
        document.set_attribute(id, "type", kind).unwrap();
        for (name, value) in more {
            document.set_attribute(id, name, *value).unwrap();
        }
        document
    }

    /// What the tree publishes for `NODE_IN_TREE`: the value, the user-edit flag and the user
    /// validity.
    fn published(document: &DocumentState) -> (String, bool, bool) {
        let tree = document.tree();
        let state = tree.control_state(NODE_IN_TREE).unwrap();
        (
            tree.control_value(NODE_IN_TREE).to_owned(),
            state.is_user_edit(),
            state.has_user_validity(),
        )
    }

    #[rstest]
    #[case::email_list("email", &[("multiple", "")], " a@b , c@d ", "a@b,c@d")]
    #[case::text_strips("text", &[], "a\nb", "ab")]
    #[case::range_default("range", &[], "x", "50")]
    #[case::file_has_no_text("file", &[], "x", "")]
    #[case::color_name("color", &[], "red", "#ff0000")]
    fn a_script_write_is_sanitized_by_the_type(
        #[case] kind: &str,
        #[case] more: &[(&str, &str)],
        #[case] written: &str,
        #[case] want: &str,
    ) {
        let mut document = typed_input(kind, more);
        document.set_text_control_value(NODE_IN_TREE, written, false);

        assert_eq!(state_of_node(&document, NODE_IN_TREE).0, want);
        assert_eq!(published(&document).0, want);
    }

    #[test]
    fn typing_into_a_number_keeps_the_text() {
        let mut document = typed_input("number", &[]);
        document.seed_text_control_value(NODE_IN_TREE, "");
        type_into(&mut document, NODE_IN_TREE, "abc");

        assert_eq!(published(&document).0, "abc");
    }

    #[rstest]
    #[case::text_that_is_no_number("abc", "")]
    #[case::number("12", "12")]
    fn a_script_reads_a_number_with_the_text_that_is_a_number_only(
        #[case] typed: &str,
        #[case] want: &str,
    ) {
        let mut document = typed_input("number", &[]);
        document.seed_text_control_value(NODE_IN_TREE, "");
        type_into(&mut document, NODE_IN_TREE, typed);

        assert_eq!(document.text_control_value(NODE_IN_TREE), want);
        assert_eq!(published(&document).0, typed);
    }

    #[test]
    fn cloning_a_number_keeps_the_text_that_was_typed() {
        let mut document = typed_input("number", &[]);
        document.seed_text_control_value(NODE_IN_TREE, "");
        type_into(&mut document, NODE_IN_TREE, "abc");

        let copy = document.clone_node(NODE_IN_TREE, false).unwrap();

        assert_eq!(document.tree().control_value(copy), "abc");
    }

    #[rstest]
    #[case::text_to_number("text", &[], "abc", "number", "")]
    #[case::text_to_email("text", &[], " a@b ", "email", "a@b")]
    #[case::number_to_text("number", &[], "1", "text", "1")]
    fn a_type_change_sanitizes_the_value(
        #[case] before: &str,
        #[case] more: &[(&str, &str)],
        #[case] text: &str,
        #[case] after: &str,
        #[case] want: &str,
    ) {
        let mut document = typed_input(before, more);
        document.seed_text_control_value(NODE_IN_TREE, text);
        document.set_attribute(NODE_IN_TREE, "type", after).unwrap();

        assert_eq!(state_of_node(&document, NODE_IN_TREE).0, want);
        assert_eq!(published(&document).0, want);
    }

    #[rstest]
    #[case::minimum_above_the_value("min", "60", "60")]
    #[case::maximum_below_the_value("max", "20", "20")]
    #[case::step_off_the_value("step", "30", "60")]
    fn a_limit_change_of_a_range_sanitizes_its_value(
        #[case] name: &str,
        #[case] limit: &str,
        #[case] want: &str,
    ) {
        let mut document = typed_input("range", &[]);
        document.set_text_control_value(NODE_IN_TREE, "50", false);
        document.set_attribute(NODE_IN_TREE, name, limit).unwrap();

        assert_eq!(state_of_node(&document, NODE_IN_TREE).0, want);
        assert_eq!(published(&document).0, want);
    }

    #[test]
    fn a_value_attribute_change_of_a_range_sanitizes_its_value_on_the_new_step_base() {
        let mut document = typed_input("range", &[("step", "2"), ("value", "0")]);
        document.set_text_control_value(NODE_IN_TREE, "4", false);
        document.set_attribute(NODE_IN_TREE, "value", "1").unwrap();

        assert_eq!(state_of_node(&document, NODE_IN_TREE).0, "5");
    }

    #[test]
    fn a_range_with_no_text_state_reads_its_default_before_and_after_a_focus() {
        let mut document = typed_input("range", &[]);
        assert_eq!(document.text_control_value(NODE_IN_TREE), "50");

        document.begin_text_control_focus(NODE_IN_TREE);

        assert_eq!(document.text_control_value(NODE_IN_TREE), "50");
    }

    #[test]
    fn a_type_change_of_an_input_with_no_text_state_gives_the_default_of_the_new_type() {
        let mut document = typed_input("text", &[]);
        document
            .set_attribute(NODE_IN_TREE, "type", "range")
            .unwrap();

        assert_eq!(published(&document).0, "50");
    }

    #[test]
    fn a_limit_change_of_a_number_leaves_its_value() {
        let mut document = typed_input("number", &[]);
        document.set_text_control_value(NODE_IN_TREE, "50", false);
        document.set_attribute(NODE_IN_TREE, "min", "60").unwrap();

        assert_eq!(state_of_node(&document, NODE_IN_TREE).0, "50");
    }

    #[test]
    fn removing_the_type_sanitizes_the_value_as_text() {
        let mut document = typed_input("number", &[]);
        document.seed_text_control_value(NODE_IN_TREE, "1");
        document.remove_attribute(NODE_IN_TREE, "type").unwrap();

        assert_eq!(published(&document).0, "1");
    }

    #[rstest]
    #[case::set(&[], " a@b , c@d ", "a@b,c@d")]
    #[case::removed(&[("multiple", "")], "a@b , c@d", "a@b , c@d")]
    fn toggling_multiple_on_an_email_sanitizes_the_value(
        #[case] before: &[(&str, &str)],
        #[case] text: &str,
        #[case] want: &str,
    ) {
        let mut document = typed_input("email", before);
        document.seed_text_control_value(NODE_IN_TREE, text);
        if before.is_empty() {
            document
                .set_attribute(NODE_IN_TREE, "multiple", "")
                .unwrap();
        } else {
            document.remove_attribute(NODE_IN_TREE, "multiple").unwrap();
        }

        assert_eq!(published(&document).0, want);
    }

    #[rstest]
    #[case::same_type_rewritten("number", &[], "type", "NUMBER")]
    #[case::multiple_on_a_number("number", &[], "multiple", "")]
    #[case::multiple_rewritten_on_an_email("email", &[("multiple", "")], "multiple", "multiple")]
    fn a_write_that_keeps_the_state_leaves_the_typed_text(
        #[case] kind: &str,
        #[case] more: &[(&str, &str)],
        #[case] key: &str,
        #[case] value: &str,
    ) {
        let mut document = typed_input(kind, more);
        document.seed_text_control_value(NODE_IN_TREE, "");
        type_into(&mut document, NODE_IN_TREE, " a@b , c@d ");
        let before = published(&document);

        document.set_attribute(NODE_IN_TREE, key, value).unwrap();

        assert_eq!(published(&document), before);
    }

    /// A document whose `text` input has `minlength` 5, with `abc` typed and the type then set to
    /// `number`.
    fn typed_then_number() -> DocumentState {
        let mut document = typed_input("text", &[("minlength", "5")]);
        document.seed_text_control_value(NODE_IN_TREE, "");
        document.begin_text_control_focus(NODE_IN_TREE);
        type_into(&mut document, NODE_IN_TREE, "abc");
        document
            .set_attribute(NODE_IN_TREE, "type", "number")
            .unwrap();
        document
    }

    #[test]
    fn a_type_change_after_typing_publishes_no_user_edit() {
        let document = typed_then_number();

        assert_eq!(published(&document), (String::new(), false, false));
    }

    #[test]
    fn a_type_change_after_typing_leaves_no_undo_step() {
        let mut document = typed_then_number();

        undo(&mut document);

        assert_eq!(published(&document).0, "");
    }

    #[test]
    fn a_blur_after_a_type_change_sets_the_user_validity() {
        let mut document = typed_then_number();

        document.end_text_control_focus(NODE_IN_TREE);

        assert!(published(&document).2);
    }

    #[test]
    fn a_type_change_that_keeps_the_value_changes_nothing() {
        let mut document = typed_input("text", &[]);
        document.seed_text_control_value(NODE_IN_TREE, "");
        type_into(&mut document, NODE_IN_TREE, "1");
        document
            .set_attribute(NODE_IN_TREE, "type", "number")
            .unwrap();

        assert_eq!(published(&document), ("1".into(), true, false));
        undo(&mut document);
        assert_eq!(published(&document).0, "");
    }
}
