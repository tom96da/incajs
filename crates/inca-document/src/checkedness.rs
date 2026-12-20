// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document on the checkedness of its `input`s. None of them fires or queues
//! an event.

use inca_node::NodeId;
use inca_node::form::{InputKind, input_kind, radio_group};

use crate::{DocumentState, TextControlState};

/// What the activation of a checkbox or a radio button changed, for
/// [`DocumentState::cancel_input_activation`] to put back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreActivation {
    /// The checkedness before the activation.
    checked: bool,
    /// The indeterminateness before the activation.
    indeterminate: bool,
    /// The checked member of the radio button group before the activation, none for a checkbox.
    previous: Option<NodeId>,
}

impl PreActivation {
    /// Whether the `input` was checked before the activation.
    pub(crate) const fn was_checked(self) -> bool {
        self.checked
    }
}

impl DocumentState {
    /// Sets the checkedness of the `input` `node` for a script write, and its dirty checkedness
    /// flag. Checking a radio button unchecks the rest of its group.
    pub fn set_checkedness(&mut self, node: NodeId, checked: bool) {
        self.tree.set_checkedness(node, checked, true);
    }

    /// Sets the indeterminateness of the `input` `node`.
    pub fn set_indeterminate(&mut self, node: NodeId, indeterminate: bool) {
        self.tree.set_indeterminate(node, indeterminate);
    }

    /// Changes the `input` `node` as an activation does before its `click` event: a checkbox flips
    /// and stops being indeterminate, and a radio button becomes checked. `user` says that the
    /// user started the activation, which sets the dirty checkedness flag.
    ///
    /// Returns what [`cancel_input_activation`](Self::cancel_input_activation) needs, `None` for a
    /// node that is no checkbox or radio button.
    pub fn pre_activate_input(&mut self, node: NodeId, user: bool) -> Option<PreActivation> {
        let input = self.tree.get(node).filter(|node| node.is_html("input"))?;
        let kind = input_kind(input);
        if !matches!(kind, InputKind::Checkbox | InputKind::Radio) {
            return None;
        }
        let saved = PreActivation {
            checked: self.tree.checkedness(node),
            indeterminate: self.tree.indeterminate(node),
            previous: (kind == InputKind::Radio)
                .then(|| {
                    radio_group(&self.tree, node)
                        .into_iter()
                        .find(|&member| self.tree.checkedness(member))
                })
                .flatten(),
        };
        if kind == InputKind::Checkbox {
            self.tree.set_checkedness(node, !saved.checked, user);
            self.tree.set_indeterminate(node, false);
        } else {
            self.tree.set_checkedness(node, true, user);
        }
        Some(saved)
    }

    /// Puts back what [`pre_activate_input`](Self::pre_activate_input) changed on the `input`
    /// `node`, for a canceled `click` event. What it puts back depends on the type the `input` has
    /// now, whatever it had when the activation began: a checkbox takes its checkedness and
    /// indeterminateness back, and a radio button whose previous checked member left its group, or
    /// that had none, becomes unchecked. An `input` of another type keeps what the activation left.
    pub fn cancel_input_activation(&mut self, node: NodeId, before: PreActivation) {
        let kind = self
            .tree
            .get(node)
            .filter(|node| node.is_html("input"))
            .map(input_kind);
        match kind {
            Some(InputKind::Checkbox) => {
                self.tree.set_checkedness(node, before.checked, false);
                self.tree.set_indeterminate(node, before.indeterminate);
            }
            Some(InputKind::Radio) => {
                let group = radio_group(&self.tree, node);
                match before.previous.filter(|previous| group.contains(previous)) {
                    Some(previous) => self.tree.set_checkedness(previous, true, false),
                    None => self.tree.set_checkedness(node, false, false),
                };
            }
            _ => {}
        }
    }

