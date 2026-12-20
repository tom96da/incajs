// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The text, caret, selection and composition of a text control, in byte offsets of its value on
//! char boundaries, with the conversions to the UTF-16 code units of the platform's text input.

use crate::platform;
use std::ops::Range;

use inca_node::input_text::LineBreaks;
use unicode_segmentation::UnicodeSegmentation;

use super::selection::Direction;
use super::word::Words;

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

/// The text state of one text control.
// A state enum would need a variant for each combination of the flags.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq)]
pub struct TextControlState {
    pub(super) value: String,
    pub(super) selection: Range<usize>,
    pub(super) direction: Direction,
    /// The UTF-16 start and end that the last setting of the selection range stored.
    pub(super) range_units: Option<(u32, u32)>,
    pub(super) composition: Option<Range<usize>>,
    /// The value the field had when it took focus or at its last `change`;
    /// `None` while unfocused.
    pub(super) committed: Option<String>,
    /// An edit changed the field since `committed` was set.
    pub(super) edited: bool,
    /// An edit changed the field since it took focus. A commit leaves it.
    pub(super) touched: bool,
    /// A user edit, a script write of the value or a replacement of a range changed the text.
    /// While it is set, a change of the children of a `textarea` leaves the value.
    pub(super) dirty: bool,
    /// What the control does with line breaks.
    pub(super) lines: LineBreaks,
    /// The caret sits at the end of a soft row and not at the start of the next one.
    pub(super) upstream: bool,
}

impl Default for TextControlState {
    fn default() -> Self {
        Self::new(LineBreaks::Strip)
    }
}

/// What the end of a focus or a commit of a text control leaves behind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ending {
    /// Whether a `change` is due: an edit since the baseline left a different text.
    pub change: bool,
    /// Whether the user edited the text since the focus began, whatever text it left.
    pub edited: bool,
}

impl TextControlState {
    /// An empty state of a control that treats line breaks as `lines` says.
    #[must_use]
    pub fn new(lines: LineBreaks) -> Self {
        Self {
            value: String::new(),
            selection: 0..0,
            direction: Direction::None,
            range_units: None,
            composition: None,
            committed: None,
            edited: false,
            touched: false,
            dirty: false,
            lines,
            upstream: false,
        }
    }

    /// The state of a copy of the control: the text, the dirty flag and the line breaks of
    /// `self`, with the caret at 0.
    #[must_use]
    pub fn cloned(&self) -> Self {
        Self {
            value: self.value.clone(),
            dirty: self.dirty,
            ..Self::new(self.lines)
        }
    }

