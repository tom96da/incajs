// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The undo and redo of the text controls: the next step of the history and its application.

use inca_node::NodeId;
use inca_node::form::is_read_only_control;

use crate::text::{Effect, StepId, unchanged};
use crate::{DocumentState, Edit};

use super::selection::Source;

impl DocumentState {
    /// The edit that undoes the next step of the history, with the node and the id of the step.
    /// `None` without a step. The edit changes nothing when the node is `readonly` or disabled.
    #[must_use]
    pub fn undo_edit(&self) -> Option<(NodeId, StepId, Edit)> {
        self.history_edit(true)
    }

    /// The edit that redoes the next step of the history, as [`undo_edit`](Self::undo_edit)
    /// gives it for an undo.
    #[must_use]
    pub fn redo_edit(&self) -> Option<(NodeId, StepId, Edit)> {
        self.history_edit(false)
    }

    /// Whether `node` is `readonly` or a disabled control, so a user cannot change its text.
    fn read_only(&self, node: NodeId) -> bool {
        is_read_only_control(&self.tree, node)
    }

    /// The edit of the next undo or redo step, with its node and id.
    fn history_edit(&self, undo: bool) -> Option<(NodeId, StepId, Edit)> {
        let node = if undo {
            self.history.undo_node()
        } else {
            self.history.redo_node()
        }?;
        let (value, selection) = self
            .text_control(node)
            .map_or(("", 0..0), |state| (state.value(), state.selection()));
        let (node, id, edit) = if undo {
            self.history.undo_edit(value, selection.clone())
        } else {
            self.history.redo_edit(value, selection.clone())
        }?;
        if self.read_only(node) {
            return Some((node, id, unchanged(edit.input_type, selection)));
        }
        Some((node, id, edit))
    }

    /// Applies the undo or redo of the step `step`, when it is still the next one of `node`.
    pub(super) fn apply_history_edit(
        &mut self,
        node: NodeId,
        undo: bool,
        step: StepId,
        macos: bool,
    ) -> Option<Edit> {
        let (top, id, edit) = self.history_edit(undo)?;
        if top != node || id != step {
            return None;
        }
        let read_only = self.read_only(node);
        if undo {
            let (direction, effect) = self.history.took_undo(id)?;
            match effect {
                Effect::Live if !read_only => {
                    self.changed(node, Source::Edit, macos, |state| {
                        state.restore(&edit, direction);
                    });
                }
                Effect::InertUndo if !read_only => {
                    self.changed(node, Source::Edit, macos, |state| state.apply(&edit));
                }
                _ => {}
            }
        } else if self.history.took_redo(id)? == Effect::Live && !read_only {
            self.changed(node, Source::Edit, macos, |state| state.apply(&edit));
        }
        Some(edit)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::super::tests::{NODE, document_of, shown, state_of, state_of_node};
    use crate::tests::{NODE_IN_TREE, input_document, redo, type_into, undo};
    use crate::{Direction, InputType};
    use rstest::rstest;

    #[test]
    fn a_step_keeps_its_direction_through_undo_and_redo() {
        let mut document = document_of("abcd", 3, 1);
        type_into(&mut document, NODE, "x");

        undo(&mut document);
        assert_eq!(shown(&document), ("abcd", 1..3));
        assert_eq!(state_of(&document).direction(true), Direction::Backward);
        redo(&mut document);
        assert_eq!(shown(&document), ("axd", 2..2));
        assert_eq!(state_of(&document).direction(true), Direction::None);
    }

    #[test]
    fn undo_applies_nothing_for_a_step_forgotten_since_it_was_given() {
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "x");
        let (_, stale, edit) = document.undo_edit().unwrap();
        document.history.forget(NODE);
        type_into(&mut document, NODE, "z");

        let applied = document.apply_text_control_edit(NODE, &edit, Some(stale), false);

        assert_eq!(applied, None);
        assert_eq!(shown(&document), ("xz", 2..2));
    }

    #[test]
    fn undo_applies_nothing_to_a_node_other_than_the_one_of_the_step() {
        let other = NODE + 1;
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "x");
        let (_, id, edit) = document.undo_edit().unwrap();

        let applied = document.apply_text_control_edit(other, &edit, Some(id), false);

        assert_eq!(applied, None);
        assert_eq!(shown(&document), ("x", 1..1));
    }

    #[test]
    fn undo_derives_the_edit_again_from_the_step() {
        let mut document = document_of("", 0, 0);
        type_into(&mut document, NODE, "x");
        let (_, id, _) = document.undo_edit().unwrap();
        let stale = crate::text::unchanged(InputType::HistoryUndo, 0..0);

        let applied = document.apply_text_control_edit(NODE, &stale, Some(id), false);

        assert_eq!(applied.unwrap().range, 0..1);
        assert_eq!(shown(&document), ("", 0..0));
    }

    #[rstest]
    #[case::readonly("readonly")]
    #[case::disabled("disabled")]
    fn undo_of_a_step_of_a_read_only_node_moves_the_step_and_keeps_the_node(
        #[case] attribute: &str,
    ) {
        let mut document = crate::tests::inputs_document();
        document.seed_text_control_value(NODE_IN_TREE, "");
        document.seed_text_control_value(NODE, "");
        type_into(&mut document, NODE, "x");
        type_into(&mut document, NODE_IN_TREE, "aa");
        document.set_attribute(NODE_IN_TREE, attribute, "").unwrap();
        let before = state_of_node(&document, NODE_IN_TREE);

        let (node, _, edit) = document.undo_edit().unwrap();
        assert_eq!(
            (node, edit.range, edit.text.as_str()),
            (NODE_IN_TREE, 2..2, "")
        );
        assert_eq!(edit.selection, 2..2);
        assert_eq!(undo(&mut document), Some(NODE_IN_TREE));
        assert_eq!(state_of_node(&document, NODE_IN_TREE), before);
        assert_eq!(document.undo_edit().unwrap().0, NODE);

        document.remove_attribute(NODE_IN_TREE, attribute).unwrap();
        assert_eq!(redo(&mut document), Some(NODE_IN_TREE));
        assert_eq!(state_of_node(&document, NODE_IN_TREE).0, "aaaa");
    }

    #[rstest]
    #[case::readonly("readonly")]
    #[case::disabled("disabled")]
    fn redo_of_a_step_of_a_read_only_node_moves_the_step_back_and_keeps_the_node(
        #[case] attribute: &str,
    ) {
        let mut document = input_document("");
        type_into(&mut document, NODE_IN_TREE, "aa");
        undo(&mut document);
        document.set_attribute(NODE_IN_TREE, attribute, "").unwrap();
        let before = state_of_node(&document, NODE_IN_TREE);

        let (_, _, edit) = document.redo_edit().unwrap();
        assert_eq!(
            (edit.range, edit.text.as_str(), edit.selection),
            (0..0, "", 0..0)
        );
        assert_eq!(redo(&mut document), Some(NODE_IN_TREE));
        assert_eq!(state_of_node(&document, NODE_IN_TREE), before);

        document.remove_attribute(NODE_IN_TREE, attribute).unwrap();
        undo(&mut document);
        assert_eq!(state_of_node(&document, NODE_IN_TREE).0, "");
    }
}