    /// Resets the `input` `node` as the reset of its form does: the value and the checkedness go
    /// back to what its `value` and `checked` attributes give, and its dirty flags and user
    /// validity are cleared. The indeterminateness stays.
    pub fn reset_input(&mut self, node: NodeId) {
        self.tree.set_user_validity(node, false);
        self.edit_text_control(node, TextControlState::reset_flags);
        self.apply_default_value(node);
        self.tree.reset_checkedness(node);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use inca_node::form::is_valid;
    use rstest::rstest;

    use super::*;
    use crate::Unit;
    use crate::tests::{page, type_into};

    /// Whether each of the elements `ids` is checked.
    fn checked<const N: usize>(document: &DocumentState, ids: [NodeId; N]) -> [bool; N] {
        ids.map(|id| document.tree().checkedness(id))
    }

    /// Two radio buttons `a` and `b` of one group, with `a` checked.
    fn radios() -> (DocumentState, NodeId, NodeId) {
        let (document, ids) = page(
            "<input id=a type=radio name=g checked>\
             <input id=b type=radio name=g>",
        );
        (document, ids["a"], ids["b"])
    }

    #[test]
    fn a_reset_gives_the_value_attribute_sanitized_by_the_type() {
        let (mut document, ids) = page(r#"<input id=t type=email value=" a@b ">"#);
        document.set_input_value(ids["t"], "c@d").unwrap();

        document.reset_input(ids["t"]);

        assert_eq!(document.input_value(ids["t"]), "a@b");
    }

    #[test]
    fn a_reset_clears_the_dirty_value_flag() {
        let (mut document, ids) = page("<input id=t value=a>");
        document.set_input_value(ids["t"], "b").unwrap();

        document.reset_input(ids["t"]);
        document.set_attribute(ids["t"], "value", "c").unwrap();

        assert_eq!(document.input_value(ids["t"]), "c");
    }

    #[rstest]
    #[case::to_checked("<input id=t type=checkbox checked>", true)]
    #[case::to_unchecked("<input id=t type=checkbox>", false)]
    fn a_reset_gives_the_checkedness_of_the_checked_attribute(
        #[case] markup: &str,
        #[case] want: bool,
    ) {
        let (mut document, ids) = page(markup);
        document.set_checkedness(ids["t"], !want);

        document.reset_input(ids["t"]);

        assert_eq!(document.tree().checkedness(ids["t"]), want);
        assert!(!document.tree().has_dirty_checkedness(ids["t"]));
    }

    #[test]
    fn a_reset_clears_the_user_validity() {
        let (mut document, ids) = page("<input id=t>");
        document.tree.set_user_validity(ids["t"], true);

        document.reset_input(ids["t"]);

        let control = document.tree().control_state(ids["t"]).unwrap();
        assert!(!control.has_user_validity());
    }

    #[test]
    fn a_reset_keeps_the_indeterminateness() {
        let (mut document, ids) = page("<input id=t type=checkbox>");
        document.set_indeterminate(ids["t"], true);

        document.reset_input(ids["t"]);

        assert!(document.tree().indeterminate(ids["t"]));
    }

    #[test]
    fn a_reset_of_a_checked_radio_unchecks_the_rest_of_its_group() {
        let (mut document, a, b) = radios();
        document.set_checkedness(b, true);

        document.reset_input(a);

        assert_eq!(checked(&document, [a, b]), [true, false]);
    }

    #[test]
    fn a_reset_ends_the_length_error_of_an_edited_input() {
        let (mut document, ids) = page("<input id=t minlength=5 value=abc>");
        let id = ids["t"];
        type_into(&mut document, id, "x");
        let edit = document
            .text_control(id)
            .unwrap()
            .delete(false, Unit::Grapheme);
        document.apply_text_control_edit(id, &edit, None);
        assert!(!is_valid(document.tree(), id));

        document.reset_input(id);

        assert_eq!(document.input_value(id), "abc");
        assert!(is_valid(document.tree(), id));
    }

    /// Resets the empty `textarea` `node` by the steps its form's reset runs.
    fn reset_text_area(document: &mut DocumentState, node: NodeId) {
        document.tree.set_user_validity(node, false);
        document.edit_text_control(node, TextControlState::reset_flags);
        document.set_clean_value(node, "");
    }

    type Reset = fn(&mut DocumentState, NodeId);

    /// The `change` and the user validity of the text control `t` of `markup` when its focus ends,
    /// after it took focus holding `value`, got `x` typed, was reset and got `after` typed.
    fn blur_after_reset(
        markup: &str,
        reset: Reset,
        value: &str,
        after: Option<&str>,
    ) -> (bool, bool) {
        let (mut document, ids) = page(markup);
        let id = ids["t"];
        document.seed_text_control_value(id, value);
        document.begin_text_control_focus(id);
        type_into(&mut document, id, "x");

        reset(&mut document, id);
        if let Some(text) = after {
            type_into(&mut document, id, text);
        }

        let change = document.end_text_control_focus(id);
        let control = document.tree().control_state(id).unwrap();
        (change, control.has_user_validity())
    }

    #[rstest]
    #[case::unedited_after("", None, (false, false))]
    #[case::edited_after("", Some("y"), (true, true))]
    #[case::other_value_at_focus("hello", None, (true, false))]
    fn a_blur_after_a_reset_of_a_focused_control_reports_what_followed_it(
        #[values(
            ("<input id=t>", DocumentState::reset_input as Reset),
            ("<textarea id=t></textarea>", reset_text_area as Reset)
        )]
        control: (&str, Reset),
        #[case] value: &str,
        #[case] after: Option<&str>,
        #[case] want: (bool, bool),
    ) {
        let (markup, reset) = control;
        assert_eq!(blur_after_reset(markup, reset, value, after), want);
    }

    #[rstest]
    #[case::to_checked("<input id=t type=checkbox>", true)]
    #[case::to_unchecked("<input id=t type=checkbox checked>", false)]
    fn pre_activating_a_checkbox_flips_it(#[case] markup: &str, #[case] want: bool) {
        let (mut document, ids) = page(markup);

        document.pre_activate_input(ids["t"], true);

        assert_eq!(document.tree().checkedness(ids["t"]), want);
    }