    /// A state holding `value` with `anchor` to `focus` selected and one composition update for
    /// each text of `marked`.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn with_text(value: &str, anchor: usize, focus: usize, marked: &[&str]) -> Self {
        Self::with_text_in(LineBreaks::Strip, false, value, anchor, focus, marked)
    }

    /// A state of a control that treats line breaks as `lines` says, holding `value` with `anchor`
    /// to `focus` selected and one composition update for each text of `marked`. The caret sits at
    /// the end of a soft row when `upstream`.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn with_text_in(
        lines: LineBreaks,
        upstream: bool,
        value: &str,
        anchor: usize,
        focus: usize,
        marked: &[&str],
    ) -> Self {
        let mut state = Self::new(lines);
        state.set_value(value);
        state.select(anchor, focus);
        for text in marked {
            state.apply(&state.compose(None, text, None));
        }
        state.upstream = upstream;
        state
    }

    /// The text.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    /// The selected bytes of the text.
    #[must_use]
    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    /// The end of the selection that moves.
    #[must_use]
    pub fn caret(&self) -> usize {
        if self.reversed() {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    /// The end of the selection that stays.
    #[must_use]
    pub fn anchor(&self) -> usize {
        if self.reversed() {
            self.selection.end
        } else {
            self.selection.start
        }
    }

    /// Whether the text was changed by a user edit, a script write or a range replacement.
    #[must_use]
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    /// Whether the caret sits at the end of a soft row and not at the start of the next one.
    #[must_use]
    pub fn upstream(&self) -> bool {
        self.upstream
    }

    /// The composed bytes of the text.
    #[must_use]
    pub fn composition(&self) -> Option<Range<usize>> {
        self.composition.clone()
    }

    /// The selected text.
    #[must_use]
    pub fn selected_text(&self) -> &str {
        &self.value[self.selection.clone()]
    }

    /// The nearest char boundary at or below `offset`, at most the length.
    pub(super) fn clamp(&self, offset: usize) -> usize {
        self.value.floor_char_boundary(offset)
    }

    /// Replaces the text with `value` as the line breaks of the control give it. A changed text
    /// puts the caret at its end and ends the composition. Returns whether the text changed.
    pub(crate) fn set_value(&mut self, value: &str) -> bool {
        let value = self.lines.value(value);
        if value == self.value {
            return false;
        }
        let end = value.len();
        self.value = value;
        self.selection = end..end;
        self.direction = Direction::None;
        self.range_units = None;
        self.composition = None;
        self.upstream = false;
        true
    }

    /// Replaces the text with `value` for a change of the children and ends the composition. The
    /// selection keeps its UTF-16 offsets, clamped to the new text, and has no direction. A changed
    /// text keeps the dirty flag. Returns whether the text changed.
    pub(crate) fn reset_value(&mut self, value: &str) -> bool {
        let value = self.lines.value(value);
        if value == self.value {
            return false;
        }
        let (start, end) = self.selection_utf16();
        self.value = value;
        self.set_selection_range(start, end, Direction::None);
        self.composition = None;
        true
    }

    /// Marks the text as changed by a script write.
    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Selects from `anchor` to `focus`. The caret sits at `focus`, and a collapsed selection has
    /// no direction.
    pub(crate) fn select(&mut self, anchor: usize, focus: usize) {
        let (anchor, focus) = (self.clamp(anchor), self.clamp(focus));
        self.selection = anchor.min(focus)..anchor.max(focus);
        self.direction = Direction::between(anchor, focus);
        self.range_units = None;
        self.upstream = false;
    }

    /// Selects the whole text.
    pub(crate) fn select_all(&mut self) {
        self.select(0, self.value.len());
    }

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

    /// The composition, else the selection.
    pub(super) fn target(&self) -> Range<usize> {
        self.composition
            .clone()
            .unwrap_or_else(|| self.selection.clone())
    }

    /// Whether an edit changed the text since the baseline was set.
    pub(super) fn changed(&self) -> bool {
        self.edited && self.committed.as_deref().is_some_and(|c| c != self.value)
    }

    /// Records the text as the baseline of the next `change`.
    pub(crate) fn begin_focus(&mut self) {
        self.committed = Some(self.value.clone());
        self.edited = false;
        self.touched = false;
    }

    /// Drops the baseline. Returns what the focus leaves: whether a `change` is due and whether
    /// the user edited the text.
    pub(crate) fn end_focus(&mut self) -> Ending {
        let ending = self.ending();
        self.committed = None;
        self.edited = false;
        self.touched = false;
        ending
    }

    /// Returns what the focus leaves, as [`end_focus`](Self::end_focus) does, and moves a set
    /// baseline to the text.
    pub(crate) fn commit(&mut self) -> Ending {
        let ending = self.ending();
        if self.committed.is_some() {
            self.committed = Some(self.value.clone());
            self.edited = false;
        }
        ending
    }

    /// What the text holds against its baseline, and what the user edited since the focus.
    fn ending(&self) -> Ending {
        Ending {
            change: self.changed(),
            edited: self.touched && self.committed.is_some(),
        }
    }

    /// Ends the composition and keeps its text.
    pub(crate) fn unmark(&mut self) {
        self.composition = None;
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]

    use super::*;
    use crate::InputType;
    use crate::platform::force_macos;
    use crate::tests::{at, caret_at, lines_at, upstream_caret};
    use rstest::rstest;

    fn ending(change: bool, edited: bool) -> Ending {
        Ending { change, edited }
    }

    /// A focused state holding `value`.
    fn focused(value: &str) -> TextControlState {
        let mut state = caret_at(value, value.len());
        state.begin_focus();
        state
    }

    #[test]
    fn set_value_strips_line_breaks() {
        let mut state = TextControlState::default();
        state.set_value("a\nb");
        assert_eq!(state.value(), "ab");
    }

    #[test]
    fn set_value_keeps_line_breaks_in_a_multi_line_state() {
        let mut state = TextControlState::new(LineBreaks::Keep);
        state.set_value("a\r\nb\rc\nd");
        assert_eq!(state.value(), "a\nb\nc\nd");
    }

    #[test]
    fn set_value_puts_the_caret_at_the_end_of_a_new_value() {
        let mut state = at("xy", 0..1, true);
        state.composition = Some(0..1);
        assert!(state.set_value("abc"));
        assert_eq!(state.selection(), 3..3);
        assert_eq!(state.stored_direction(), Direction::None);
        assert_eq!(state.composition(), None);
    }

    #[test]
    fn set_value_keeps_the_selection_for_the_same_value() {
        let mut state = at("abc", 0..2, true);
        assert!(!state.set_value("abc"));
        assert_eq!(state.selection(), 0..2);
        assert!(state.reversed());
    }

    #[rstest]
    #[case::forward("abcd", 1, 3, 1..3, Direction::Forward)]
    #[case::backward("abcd", 3, 1, 1..3, Direction::Backward)]
    #[case::clamped("abcd", 1, 99, 1..4, Direction::Forward)]
    #[case::collapsed("abcd", 2, 2, 2..2, Direction::None)]
    #[case::inside_a_char("é", 1, 1, 0..0, Direction::None)]
    fn select_orders_the_ends_by_direction(
        #[case] value: &str,
        #[case] anchor: usize,
        #[case] focus: usize,
        #[case] want: Range<usize>,
        #[case] direction: Direction,
    ) {
        let mut state = caret_at(value, 0);
        state.select(anchor, focus);
        assert_eq!(state.selection(), want);
        assert_eq!(state.stored_direction(), direction);
    }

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

    /// `hello` with a reversed selection of `1..3`, a dirty flag and a composition, reset to `xy`.
    fn reset_to_xy() -> TextControlState {
        let mut state = at("hello", 1..3, true);
        state.mark_dirty();
        state.composition = Some(1..2);
        assert!(state.reset_value("xy"));
        state
    }

    #[test]
    fn reset_value_clamps_the_selection() {
        assert_eq!(reset_to_xy().selection(), 1..2);
    }

    #[test]
    fn reset_value_drops_the_direction() {
        assert_eq!(reset_to_xy().stored_direction(), Direction::None);
    }

    #[test]
    fn reset_value_keeps_the_dirty_flag() {
        assert!(reset_to_xy().dirty());
    }

    #[test]
    fn reset_value_ends_the_composition() {
        assert_eq!(reset_to_xy().composition(), None);
    }

    #[rstest]
    #[case::after_a_two_byte_char("éx", 1, "abc")]
    #[case::inside_the_new_pair("ab", 1, "😀x")]
    fn reset_value_keeps_a_stored_unit_inside_a_surrogate_pair(
        #[case] old: &str,
        #[case] unit: u32,
        #[case] new: &str,
    ) {
        let mut state = caret_at(old, 0);
        state.set_selection_range(unit, unit, Direction::None);
        assert!(state.reset_value(new));
        assert_eq!(state.selection_utf16(), (unit, unit));
    }

    #[test]
    fn reset_value_keeps_the_selection_of_a_longer_text() {
        let mut state = at("hello", 1..3, false);
        assert!(state.reset_value("hello!"));
        assert_eq!(state.selection(), 1..3);
    }

    #[test]
    fn reset_value_of_the_same_text_changes_nothing() {
        let mut state = at("hello", 1..3, false);
        state.composition = Some(1..2);
        assert!(!state.reset_value("hello"));
        assert_eq!(state.composition(), Some(1..2));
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

    #[test]
    fn select_all_selects_the_whole_value() {
        let mut state = caret_at("abc", 1);
        state.select_all();
        assert_eq!(state.selection(), 0..3);
    }

    #[test]
    fn unmark_keeps_the_text() {
        let mut state = caret_at("abk", 3);
        state.composition = Some(2..3);
        state.unmark();
        assert_eq!(state.composition(), None);
        assert_eq!(state.value(), "abk");
    }

    #[test]
    fn end_focus_reports_an_edited_changed_value() {
        let mut state = focused("ab");
        state.apply(&state.insert("x", InputType::InsertText).unwrap());
        assert_eq!(state.end_focus(), ending(true, true));
    }

    #[test]
    fn end_focus_reports_an_edit_for_a_value_edited_back() {
        let mut state = focused("ab");
        state.apply(&state.insert("x", InputType::InsertText).unwrap());
        state.apply(&state.delete(false, crate::Unit::Grapheme));
        assert_eq!(state.end_focus(), ending(false, true));
    }

    #[test]
    fn a_commit_of_a_value_edited_back_leaves_the_edit_for_the_end_of_the_focus() {
        let mut state = focused("ab");
        state.apply(&state.insert("x", InputType::InsertText).unwrap());
        state.apply(&state.delete(false, crate::Unit::Grapheme));

        assert_eq!(state.commit(), ending(false, true));
        assert_eq!(state.end_focus(), ending(false, true));
    }

    #[test]
    fn a_commit_of_a_changed_value_gives_no_change_to_the_end_of_the_focus() {
        let mut state = focused("ab");
        state.apply(&state.insert("x", InputType::InsertText).unwrap());

        assert_eq!(state.commit(), ending(true, true));
        assert_eq!(state.end_focus(), ending(false, true));
    }

    #[test]
    fn end_focus_reports_nothing_without_an_edit() {
        assert_eq!(focused("ab").end_focus(), ending(false, false));
    }

    #[test]
    fn end_focus_of_an_unfocused_state_reports_nothing() {
        let mut state = caret_at("ab", 2);
        state.apply(&state.insert("x", InputType::InsertText).unwrap());
        assert_eq!(state.end_focus(), ending(false, false));
    }

    #[test]
    fn commit_moves_the_change_baseline() {
        let mut state = focused("ab");
        state.apply(&state.insert("x", InputType::InsertText).unwrap());
        assert_eq!(state.commit(), ending(true, true));
        assert_eq!(state.commit(), ending(false, true));
    }

    #[test]
    fn commit_of_an_unfocused_state_keeps_no_baseline() {
        let mut state = caret_at("ab", 2);
        state.apply(&state.insert("x", InputType::InsertText).unwrap());
        assert_eq!(state.commit(), ending(false, false));
        assert_eq!(state.committed, None);
    }

    #[test]
    fn set_value_after_an_edit_leaves_a_change() {
        let mut state = focused("ab");
        state.apply(&state.insert("x", InputType::InsertText).unwrap());
        state.set_value("z");
        assert_eq!(state.end_focus(), ending(true, true));
    }

    #[test]
    fn set_value_alone_leaves_no_change() {
        let mut state = focused("ab");
        state.set_value("z");
        assert_eq!(state.end_focus(), ending(false, false));
    }
}
