// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `maxlength` limit of the edits that a user makes to a text control.

use inca_node::input_text::length_limit_applies;
use inca_node::tree::parse_non_negative_saturating;
use inca_node::{AttributeValue, NodeId};

use crate::{DocumentState, Edit, TextControlState};

impl DocumentState {
    /// The maximum value length of the text control `node` in UTF-16 units, from its `maxlength`
    /// attribute. `None` when the attribute is missing or invalid, or when `node` is an `input` of
    /// a type that takes no `maxlength`.
    #[must_use]
    pub fn max_length(&self, node: NodeId) -> Option<u32> {
        let node = self.tree.get(node)?;
        let kind = node.attributes().get("type").map(AttributeValue::text);
        if node.is_html("input") && !length_limit_applies(kind.as_deref()) {
            return None;
        }
        let value = node.attributes().get("maxlength")?.text();
        parse_non_negative_saturating(&value)
    }

    /// `edit` cut to the `maxlength` of `node`, `None` when it is refused. Every edit is
    /// returned as it is when `node` has no limit.
    pub(super) fn limit_edit(&self, node: NodeId, edit: &Edit) -> Option<Edit> {
        let Some(max) = self.max_length(node) else {
            return Some(edit.clone());
        };
        let value = self.text_control(node).map_or("", TextControlState::value);
        edit.limited(value, max)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::ops::Range;

    use rstest::rstest;

    use super::*;
    use crate::tests::undo;
    use crate::{Direction, InputType, SelectionMode};

    /// The id the first created node of a standard document gets.
    const NODE_IN_TREE: NodeId = 4;

    /// A document with an `input` that holds `text`.
    fn input_document(text: &str) -> DocumentState {
        let mut tree = crate::new_document_tree();
        let id = tree.create_node("input").unwrap();
        assert_eq!(id, NODE_IN_TREE);
        let mut document = DocumentState::from_tree(tree);
        document.seed_text_control_value(id, text);
        document
    }

    /// An `input` that holds `text` with its caret at the end and `maxlength` set to `max`.
    fn limited_document(text: &str, max: &str) -> DocumentState {
        let mut document = input_document(text);
        document
            .set_attribute(NODE_IN_TREE, "maxlength", max)
            .unwrap();
        document
    }

    /// Types `text` into the `input` of `limited_document`. Returns the applied edit.
    fn type_limited(document: &mut DocumentState, text: &str) -> Option<Edit> {
        let edit = state_of_node_in_tree(document)
            .insert(text, InputType::InsertText)
            .unwrap();
        document.apply_text_control_edit(NODE_IN_TREE, &edit, None, false)
    }

    fn shown(document: &DocumentState) -> (String, Range<usize>, Direction) {
        let state = state_of_node_in_tree(document);
        (
            state.value().to_owned(),
            state.selection(),
            state.direction(true),
        )
    }

    fn state_of_node_in_tree(document: &DocumentState) -> &TextControlState {
        document.text_control(NODE_IN_TREE).unwrap()
    }

    #[test]
    fn an_insertion_over_the_maxlength_is_cut_applied_and_recorded() {
        let mut document = limited_document("ab", "4");

        let applied = type_limited(&mut document, "cdef").unwrap();

        assert_eq!(applied.text, "cd");
        assert_eq!(applied.data.as_deref(), Some("cdef"));
        assert_eq!(shown(&document), ("abcd".to_owned(), 4..4, Direction::None));
        assert_eq!(undo(&mut document), Some(NODE_IN_TREE));
        assert_eq!(state_of_node_in_tree(&document).value(), "ab");
    }

    #[test]
    fn an_insertion_with_no_room_is_refused_and_leaves_value_selection_and_history() {
        let mut document = limited_document("abcd", "4");
        document.take_selection_events();

        assert_eq!(type_limited(&mut document, "x"), None);

        assert_eq!(shown(&document), ("abcd".to_owned(), 4..4, Direction::None));
        assert_eq!(undo(&mut document), None);
        assert_eq!(document.take_selection_events(), []);
    }

    #[test]
    fn an_insertion_over_a_selection_with_no_room_removes_the_selection_and_is_recorded() {
        let mut document = limited_document("abcdef", "4");
        document.select_text_control_bytes(NODE_IN_TREE, 1..3, false);
        document.take_selection_events();

        let applied = type_limited(&mut document, "x").unwrap();

        assert_eq!(
            (applied.text.as_str(), applied.data.as_deref()),
            ("", Some("x"))
        );
        assert_eq!(shown(&document), ("adef".to_owned(), 1..1, Direction::None));
        assert_eq!(
            document.take_selection_events(),
            [(NODE_IN_TREE, "selectionchange")]
        );
        assert_eq!(undo(&mut document), Some(NODE_IN_TREE));
        assert_eq!(state_of_node_in_tree(&document).value(), "abcdef");
    }

    #[test]
    fn a_commit_with_no_room_leaves_the_value_before_the_marked_text_and_one_empty_step() {
        let mut document = limited_document("abcd", "4");
        let mark = state_of_node_in_tree(&document).compose(None, "x", None);
        document.apply_text_control_edit(NODE_IN_TREE, &mark, None, false);
        assert_eq!(state_of_node_in_tree(&document).value(), "abcdx");
        let commit = state_of_node_in_tree(&document).replace(None, "x").unwrap();

        let applied = document
            .apply_text_control_edit(NODE_IN_TREE, &commit, None, false)
            .unwrap();

        assert_eq!(applied.text, "");
        assert_eq!(shown(&document), ("abcd".to_owned(), 4..4, Direction::None));
        assert_eq!(state_of_node_in_tree(&document).composition(), None);
        let (_, _, empty) = document.undo_edit().unwrap();
        assert_eq!((empty.range, empty.text), (4..4, String::new()));
    }

    #[rstest]
    #[case::missing(None)]
    #[case::negative(Some("-1"))]
    #[case::not_a_number(Some("abc"))]
    fn a_missing_or_invalid_maxlength_limits_nothing(#[case] max: Option<&str>) {
        let mut document = input_document("abcd");
        if let Some(max) = max {
            document
                .set_attribute(NODE_IN_TREE, "maxlength", max)
                .unwrap();
        }

        assert_eq!(document.max_length(NODE_IN_TREE), None);
        assert!(type_limited(&mut document, "x").is_some());
        assert_eq!(state_of_node_in_tree(&document).value(), "abcdx");
    }

    #[rstest]
    #[case::number("number", None, "cdef")]
    #[case::date("date", None, "cdef")]
    #[case::email("email", Some(2), "cd")]
    #[case::uppercase_text("TEXT", Some(2), "cd")]
    fn maxlength_limits_only_the_input_types_it_applies_to(
        #[case] kind: &str,
        #[case] want: Option<u32>,
        #[case] typed: &str,
    ) {
        let mut document = limited_document("", "2");
        document.set_attribute(NODE_IN_TREE, "type", kind).unwrap();

        assert_eq!(document.max_length(NODE_IN_TREE), want);
        type_limited(&mut document, "cdef");
        assert_eq!(state_of_node_in_tree(&document).value(), typed);
    }

    #[test]
    fn a_script_write_and_a_range_text_are_never_limited() {
        let mut document = limited_document("ab", "4");

        document.set_text_control_value(NODE_IN_TREE, "abcdef", false);
        assert_eq!(state_of_node_in_tree(&document).value(), "abcdef");
        document
            .set_text_control_range_text(
                NODE_IN_TREE,
                "xyz",
                Some((0, 1)),
                SelectionMode::End,
                false,
            )
            .unwrap();

        assert_eq!(state_of_node_in_tree(&document).value(), "xyzbcdef");
    }
}