    #[test]
    fn pre_activating_an_indeterminate_checkbox_clears_the_indeterminateness() {
        let (mut document, ids) = page("<input id=t type=checkbox>");
        let id = ids["t"];
        document.set_indeterminate(id, true);

        document.pre_activate_input(id, true);

        assert!(!document.tree().indeterminate(id));
    }

    #[rstest]
    #[case::unchecked("<input id=t type=checkbox>", false)]
    #[case::checked("<input id=t type=checkbox checked>", true)]
    fn canceling_the_activation_of_a_checkbox_restores_both_states(
        #[case] markup: &str,
        #[case] want: bool,
    ) {
        let (mut document, ids) = page(markup);
        let id = ids["t"];
        document.set_indeterminate(id, true);
        let before = document.pre_activate_input(id, true).unwrap();

        document.cancel_input_activation(id, before);

        assert_eq!(document.tree().checkedness(id), want);
        assert!(document.tree().indeterminate(id));
    }

    #[test]
    fn pre_activating_a_radio_moves_the_checkedness_of_its_group_to_it() {
        let (mut document, a, b) = radios();

        document.pre_activate_input(b, true);

        assert_eq!(checked(&document, [a, b]), [false, true]);
    }

    #[test]
    fn canceling_the_activation_of_a_radio_checks_the_previous_one_again() {
        let (mut document, a, b) = radios();
        let before = document.pre_activate_input(b, true).unwrap();

        document.cancel_input_activation(b, before);

        assert_eq!(checked(&document, [a, b]), [true, false]);
    }

    #[test]
    fn canceling_after_the_previous_radio_left_the_group_unchecks_the_radio() {
        let (mut document, a, b) = radios();
        let before = document.pre_activate_input(b, true).unwrap();
        document.set_attribute(a, "name", "h").unwrap();

        document.cancel_input_activation(b, before);

        assert_eq!(checked(&document, [a, b]), [false, false]);
    }

    #[test]
    fn canceling_with_no_previous_radio_unchecks_the_radio() {
        let (mut document, ids) = page("<input id=t type=radio name=g>");
        let id = ids["t"];
        let before = document.pre_activate_input(id, true).unwrap();

        document.cancel_input_activation(id, before);

        assert!(!document.tree().checkedness(id));
    }

    #[rstest]
    #[case::checkbox_to_text("<input id=t type=checkbox>", "text", true)]
    #[case::checkbox_to_radio("<input id=t type=checkbox>", "radio", false)]
    #[case::radio_to_text("<input id=t type=radio name=g>", "text", true)]
    #[case::radio_to_checkbox_unchecked_before("<input id=t type=radio name=g>", "checkbox", false)]
    #[case::radio_to_checkbox_checked_before(
        "<input id=t type=radio name=g checked>",
        "checkbox",
        true
    )]
    fn canceling_follows_the_type_the_input_has_by_then(
        #[case] markup: &str,
        #[case] type_after: &str,
        #[case] want: bool,
    ) {
        let (mut document, ids) = page(markup);
        let id = ids["t"];
        let before = document.pre_activate_input(id, true).unwrap();
        document.set_attribute(id, "type", type_after).unwrap();

        document.cancel_input_activation(id, before);

        assert_eq!(document.tree().checkedness(id), want);
    }

    #[test]
    fn canceling_after_a_checkbox_became_text_keeps_it_not_indeterminate() {
        let (mut document, ids) = page("<input id=t type=checkbox>");
        let id = ids["t"];
        document.set_indeterminate(id, true);
        let before = document.pre_activate_input(id, true).unwrap();
        document.set_attribute(id, "type", "text").unwrap();

        document.cancel_input_activation(id, before);

        assert!(!document.tree().indeterminate(id));
    }

    #[test]
    fn canceling_restores_the_indeterminateness_of_a_radio_that_became_a_checkbox() {
        let (mut document, ids) = page("<input id=t type=radio name=g>");
        let id = ids["t"];
        let before = document.pre_activate_input(id, true).unwrap();
        document.set_attribute(id, "type", "checkbox").unwrap();
        document.set_indeterminate(id, true);

        document.cancel_input_activation(id, before);

        assert!(!document.tree().indeterminate(id));
    }

    #[rstest]
    #[case::checkbox_by_user("<input id=t type=checkbox>", true)]
    #[case::checkbox_by_script("<input id=t type=checkbox>", false)]
    #[case::radio_by_user("<input id=t type=radio>", true)]
    #[case::radio_by_script("<input id=t type=radio>", false)]
    fn only_a_user_activation_sets_the_dirty_checkedness_flag(
        #[case] markup: &str,
        #[case] user: bool,
    ) {
        let (mut document, ids) = page(markup);

        document.pre_activate_input(ids["t"], user);

        assert_eq!(document.tree().has_dirty_checkedness(ids["t"]), user);
    }

    #[rstest]
    #[case::text_input("<input id=t>")]
    #[case::not_an_input("<div id=t type=checkbox></div>")]
    fn pre_activating_another_element_changes_nothing(#[case] markup: &str) {
        let (mut document, ids) = page(markup);

        assert_eq!(document.pre_activate_input(ids["t"], true), None);
        assert_eq!(document.tree().control_state(ids["t"]), None);
    }
}
