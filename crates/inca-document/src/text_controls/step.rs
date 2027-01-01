// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document that step the value of a number, date or range `input`.

use inca_node::form::{
    RangeMotion, StepCall, StepError, Stepped, range_moved, range_value_at, stepped_value,
};
use inca_node::{Direction, NodeId, directionality};

use super::selection::Source;
use crate::{DocumentState, TextControlState};

impl DocumentState {
    /// The value that the step `call` gives the `input` `node`, `None` when the step changes
    /// nothing.
    ///
    /// # Errors
    ///
    /// [`StepError::NotApplicable`] for a node with no step, and [`StepError::NoStep`] for
    /// `step="any"` unless a key asks.
    pub fn stepped_input(
        &self,
        node: NodeId,
        call: StepCall,
    ) -> Result<Option<Stepped>, StepError> {
        let element = self.tree.get(node).ok_or(StepError::NotApplicable)?;
        stepped_value(element, &self.text_control_value(node), call)
    }

    /// Writes the stepped value `text` into the `input` `node`, as a script write does. With
    /// `by_user` the write also counts as a step of the user, and a text that keeps the value
    /// writes nothing. Returns whether the value changed.
    pub fn write_stepped(&mut self, node: NodeId, text: &str, by_user: bool) -> bool {
        let before = self.text_control_value(node);
        if !by_user {
            self.set_text_control_value(node, text);
        } else if self.sanitized_value(node, text) != before {
            self.write_value(node, text, Source::Step, TextControlState::mark_edited);
        }
        self.text_control_value(node) != before
    }

    /// Steps the value of the `input` `node` as [`stepped_input`](Self::stepped_input) and
    /// [`write_stepped`](Self::write_stepped) do. Returns whether the value changed.
    ///
    /// # Errors
    ///
    /// The errors of [`stepped_input`](Self::stepped_input).
    pub fn step_input(
        &mut self,
        node: NodeId,
        call: StepCall,
        by_user: bool,
    ) -> Result<bool, StepError> {
        let stepped = self.stepped_input(node, call)?;
        Ok(stepped.is_some_and(|stepped| self.write_stepped(node, &stepped.text, by_user)))
    }

    /// Moves the value of the range `node` by `motion`, for the user. Returns whether the value
    /// changed.
    pub fn move_range(&mut self, node: NodeId, motion: RangeMotion) -> bool {
        let value = self.text_control_value(node);
        let rtl = directionality(&self.tree, node) == Direction::Rtl;
        let moved = self
            .tree
            .get(node)
            .and_then(|element| range_moved(element, &value, motion, rtl));
        moved.is_some_and(|text| self.write_stepped(node, &text, true))
    }

    /// Puts the value of the range `node` at `fraction` of its width from the left end, for the
    /// user. Returns whether the value changed.
    pub fn set_range_at(&mut self, node: NodeId, fraction: f64) -> bool {
        let fraction = if directionality(&self.tree, node) == Direction::Rtl {
            1.0 - fraction
        } else {
            fraction
        };
        let at = self
            .tree
            .get(node)
            .map(|element| range_value_at(element, fraction));
        at.is_some_and(|text| self.write_stepped(node, &text, true))
    }

    /// Ends a drag of the range `node` that was pressed at the value `pressed`. Returns whether a
    /// `change` is due, which gives the range its user validity and moves the baseline of the
    /// next `change` to the value.
    pub fn commit_range_drag(&mut self, node: NodeId, pressed: &str) -> bool {
        if self.text_control_value(node) == pressed {
            return false;
        }
        self.tree.set_user_validity(node, true);
        self.edit_text_control(node, TextControlState::commit);
        true
    }

