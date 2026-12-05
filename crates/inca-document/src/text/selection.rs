// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The direction of the selection of a text control.

use std::cmp::Ordering;

use super::state::TextControlState;

/// Which end of the selection the caret sits at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Direction {
    /// The selection has no direction: a caret, or a selection that an edit or a value write left.
    #[default]
    None,
    /// The caret sits at the end of the selection.
    Forward,
    /// The caret sits at the start of the selection.
    Backward,
}

impl Direction {
    /// The direction of a selection that runs from `anchor` to `focus`.
    pub(super) fn between(anchor: usize, focus: usize) -> Self {
        match focus.cmp(&anchor) {
            Ordering::Less => Self::Backward,
            Ordering::Equal => Self::None,
            Ordering::Greater => Self::Forward,
        }
    }
}

impl TextControlState {
    /// Whether the caret sits at the start of the selection.
    #[must_use]
    pub fn reversed(&self) -> bool {
        self.direction == Direction::Backward
    }

    /// The direction of the selection. Where `macos` does not hold, no direction reads as
    /// forward.
    #[must_use]
    pub fn direction(&self, macos: bool) -> Direction {
        match self.direction {
            Direction::None if !macos => Direction::Forward,
            direction => direction,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::InputType;
    use crate::tests::at;
    use rstest::rstest;

    #[rstest]
    #[case::new_state(TextControlState::default())]
    #[case::after_an_edit({
        let mut state = at("abc", 0..2, true);
        state.apply(&state.insert("x", InputType::InsertText).unwrap());
        state
    })]
    fn a_state_stores_no_direction_before_a_selection_move(#[case] state: TextControlState) {
        assert_eq!(state.direction, Direction::None);
    }

    #[rstest]
    #[case::backward(Direction::Backward, true)]
    #[case::forward(Direction::Forward, false)]
    #[case::none(Direction::None, false)]
    fn reversed_holds_for_a_backward_selection_only(
        #[case] direction: Direction,
        #[case] want: bool,
    ) {
        let state = TextControlState {
            direction,
            ..TextControlState::default()
        };
        assert_eq!(state.reversed(), want);
    }

    #[rstest]
    #[case::none_off_macos(Direction::None, false, Direction::Forward)]
    #[case::none_on_macos(Direction::None, true, Direction::None)]
    #[case::forward_on_macos(Direction::Forward, true, Direction::Forward)]
    #[case::backward_off_macos(Direction::Backward, false, Direction::Backward)]
    fn direction_reads_none_as_forward_off_macos(
        #[case] stored: Direction,
        #[case] macos: bool,
        #[case] want: Direction,
    ) {
        let state = TextControlState {
            direction: stored,
            ..TextControlState::default()
        };
        assert_eq!(state.direction(macos), want);
    }
}
