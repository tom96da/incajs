// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document on the submission and the reset of its forms. None of them fires
//! or queues an event.

use std::collections::HashSet;

use inca_node::form::{
    form_owner, is_invalid, no_validate, resettable_elements, submittable_elements,
};
use inca_node::{InsertArg, NodeId, Placement, VirtualNode};

use crate::{DocumentState, TextControlState, View};

/// The forms whose submission or reset is under way.
#[derive(Debug, Default)]
pub(crate) struct FormFlags {
    /// The forms that are firing the events of a submission.
    submitting: HashSet<NodeId>,
    /// The forms locked for reset.
    reset_locked: HashSet<NodeId>,
}

impl FormFlags {
    /// Drops the flags of a freed node.
    pub(crate) fn forget(&mut self, id: NodeId) {
        self.submitting.remove(&id);
        self.reset_locked.remove(&id);
    }
}

impl DocumentState {
    /// The submittable elements of `form`, in tree order, that are candidates for constraint
    /// validation and suffer from a constraint.
    #[must_use]
    pub fn invalid_controls(&self, form: NodeId) -> Vec<NodeId> {
        let mut controls = submittable_elements(&self.tree, form);
        controls.retain(|&id| is_invalid(&self.tree, id));
        controls
    }

    /// Starts the submission of `form` by `submitter`, a submit button or `form` itself: gives
    /// every control of the form its user validity and returns its invalid controls, none when
    /// the submission skips validation. [`Self::end_submission`] ends it.
    ///
    /// Returns `None` without a change for a form that is not connected or is already being
    /// submitted.
    pub fn begin_submission(&mut self, form: NodeId, submitter: NodeId) -> Option<Vec<NodeId>> {
        if !self.tree.is_connected(form) || !self.forms.submitting.insert(form) {
            return None;
        }
        for control in submittable_elements(&self.tree, form) {
            self.tree.set_user_validity(control, true);
        }
        Some(if no_validate(&self.tree, form, submitter) {
            Vec::new()
        } else {
            self.invalid_controls(form)
        })
    }

    /// Ends the submission that [`Self::begin_submission`] started.
    pub fn end_submission(&mut self, form: NodeId) {
        self.forms.submitting.remove(&form);
    }

    /// Locks `form` for reset. Returns `false` when it already is.
    pub fn lock_reset(&mut self, form: NodeId) -> bool {
        self.forms.reset_locked.insert(form)
    }

    /// Unlocks `form` after its reset.
    pub fn unlock_reset(&mut self, form: NodeId) {
        self.forms.reset_locked.remove(&form);
    }

    /// Runs the reset algorithm of each resettable element of `form`, in tree order. Returns the
    /// ids of the nodes that the reset took out of the tree.
    #[must_use]
    pub fn reset_controls(&mut self, view: &dyn View, form: NodeId) -> Vec<NodeId> {
        let mut removed = Vec::new();
        for id in resettable_elements(&self.tree, form) {
            // The reset of an `output` can take a later control out of the form.
            if form_owner(&self.tree, id) != Some(form) {
                continue;
            }
            match self.tree.get(id).map(VirtualNode::local_name) {
                Some("input") => self.reset_input(id),
                Some("textarea") => {
                    self.tree.set_user_validity(id, false);
                    self.edit_text_control(id, TextControlState::reset_flags);
                    let text = self.tree.child_text_content(id).unwrap_or_default();
                    self.set_clean_value(id, &text);
                }
                Some("select") => {
                    self.tree.set_user_validity(id, false);
                    self.tree.reset_select(id);
                }
                Some("output") => removed.extend(self.reset_output(view, id)),
                _ => {}
            }
        }
        removed
    }

