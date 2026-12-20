// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The caret motions of a text control.

use unicode_segmentation::UnicodeSegmentation;

use super::selection::Direction;
use super::state::TextControlState;
use super::word::Words;
use crate::platform;

/// A caret move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Back,
    Forward,
    Start,
    End,
    /// To the stop before the caret, also from a selection.
    WordBack(Words),
    /// To the stop after the caret, also from a selection.
    WordForward(Words),
    /// To the start of a row, as `Start` goes to the start of the text.
    RowStart(usize),
    /// To the end of a row, as `End` goes to the end of the text. `upstream` tells that the caret
    /// is drawn at the end of a soft row and not at the start of the next one.
    RowEnd {
        at: usize,
        upstream: bool,
    },
    /// To a target that the caller computed from the rows. Without `extend` the selection
    /// collapses at it.
    To(usize),
}

impl TextControlState {
    /// The start of the grapheme after `from` going `forward`, else before
    /// it, else the end of the text or 0.
    #[must_use]
    pub fn step(&self, from: usize, forward: bool) -> usize {
        let mut starts = self.value.grapheme_indices(true).map(|(at, _)| at);
        if forward {
            starts.find(|&at| at > from).unwrap_or(self.value.len())
        } else {
            starts.take_while(|&at| at < from).last().unwrap_or(0)
        }
    }

    /// Moves the caret, and the selection end with it while `extend` holds.
    /// On macOS Shift+Home and Shift+End extend the selection to the target and keep its far
    /// end.
    pub(crate) fn motion(&mut self, motion: Motion, extend: bool) {
        let caret = self.caret();
        let collapses = !extend && !self.selection.is_empty();
        let target = match motion {
            Motion::Back if collapses => self.selection.start,
            Motion::Back => self.step(caret, false),
            Motion::Forward if collapses => self.selection.end,
            Motion::Forward => self.step(caret, true),
            Motion::Start => 0,
            Motion::End => self.value.len(),
            Motion::WordBack(words) => words.back(&self.value, caret),
            Motion::WordForward(words) => words.forward(&self.value, caret),
            Motion::RowStart(at) | Motion::RowEnd { at, .. } | Motion::To(at) => at,
        };
        let target = self.clamp(target);
        if !extend {
            self.select(target, target);
        } else if platform::macos()
            && matches!(
                motion,
                Motion::Start | Motion::End | Motion::RowStart(_) | Motion::RowEnd { .. }
            )
        {
            let direction = if self.selection.is_empty() {
                Direction::between(caret, target)
            } else {
                self.direction
            };
            self.selection = self.selection.start.min(target)..self.selection.end.max(target);
            self.direction = direction;
            self.range_units = None;
        } else {
            self.select(self.anchor(), target);
        }
        if self.caret() == target {
            self.upstream = matches!(motion, Motion::RowEnd { upstream: true, .. });
        }
    }

