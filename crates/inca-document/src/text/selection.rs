// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The direction of the selection of a text control, and its offsets in UTF-16 code units.

use std::cmp::Ordering;
use std::ops::Range;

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

/// `count` as a `u32`, at most `u32::MAX`.
fn units(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// The first char boundary of `text` whose UTF-16 count reaches `units`. A
/// unit inside a surrogate pair rounds up, and a count past the end gives
/// the length.
pub(super) fn bytes_of_units(text: &str, units: usize) -> usize {
    let mut count = 0;
    for (at, c) in text.char_indices() {
        if count >= units {
            return at;
        }
        count += c.len_utf16();
    }
    text.len()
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

    /// The UTF-16 offset of the byte `offset`.
    #[must_use]
    pub fn to_utf16(&self, offset: usize) -> usize {
        self.value[..self.clamp(offset)].encode_utf16().count()
    }

    /// The byte offset of the UTF-16 offset `units`.
    #[must_use]
    pub fn from_utf16(&self, units: usize) -> usize {
        bytes_of_units(&self.value, units)
    }

    /// `range` in UTF-16 offsets.
    #[must_use]
    pub fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.to_utf16(range.start)..self.to_utf16(range.end)
    }

    /// `range` in byte offsets.
    #[must_use]
    pub fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.from_utf16(range.start)..self.from_utf16(range.end)
    }

    /// The length of the text in UTF-16 code units.
    #[must_use]
    pub fn len_utf16(&self) -> usize {
        self.value.encode_utf16().count()
    }

    /// The start and end of the selection in UTF-16 code units: those the last setting of the
    /// selection range stored, else the selected bytes counted in UTF-16.
    #[must_use]
    pub fn selection_utf16(&self) -> (u32, u32) {
        self.range_units.unwrap_or_else(|| {
            let range = self.range_to_utf16(&self.selection);
            (units(range.start), units(range.end))
        })
    }

    /// Sets the selection to `start` to `end` in UTF-16 code units with `direction`, stored as
    /// given. A unit past the end of the text is the end, and an `end` at or before `start` puts
    /// both at `end`. The bytes round up inside a surrogate pair, and the units are kept for
    /// [`selection_utf16`](Self::selection_utf16) until the next other change.
    pub(crate) fn set_selection_range(&mut self, start: u32, end: u32, direction: Direction) {
        let end = end.min(units(self.len_utf16()));
        let start = start.min(end);
        self.selection = self.from_utf16(start as usize)..self.from_utf16(end as usize);
        self.direction = direction;
        self.range_units = Some((start, end));
        self.upstream = false;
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
    use crate::tests::{at, caret_at, upstream_caret};
    use crate::{InputType, Motion, Unit};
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

    #[test]
    fn a_row_end_with_the_flag_sets_upstream() {
        assert!(upstream_caret().upstream());
    }

    #[rstest]
    #[case::select(|state: &mut TextControlState| state.select(3, 3))]
    #[case::set_selection_range(|state: &mut TextControlState| {
        state.set_selection_range(3, 3, Direction::None);
    })]
    #[case::set_value(|state: &mut TextControlState| _ = state.set_value("other"))]
    #[case::reset_value(|state: &mut TextControlState| _ = state.reset_value("other"))]
    #[case::apply(|state: &mut TextControlState| {
        state.apply(&state.insert("x", InputType::InsertText).unwrap());
    })]
    #[case::splice(|state: &mut TextControlState| {
        state.splice(&state.insert("x", InputType::InsertText).unwrap());
    })]
    fn a_write_of_the_selection_clears_upstream(#[case] write: fn(&mut TextControlState)) {
        let mut state = upstream_caret();
        write(&mut state);
        assert!(!state.upstream());
    }

    #[test]
    fn to_utf16_counts_the_units_before_a_byte_offset() {
        assert_eq!(caret_at("a😀b", 0).to_utf16(5), 3);
    }

    #[rstest]
    #[case::from(3, 5)]
    #[case::from_inside_a_pair(2, 5)]
    #[case::from_past_the_end(9, 6)]
    fn from_utf16_gives_the_byte_offset_of_a_unit_offset(
        #[case] units: usize,
        #[case] want: usize,
    ) {
        assert_eq!(caret_at("a😀b", 0).from_utf16(units), want);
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

    /// A state over `value` after `set_selection_range(start, end, direction)`.
    fn ranged(value: &str, start: u32, end: u32, direction: Direction) -> TextControlState {
        let mut state = at(value, 0..0, false);
        state.set_selection_range(start, end, direction);
        state
    }

    #[rstest]
    #[case::forward("abcd", 1, 3, Direction::Forward, 1..3, (1, 3))]
    #[case::backward("abcd", 1, 3, Direction::Backward, 1..3, (1, 3))]
    #[case::end_before_start_puts_both_at_end("abcd", 3, 1, Direction::Forward, 1..1, (1, 1))]
    #[case::end_at_start("abcd", 2, 2, Direction::Forward, 2..2, (2, 2))]
    #[case::past_the_length("abcd", 2, 99, Direction::Forward, 2..4, (2, 4))]
    #[case::both_past_the_length("abcd", 98, 99, Direction::Forward, 4..4, (4, 4))]
    fn setting_the_selection_range_orders_and_clamps_the_units(
        #[case] value: &str,
        #[case] start: u32,
        #[case] end: u32,
        #[case] direction: Direction,
        #[case] bytes: Range<usize>,
        #[case] units: (u32, u32),
    ) {
        let state = ranged(value, start, end, direction);

        assert_eq!(state.selection(), bytes);
        assert_eq!(state.selection_utf16(), units);
        assert_eq!(state.direction(true), direction);
    }

    #[rstest]
    #[case::off_macos(false, Direction::Forward)]
    #[case::on_macos(true, Direction::None)]
    fn setting_the_selection_range_keeps_no_direction_as_none(
        #[case] macos: bool,
        #[case] read: Direction,
    ) {
        let state = ranged("abcd", 1, 3, Direction::None);

        assert_eq!(state.direction, Direction::None);
        assert_eq!(state.direction(macos), read);
    }

    #[test]
    fn a_range_inside_a_surrogate_pair_reads_back_as_set() {
        let mut state = ranged("a😀b", 2, 2, Direction::None);

        assert_eq!(state.selection(), 5..5);
        assert_eq!(state.selection_utf16(), (2, 2));
        state.begin_focus();
        state.end_focus();
        assert_eq!(state.selection_utf16(), (2, 2));
    }

    fn type_x(state: &mut TextControlState) {
        state.apply(&state.insert("x", InputType::InsertText).unwrap());
    }

    fn backspace(state: &mut TextControlState) {
        state.apply(&state.delete(false, Unit::Grapheme));
    }

    fn delete(state: &mut TextControlState) {
        state.apply(&state.delete(true, Unit::Grapheme));
    }

    fn move_right(state: &mut TextControlState) {
        state.motion(Motion::Forward, false, false);
    }

    fn move_left(state: &mut TextControlState) {
        state.motion(Motion::Back, false, false);
    }

    #[rstest]
    #[case::typing(2, 2, type_x, "a😀xb", (4, 4))]
    #[case::backspace(2, 2, backspace, "ab", (1, 1))]
    #[case::delete(2, 2, delete, "a😀", (3, 3))]
    #[case::move_right(2, 2, move_right, "a😀b", (4, 4))]
    #[case::move_left(2, 2, move_left, "a😀b", (1, 1))]
    #[case::typing_over_a_range_cut_in_the_pair(1, 2, type_x, "axb", (2, 2))]
    fn an_edit_or_a_move_after_a_range_inside_a_pair_works_on_the_rounded_bytes(
        #[case] start: u32,
        #[case] end: u32,
        #[case] act: fn(&mut TextControlState),
        #[case] value: &str,
        #[case] units: (u32, u32),
    ) {
        let mut state = ranged("a😀b", start, end, Direction::None);
        act(&mut state);

        assert_eq!(state.value(), value);
        assert_eq!(state.selection_utf16(), units);
        assert_eq!(state.range_units, None);
    }

    #[test]
    fn the_same_text_keeps_the_kept_units() {
        let mut state = ranged("a😀b", 2, 2, Direction::None);

        assert!(!state.set_value("a😀b"));
        assert_eq!(state.range_units, Some((2, 2)));
    }

    #[test]
    fn a_new_text_clears_the_kept_units() {
        let mut state = ranged("a😀b", 2, 2, Direction::None);

        assert!(state.set_value("ab"));
        assert_eq!(state.range_units, None);
    }

    #[test]
    fn a_selection_clears_the_kept_units() {
        let mut state = ranged("a😀b", 2, 2, Direction::None);

        state.select(0, 1);

        assert_eq!(state.range_units, None);
    }
}