    /// Replaces the children of the `output` `id` with one new text node that holds its text.
    /// Returns the ids of the replaced children.
    fn reset_output(&mut self, view: &dyn View, id: NodeId) -> Vec<NodeId> {
        let text = self.tree.text_content(id).unwrap_or_default();
        let nodes = (!text.is_empty()).then_some(InsertArg::Text(text));
        // The only failure left is a tree with no free node id, which keeps the children.
        self.insert_nodes(view, id, Placement::ReplaceChildren, nodes.as_slice())
            .ok()
            .flatten()
            .map_or_else(Vec::new, |inserted| inserted.removed)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::Direction;
    use crate::tests::{RecordingView, page};

    /// Whether each of the controls `ids` has user validity.
    fn user_validity<const N: usize>(document: &DocumentState, ids: [NodeId; N]) -> [bool; N] {
        ids.map(|id| {
            document
                .tree()
                .control_state(id)
                .is_some_and(inca_node::tree::ControlState::has_user_validity)
        })
    }

    #[test]
    fn a_disconnected_form_is_not_submitted() {
        let mut document = DocumentState::default();
        let form = document.create_node("form").unwrap();

        assert_eq!(document.begin_submission(form, form), None);
    }

    #[test]
    fn a_form_being_submitted_is_not_submitted_again() {
        let (mut document, ids) = page("<form id=f></form>");
        let form = ids["f"];
        assert_eq!(document.begin_submission(form, form), Some(Vec::new()));

        assert_eq!(document.begin_submission(form, form), None);
        document.end_submission(form);
        assert_eq!(document.begin_submission(form, form), Some(Vec::new()));
    }

    #[test]
    fn a_submission_gives_the_controls_of_the_form_their_user_validity() {
        let (mut document, ids) = page(
            "<form id=f><input id=a><textarea id=b></textarea><select id=c></select>\
             <button id=d></button></form><form><input id=e></form>",
        );
        let all = ["a", "b", "c", "d", "e"].map(|id| ids[id]);

        document.begin_submission(ids["f"], ids["f"]);

        assert_eq!(
            user_validity(&document, all),
            [true, true, true, true, false]
        );
    }

    #[test]
    fn a_submission_lists_the_invalid_controls_in_tree_order() {
        let (mut document, ids) = page(
            "<form id=f><input id=a required><input id=b><textarea id=c required></textarea>\
             <input id=d required disabled></form>",
        );

        let invalid = document.begin_submission(ids["f"], ids["f"]);

        assert_eq!(invalid, Some(vec![ids["a"], ids["c"]]));
    }

    #[test]
    fn a_submission_that_skips_validation_lists_no_control() {
        let (mut document, ids) = page("<form id=f novalidate><input required></form>");

        assert_eq!(
            document.begin_submission(ids["f"], ids["f"]),
            Some(Vec::new())
        );
    }

    #[test]
    fn a_locked_form_refuses_a_second_lock_until_it_is_unlocked() {
        let (mut document, ids) = page("<form id=f></form>");
        let form = ids["f"];

        assert!(document.lock_reset(form));
        assert!(!document.lock_reset(form));
        document.unlock_reset(form);
        assert!(document.lock_reset(form));
    }

    #[test]
    fn a_freed_form_leaves_both_flags() {
        let (mut document, ids) = page("<form id=f></form><div id=d></div>");
        let form = ids["f"];
        document.begin_submission(form, form);
        document.lock_reset(form);
        let mut view = RecordingView::default();

        let _released = document.destroy_node(&mut view, ids["d"]);
        assert_eq!(document.forms.submitting.len(), 1);
        assert_eq!(document.forms.reset_locked.len(), 1);

        let _released = document.destroy_node(&mut view, form);
        assert!(document.forms.submitting.is_empty());
        assert!(document.forms.reset_locked.is_empty());
    }

    #[test]
    fn a_reset_reaches_the_inputs_of_the_form_alone() {
        let (mut document, ids) = page(
            "<form id=f><input id=a type=checkbox></form><form><input id=b type=checkbox></form>",
        );
        for id in ["a", "b"] {
            document.set_checkedness(ids[id], true);
        }

        let _removed = document.reset_controls(&RecordingView::default(), ids["f"]);

        assert!(!document.tree().checkedness(ids["a"]));
        assert!(document.tree().checkedness(ids["b"]));
    }

    #[test]
    fn a_reset_gives_a_textarea_its_child_text_and_keeps_the_selection_direction() {
        let (mut document, ids) = page("<form id=f><textarea id=t>ab</textarea></form>");
        let id = ids["t"];
        document.set_text_control_value(id, "hello");
        document.edit_text_control(id, |state| state.select(2, 1));
        document.take_selection_events();

        let _removed = document.reset_controls(&RecordingView::default(), ids["f"]);

        let state = document.text_control(id).unwrap();
        assert_eq!(state.value(), "ab");
        assert_eq!(state.selection(), 1..2);
        assert_eq!(state.stored_direction(), Direction::Backward);
        assert!(!state.dirty());
        assert_eq!(document.take_selection_events(), vec![]);
    }

    #[test]
    fn a_reset_gives_a_select_the_options_of_its_selected_attributes() {
        let (mut document, ids) =
            page("<form id=f><select id=s><option id=a><option id=b selected></select></form>");
        document.set_select_value(ids["s"], "none");

        let _removed = document.reset_controls(&RecordingView::default(), ids["f"]);

        assert!(document.tree().selectedness(ids["b"]));
        assert!(!document.tree().has_dirty_checkedness(ids["b"]));
    }

    #[test]
    fn a_reset_ends_the_user_validity_of_every_control() {
        let (mut document, ids) =
            page("<form id=f><input id=a><textarea id=b></textarea><select id=c></select></form>");
        let all = ["a", "b", "c"].map(|id| ids[id]);
        for id in all {
            document.tree.set_user_validity(id, true);
        }

        let _removed = document.reset_controls(&RecordingView::default(), ids["f"]);

        assert_eq!(user_validity(&document, all), [false, false, false]);
    }

    #[test]
    fn a_reset_replaces_the_children_of_an_output_with_one_new_text_node() {
        let (mut document, ids) = page("<form id=f><output id=o>a<b>b</b></output></form>");
        let children =
            |document: &DocumentState| document.tree().get(ids["o"]).unwrap().children().to_vec();
        let view = RecordingView::default();

        let _removed = document.reset_controls(&view, ids["f"]);
        let first = children(&document);
        let _removed = document.reset_controls(&view, ids["f"]);
        let second = children(&document);

        assert_eq!((first.len(), second.len()), (1, 1));
        assert_ne!(first, second);
        assert_eq!(document.tree().text_content(ids["o"]).unwrap(), "ab");
    }

    #[test]
    fn a_reset_returns_the_children_it_takes_out_of_an_output() {
        let (mut document, ids) = page("<form id=f><output id=o><b id=b></b></output></form>");

        let removed = document.reset_controls(&RecordingView::default(), ids["f"]);

        assert_eq!(removed, [ids["b"]]);
    }

    #[test]
    fn a_reset_leaves_an_output_with_no_text_without_a_child() {
        let (mut document, ids) = page("<form id=f><output id=o><br></output></form>");

        let _removed = document.reset_controls(&RecordingView::default(), ids["f"]);

        assert_eq!(document.tree().get(ids["o"]).unwrap().children(), []);
    }

    #[test]
    fn a_reset_passes_over_a_control_that_an_output_reset_removed() {
        let (mut document, ids) =
            page("<form id=f><output><input id=a type=checkbox></output></form>");
        document.set_checkedness(ids["a"], true);

        let _removed = document.reset_controls(&RecordingView::default(), ids["f"]);

        assert!(document.tree().checkedness(ids["a"]));
    }
}