    /// Makes `baseline` the value that the next `change` of the focused `node` compares with.
    pub fn set_change_baseline(&mut self, node: NodeId, baseline: &str) {
        self.edit_text_control(node, |state| state.rebase(baseline));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use inca_node::NodeId;
    use inca_node::form::{RangeMotion, StepCall};
    use rstest::rstest;

    use crate::DocumentState;
    use crate::tests::{page, type_into};

    const fn one_step(up: bool) -> StepCall {
        StepCall {
            up,
            n: 1,
            by_key: false,
        }
    }

    /// Whether the end of the focus of `id=x` in `markup` owes a `change`, gives the user
    /// validity, and leaves the value dirty, after `act` ran during the focus.
    fn blur_after(markup: &str, act: fn(&mut DocumentState, NodeId)) -> (bool, bool, bool) {
        let (mut document, ids) = page(markup);
        let node = ids["x"];
        document.begin_text_control_focus(node);

        act(&mut document, node);

        let change = document.end_text_control_focus(node);
        let validity = document
            .tree()
            .control_state(node)
            .is_some_and(inca_node::ControlState::has_user_validity);
        let dirty = document.text_control(node).unwrap().dirty();
        (change, validity, dirty)
    }

    #[rstest]
    #[case::range_kept("<input id=x type=range>", |d: &mut DocumentState, n| {
        assert!(!d.set_range_at(n, 0.5));
    }, (false, false, false))]
    #[case::range_moved_and_back("<input id=x type=range>", |d: &mut DocumentState, n| {
        assert!(d.set_range_at(n, 0.7));
        assert!(d.set_range_at(n, 0.5));
    }, (false, false, true))]
    #[case::number_up_and_down("<input id=x type=number value=1>", |d: &mut DocumentState, n| {
        assert_eq!(d.step_input(n, one_step(true), true), Ok(true));
        assert_eq!(d.step_input(n, one_step(false), true), Ok(true));
    }, (false, false, true))]
    #[case::one_step("<input id=x type=number value=1>", |d: &mut DocumentState, n| {
        assert_eq!(d.step_input(n, one_step(true), true), Ok(true));
    }, (true, true, true))]
    #[case::typed_and_stepped_back("<input id=x type=number value=1>", |d: &mut DocumentState, n| {
        d.select_text_control_bytes(n, 0, 1);
        type_into(d, n, "2");
        assert_eq!(d.step_input(n, one_step(false), true), Ok(true));
    }, (false, true, true))]
    #[case::stepped_and_reset("<input id=x type=number value=1>", |d: &mut DocumentState, n| {
        assert_eq!(d.step_input(n, one_step(true), true), Ok(true));
        d.reset_input(n);
    }, (false, false, false))]
    fn the_end_of_a_focus_reports_what_the_user_stepped(
        #[case] markup: &str,
        #[case] act: fn(&mut DocumentState, NodeId),
        #[case] want: (bool, bool, bool),
    ) {
        assert_eq!(blur_after(markup, act), want);
    }

    #[rstest]
    #[case::kept("50", (false, false, true))]
    #[case::moved("0", (true, true, false))]
    fn the_release_of_a_drag_compares_with_the_value_at_the_press(
        #[case] pressed: &str,
        #[case] want: (bool, bool, bool),
    ) {
        let (mut document, ids) = page("<input id=x type=range>");
        let node = ids["x"];
        document.begin_text_control_focus(node);
        document.set_range_at(node, 0.7);
        document.set_range_at(node, 0.5);
        document.set_change_baseline(node, "0");

        let due = document.commit_range_drag(node, pressed);

        let state = document.tree().control_state(node).unwrap();
        let valid = state.has_user_validity();
        // A release that fires nothing leaves the change for the blur.
        assert_eq!((due, valid, document.end_text_control_focus(node)), want);
    }

    #[test]
    fn a_reset_after_a_step_gives_no_user_validity_to_the_change_it_leaves() {
        let (mut document, ids) = page("<input id=x type=number value=1>");
        let node = ids["x"];
        document.set_text_control_value(node, "5");
        document.begin_text_control_focus(node);
        assert_eq!(document.step_input(node, one_step(true), true), Ok(true));

        document.reset_input(node);

        assert!(document.end_text_control_focus(node));
        let state = document.tree().control_state(node).unwrap();
        assert!(!state.has_user_validity());
    }

    #[test]
    fn a_position_on_an_rtl_range_counts_from_the_right() {
        let (mut document, ids) = page("<input id=x type=range dir=rtl>");

        document.set_range_at(ids["x"], 0.25);

        assert_eq!(document.text_control_value(ids["x"]), "75");
    }

    #[test]
    fn a_move_toward_the_right_end_of_an_rtl_range_lowers_the_value() {
        let (mut document, ids) = page("<input id=x type=range dir=rtl>");

        assert!(document.move_range(ids["x"], RangeMotion::Right));

        assert_eq!(document.text_control_value(ids["x"]), "49");
    }

    #[test]
    fn a_script_step_dirties_the_value_and_puts_the_caret_at_the_end() {
        let (mut document, ids) = page("<input id=x type=number value=9>");
        let node = ids["x"];
        let call = StepCall {
            up: true,
            n: 1,
            by_key: false,
        };

        assert_eq!(document.step_input(node, call, false), Ok(true));

        let state = document.text_control(node).unwrap();
        assert_eq!(
            (state.value(), state.caret(), state.dirty()),
            ("10", 2, true)
        );
    }
}