    /// Puts the caret at `offset`, and keeps the anchor while `extend` holds. `upstream` tells
    /// that the caret sits at the end of a soft row when `offset` ends one.
    pub(crate) fn place(&mut self, offset: usize, extend: bool, upstream: bool) {
        if extend {
            self.select(self.anchor(), offset);
        } else {
            self.select(offset, offset);
        }
        self.upstream = upstream;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::force_macos;
    use crate::tests::{at, caret_at, lines_at, upstream_caret};
    use rstest::rstest;
    use std::ops::Range;

    #[rstest]
    #[case::back(2..2, false, Motion::Back, false, false, 1..1, Direction::None)]
    #[case::back_collapses(1..3, false, Motion::Back, false, false, 1..1, Direction::None)]
    #[case::forward_collapses(1..3, false, Motion::Forward, false, false, 3..3, Direction::None)]
    #[case::forward(2..2, false, Motion::Forward, false, false, 3..3, Direction::None)]
    #[case::back_at_start(0..0, false, Motion::Back, false, false, 0..0, Direction::None)]
    #[case::forward_at_end(4..4, false, Motion::Forward, false, false, 4..4, Direction::None)]
    #[case::start(2..2, false, Motion::Start, false, false, 0..0, Direction::None)]
    #[case::end(2..2, false, Motion::End, false, false, 4..4, Direction::None)]
    #[case::extend_back(2..2, false, Motion::Back, true, false, 1..2, Direction::Backward)]
    #[case::extend_forward_from_a_reversed_selection(
        1..2, true, Motion::Forward, true, false, 2..2, Direction::None
    )]
    #[case::extend_start(2..2, false, Motion::Start, true, false, 0..2, Direction::Backward)]
    #[case::extend_end(2..2, false, Motion::End, true, false, 2..4, Direction::Forward)]
    #[case::linux_end_after_home(0..2, true, Motion::End, true, false, 2..4, Direction::Forward)]
    #[case::mac_home_from_caret(2..2, false, Motion::Start, true, true, 0..2, Direction::Backward)]
    #[case::mac_end_after_home(0..2, true, Motion::End, true, true, 0..4, Direction::Backward)]
    #[case::mac_end_from_caret(2..2, false, Motion::End, true, true, 2..4, Direction::Forward)]
    #[case::mac_home_at_the_start(0..0, false, Motion::Start, true, true, 0..0, Direction::None)]
    fn a_motion_moves_or_extends_the_caret(
        #[case] selection: Range<usize>,
        #[case] reversed: bool,
        #[case] motion: Motion,
        #[case] extend: bool,
        #[case] macos: bool,
        #[case] want: Range<usize>,
        #[case] direction: Direction,
    ) {
        let _platform = force_macos(macos);
        let mut state = at("abcd", selection, reversed);
        state.motion(motion, extend);
        assert_eq!(state.selection(), want);
        assert_eq!(state.stored_direction(), direction);
    }

    #[rstest]
    #[case::back(4..4, false, Motion::WordBack(Words::Segmented), false, 0..0)]
    #[case::forward(0..0, false, Motion::WordForward(Words::Segmented), false, 3..3)]
    #[case::extend_back(8..8, false, Motion::WordBack(Words::Segmented), true, 4..8)]
    #[case::extend_forward(0..0, false, Motion::WordForward(Words::Segmented), true, 0..3)]
    #[case::forward_from_a_selection(1..6, false, Motion::WordForward(Words::Segmented), false, 7..7)]
    #[case::back_from_a_reversed_selection(1..6, true, Motion::WordBack(Words::Segmented), false, 0..0)]
    #[case::extend_keeps_the_anchor(1..6, true, Motion::WordBack(Words::Segmented), true, 0..6)]
    #[case::whole(4..4, false, Motion::WordForward(Words::Whole), false, 11..11)]
    fn a_word_motion_starts_from_the_caret(
        #[case] selection: Range<usize>,
        #[case] reversed: bool,
        #[case] motion: Motion,
        #[case] extend: bool,
        #[case] want: Range<usize>,
    ) {
        let mut state = at("foo bar baz", selection, reversed);
        state.motion(motion, extend);
        assert_eq!(state.selection(), want);
    }

    #[rstest]
    #[case::row_start(Motion::RowStart(4), false, false, 4..4, Direction::None)]
    #[case::row_end(Motion::RowEnd { at: 7, upstream: false }, false, false, 7..7, Direction::None)]
    #[case::to(Motion::To(6), false, false, 6..6, Direction::None)]
    #[case::extend_row_start(Motion::RowStart(4), true, false, 4..6, Direction::Backward)]
    #[case::extend_row_end(
        Motion::RowEnd { at: 9, upstream: false }, true, false, 6..9, Direction::Forward
    )]
    #[case::extend_to(Motion::To(2), true, false, 2..6, Direction::Backward)]
    fn a_row_motion_goes_to_the_target_the_caller_computed(
        #[case] motion: Motion,
        #[case] extend: bool,
        #[case] macos: bool,
        #[case] want: Range<usize>,
        #[case] direction: Direction,
    ) {
        let _platform = force_macos(macos);
        let mut state = lines_at("abc\ndefg\nhi", 6..6);
        state.motion(motion, extend);
        assert_eq!(state.selection(), want);
        assert_eq!(state.stored_direction(), direction);
    }

    #[test]
    fn to_does_not_follow_the_macos_rule_of_home_and_end() {
        let _platform = force_macos(true);
        let mut state = lines_at("abc\ndefg\nhi", 4..6);
        state.direction = Direction::Backward;
        state.motion(Motion::To(9), true);
        assert_eq!(state.selection(), 6..9);
    }

    #[rstest]
    #[case::row_end_off_macos(
        Motion::RowEnd { at: 9, upstream: false }, 4..6, true, false, 6..9, Direction::Forward
    )]
    #[case::row_end_on_macos(
        Motion::RowEnd { at: 9, upstream: false }, 4..6, true, true, 4..9, Direction::Backward
    )]
    #[case::row_start_off_macos(Motion::RowStart(2), 6..8, false, false, 2..6, Direction::Backward)]
    #[case::row_start_on_macos(Motion::RowStart(2), 6..8, false, true, 2..8, Direction::Forward)]
    fn a_row_motion_extends_a_selection_by_the_platform_rule(
        #[case] motion: Motion,
        #[case] selection: Range<usize>,
        #[case] reversed: bool,
        #[case] macos: bool,
        #[case] want: Range<usize>,
        #[case] direction: Direction,
    ) {
        let _platform = force_macos(macos);
        let mut state = lines_at("abc\ndefg\nhi", selection);
        state.direction = if reversed {
            Direction::Backward
        } else {
            Direction::Forward
        };
        state.motion(motion, true);
        assert_eq!(state.selection(), want);
        assert_eq!(state.stored_direction(), direction);
    }

    #[rstest]
    #[case::row_end_without_the_flag(Motion::RowEnd { at: 10, upstream: false })]
    #[case::to(Motion::To(2))]
    #[case::back(Motion::Back)]
    fn a_motion_without_the_flag_clears_upstream(#[case] motion: Motion) {
        let mut state = upstream_caret();
        state.motion(motion, false);
        assert!(!state.upstream());
    }

    #[rstest]
    #[case::with_the_flag(true)]
    #[case::without_it(false)]
    fn place_takes_the_upstream_flag_it_is_given(#[case] upstream: bool) {
        let mut state = caret_at("aaaa bbbb cccc", 1);
        state.place(10, false, upstream);
        assert_eq!(state.upstream(), upstream);
    }

    #[test]
    fn a_macos_extension_clamps_a_target_past_the_text() {
        let _platform = force_macos(true);
        let mut state = caret_at("x", 0);
        state.motion(
            Motion::RowEnd {
                at: 6,
                upstream: false,
            },
            true,
        );
        assert_eq!(state.selection(), 0..1);
    }

    #[rstest]
    #[case::caret_stays(Direction::Backward, false, true)]
    #[case::caret_reaches_the_target(Direction::Forward, true, true)]
    fn a_macos_extension_sets_the_affinity_only_when_the_caret_reaches_the_target(
        #[case] direction: Direction,
        #[case] row_upstream: bool,
        #[case] want: bool,
    ) {
        let _platform = force_macos(true);
        let mut state = lines_at("aaaa bbbb cccc", 5..8);
        state.direction = direction;
        state.upstream = !row_upstream;
        state.motion(
            Motion::RowEnd {
                at: 10,
                upstream: row_upstream,
            },
            true,
        );
        assert_eq!(state.selection(), 5..10);
        assert_eq!(state.upstream(), want);
    }

    #[rstest]
    #[case::combining("e\u{301}x", 3, false, 0)]
    #[case::emoji_forward("😀a", 0, true, 4)]
    fn a_step_crosses_one_grapheme(
        #[case] value: &str,
        #[case] from: usize,
        #[case] forward: bool,
        #[case] want: usize,
    ) {
        assert_eq!(caret_at(value, 0).step(from, forward), want);
    }

    #[rstest]
    #[case::moves(1..3, 2, false, 2..2)]
    #[case::extend(1..1, 3, true, 1..3)]
    fn place_moves_or_extends_from_the_anchor(
        #[case] selection: Range<usize>,
        #[case] offset: usize,
        #[case] extend: bool,
        #[case] want: Range<usize>,
    ) {
        let mut state = at("abcd", selection, false);
        state.place(offset, extend, false);
        assert_eq!(state.selection(), want);
    }
}
