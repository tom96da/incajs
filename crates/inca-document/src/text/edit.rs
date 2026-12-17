// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The edits of a text control value.

use std::ops::Range;

use super::TextControlState;
use super::payload::{Edit, InputType};
use super::selection::Direction;
use super::word::Words;
use inca_node::input_text::bytes_of_units;

/// What a delete removes when the selection is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// The grapheme after the caret, the char before it.
    Grapheme,
    /// Up to the word stop of the caret.
    Word(Words),
}

/// Where the selection goes after `setRangeText` replaces a range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionMode {
    /// Selects the replacement.
    Select,
    /// Puts the caret before the replacement.
    Start,
    /// Puts the caret after the replacement.
    End,
    /// Keeps the selection where it was, moved by the length change.
    Preserve,
}

/// Why a replacement of a range is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeError {
    /// The range starts after it ends.
    IndexSize,
}

/// An edit that removes `range`.
fn removal(range: Range<usize>, input_type: InputType) -> Edit {
    Edit {
        input_type,
        selection: range.start..range.start,
        range,
        text: String::new(),
        composition: None,
        data: None,
        before_input_type: input_type,
    }
}

impl TextControlState {
    /// An edit that puts `text` over `range` and the caret after it, `None`
    /// when both are empty.
    fn replacement(range: Range<usize>, text: &str, input_type: InputType) -> Option<Edit> {
        if text.is_empty() && range.is_empty() {
            return None;
        }
        let end = range.start + text.len();
        Some(Edit {
            input_type,
            range,
            text: text.to_owned(),
            selection: end..end,
            composition: None,
            data: Some(text.to_owned()),
            before_input_type: input_type,
        })
    }

    /// The edit of the Enter key: a line break over the composition, else over the selection.
    #[must_use]
    pub fn line_break(&self) -> Option<Edit> {
        Self::replacement(self.target(), "\n", InputType::InsertLineBreak)
            .map(|edit| Edit { data: None, ..edit })
    }

    /// The edit of a typed text that is only a line break: its `beforeinput` is an `insertText`
    /// of `"\n"` and its `input` an `insertLineBreak`. It replaces `range` (UTF-16 units), else the
    /// composition or selection.
    #[must_use]
    pub fn typed_line_break(&self, range: Option<Range<usize>>) -> Option<Edit> {
        let range = range.map_or_else(|| self.target(), |range| self.range_from_utf16(&range));
        Self::replacement(range, "\n", InputType::InsertLineBreak).map(|edit| Edit {
            before_input_type: InputType::InsertText,
            ..edit
        })
    }

    /// The edit that deletes the bytes `range`, `None` when it is empty.
    #[must_use]
    pub fn delete_range(&self, range: Range<usize>) -> Option<Edit> {
        (!range.is_empty()).then(|| removal(range, InputType::DeleteContent))
    }

    /// The edit that puts `text` over the composition, else over the
    /// selection. `None` when both are empty.
    #[must_use]
    pub fn insert(&self, text: &str, input_type: InputType) -> Option<Edit> {
        Self::replacement(self.target(), text, input_type)
    }

    /// The edit for a platform replacement of `range` (UTF-16 units), else of
    /// the composition or selection. It is a composition edit while a
    /// composition is active.
    #[must_use]
    pub fn replace(&self, range: Option<Range<usize>>, text: &str) -> Option<Edit> {
        let range = range.map_or_else(|| self.target(), |range| self.range_from_utf16(&range));
        let input_type = if self.composition.is_some() {
            InputType::InsertCompositionText
        } else {
            InputType::InsertText
        };
        Self::replacement(range, text, input_type)
    }

    /// The edit that puts `text` over `range` (UTF-16 units), else over the
    /// composition or selection, and marks it as the composition. `selected`
    /// (UTF-16 units of `text`) is the selection after the edit, the end of
    /// `text` without it.
    #[must_use]
    pub fn compose(
        &self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
    ) -> Edit {
        let range = range.map_or_else(|| self.target(), |range| self.range_from_utf16(&range));
        let start = range.start;
        let end = start + text.len();
        let selection = selected.map_or(end..end, |selected| {
            start + bytes_of_units(text, selected.start)..start + bytes_of_units(text, selected.end)
        });
        Edit {
            input_type: InputType::InsertCompositionText,
            range,
            text: text.to_owned(),
            selection,
            composition: (!text.is_empty()).then_some(start..end),
            data: Some(text.to_owned()),
            before_input_type: InputType::InsertCompositionText,
        }
    }

    /// The edit for Backspace or Delete: the selection, else the `unit` before
    /// the caret, or after it going `forward`. At an edge the range is empty.
    #[must_use]
    pub fn delete(&self, forward: bool, unit: Unit) -> Edit {
        let caret = self.caret();
        let (input_type, range) = match (unit, forward) {
            _ if !self.selection.is_empty() => (
                if forward {
                    InputType::DeleteContentForward
                } else {
                    InputType::DeleteContentBackward
                },
                self.selection.clone(),
            ),
            (Unit::Grapheme, true) => (
                InputType::DeleteContentForward,
                caret..self.step(caret, true),
            ),
            (Unit::Grapheme, false) => (
                InputType::DeleteContentBackward,
                self.clamp(caret.saturating_sub(1))..caret,
            ),
            (Unit::Word(_), false) if self.value[..caret].ends_with('\n') => {
                (InputType::DeleteWordBackward, caret - 1..caret)
            }
            (Unit::Word(words), true) => (
                InputType::DeleteWordForward,
                caret..words.forward(&self.value, caret),
            ),
            (Unit::Word(words), false) => (
                InputType::DeleteWordBackward,
                words.back(&self.value, caret)..caret,
            ),
        };
        removal(range, input_type)
    }

    /// The edit that cuts the selection, `None` for an empty one.
    #[must_use]
    pub fn cut(&self) -> Option<Edit> {
        (!self.selection.is_empty())
            .then(|| removal(self.selection.clone(), InputType::DeleteByCut))
    }

    /// The edit that puts `replacement` over `range` (UTF-16 offsets), else over the selection,
    /// and the selection after it in UTF-16 offsets as `mode` places it. An end past the text is
    /// the end of the text. The text of the edit has the line breaks that the control keeps.
    ///
    /// # Errors
    ///
    /// [`RangeError::IndexSize`] when `range` starts after it ends.
    pub(crate) fn range_text(
        &self,
        replacement: &str,
        range: Option<(u32, u32)>,
        mode: SelectionMode,
    ) -> Result<(Edit, (u32, u32)), RangeError> {
        let (start, end) = range.unwrap_or_else(|| self.selection_utf16());
        if start > end {
            return Err(RangeError::IndexSize);
        }
        let range = self.from_utf16(start as usize)..self.from_utf16(end as usize);
        // The splice falls on char boundaries, so an offset inside a surrogate pair moves with it.
        let units = |at| u32::try_from(self.to_utf16(at)).unwrap_or(u32::MAX);
        let (start, end) = (units(range.start), units(range.end));
        let text = self.lines.value(replacement);
        let added = u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX);
        let new_end = start.saturating_add(added);
        let selection = match mode {
            SelectionMode::Select => (start, new_end),
            SelectionMode::Start => (start, start),
            SelectionMode::End => (new_end, new_end),
            SelectionMode::Preserve => {
                let (kept_start, kept_end) = self.selection_utf16();
                let moved = |kept: u32, snap: u32| {
                    if kept > end {
                        (kept - (end - start)).saturating_add(added)
                    } else if kept > start {
                        snap
                    } else {
                        kept
                    }
                };
                (moved(kept_start, start), moved(kept_end, new_end))
            }
        };
        let caret = range.start + text.len();
        let edit = Edit {
            input_type: InputType::InsertText,
            range,
            data: Some(text.clone()),
            text,
            selection: caret..caret,
            composition: None,
            before_input_type: InputType::InsertText,
        };
        Ok((edit, selection))
    }

    /// Puts the text of `edit` over its range for a script. It ends the composition, sets the
    /// dirty flag and keeps the edited flag, so a `change` event is due only after an earlier
    /// user edit.
    pub(crate) fn splice(&mut self, edit: &Edit) {
        self.value.replace_range(edit.range.clone(), &edit.text);
        self.selection = edit.selection.clone();
        self.direction = Direction::None;
        self.range_units = None;
        self.composition = None;
        self.upstream = false;
        self.dirty = true;
    }

    /// Writes `edit` into the text, the selection and the composition.
    pub(crate) fn apply(&mut self, edit: &Edit) {
        self.value.replace_range(edit.range.clone(), &edit.text);
        self.selection = edit.selection.clone();
        self.direction = Direction::None;
        self.range_units = None;
        self.composition.clone_from(&edit.composition);
        self.edited = true;
        self.touched = true;
        self.dirty = true;
        self.upstream = false;
    }

    /// Writes `edit` as [`apply`](Self::apply) does and gives the selection `direction`.
    pub(crate) fn restore(&mut self, edit: &Edit, direction: Direction) {
        self.apply(edit);
        self.direction = direction;
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]

    use super::*;
    use crate::tests::{at, caret_at, lines_at};
    use inca_node::input_text::LineBreaks;
    use rstest::rstest;

    #[test]
    fn insert_replaces_the_selection() {
        let edit = at("abcd", 1..3, false)
            .insert("x", InputType::InsertText)
            .unwrap();
        let want = Edit {
            input_type: InputType::InsertText,
            range: 1..3,
            text: "x".to_owned(),
            selection: 2..2,
            composition: None,
            data: Some("x".to_owned()),
            before_input_type: InputType::InsertText,
        };
        assert_eq!(edit, want);
    }

    #[test]
    fn an_edit_sets_the_dirty_flag() {
        let mut state = caret_at("ab", 2);
        assert!(!state.dirty());
        state.apply(&state.insert("x", InputType::InsertText).unwrap());
        assert!(state.dirty());
    }

    #[test]
    fn a_range_replacement_sets_the_dirty_flag() {
        let mut state = caret_at("ab", 2);
        let (edit, _) = state.range_text("x", None, SelectionMode::End).unwrap();
        state.splice(&edit);
        assert!(state.dirty());
    }

    #[test]
    fn a_range_replacement_of_a_multi_line_state_keeps_its_line_breaks() {
        let state = TextControlState::new(LineBreaks::Keep);
        let (edit, selected) = state
            .range_text("a\r\nb", None, SelectionMode::End)
            .unwrap();
        assert_eq!((edit.text.as_str(), selected), ("a\nb", (3, 3)));
    }

    #[test]
    fn a_deleted_range_leaves_the_caret_at_its_start() {
        let edit = caret_at("abc", 2).delete_range(0..3).unwrap();

        assert_eq!(
            edit,
            Edit {
                input_type: InputType::DeleteContent,
                range: 0..3,
                text: String::new(),
                selection: 0..0,
                composition: None,
                data: None,
                before_input_type: InputType::DeleteContent,
            }
        );
    }

    #[test]
    fn an_empty_range_deletes_nothing() {
        assert_eq!(caret_at("abc", 2).delete_range(2..2), None);
    }

    #[test]
    fn line_break_puts_an_lf_over_the_selection_with_no_data() {
        let edit = at("abcd", 1..3, false).line_break().unwrap();
        let want = Edit {
            input_type: InputType::InsertLineBreak,
            range: 1..3,
            text: "\n".to_owned(),
            selection: 2..2,
            composition: None,
            data: None,
            before_input_type: InputType::InsertLineBreak,
        };
        assert_eq!(edit, want);
    }

    #[test]
    fn typed_line_break_is_an_insert_text_before_and_a_line_break_after() {
        let edit = at("abcd", 1..3, false).typed_line_break(None).unwrap();
        let (before, after) = (edit.payload(true), edit.payload(false));
        assert_eq!((edit.range.clone(), edit.text.as_str()), (1..3, "\n"));
        assert_eq!(
            (before.input_type, before.data),
            (InputType::InsertText, Some("\n".to_owned()))
        );
        assert_eq!(
            (after.input_type, after.data),
            (InputType::InsertLineBreak, None)
        );
    }

    #[test]
    fn typed_line_break_replaces_the_given_utf16_range() {
        let edit = at("aébc", 3..3, false)
            .typed_line_break(Some(1..3))
            .unwrap();
        assert_eq!((edit.range, edit.text.as_str()), (1..4, "\n"));
    }

    #[test]
    fn every_other_edit_has_the_input_type_of_its_beforeinput_as_its_own() {
        let state = at("abcd", 1..3, false);
        let edits = [
            state.insert("x", InputType::InsertFromPaste).unwrap(),
            state.replace(None, "x").unwrap(),
            state.compose(None, "x", None),
            state.delete(false, Unit::Grapheme),
            state.cut().unwrap(),
            state.line_break().unwrap(),
            state.range_text("x", None, SelectionMode::End).unwrap().0,
        ];
        for edit in edits {
            assert_eq!(edit.before_input_type, edit.input_type);
        }
    }

    #[test]
    fn insert_replaces_the_composition() {
        let mut state = caret_at("abcd", 3);
        state.composition = Some(1..3);
        let edit = state.insert("x", InputType::InsertFromPaste).unwrap();
        assert_eq!(edit.range, 1..3);
        assert_eq!(edit.input_type, InputType::InsertFromPaste);
    }

    #[test]
    fn insert_of_nothing_over_nothing_is_no_edit() {
        assert_eq!(caret_at("ab", 1).insert("", InputType::InsertText), None);
    }

    #[test]
    fn replace_converts_its_utf16_range() {
        let edit = caret_at("a😀b", 0).replace(Some(1..3), "x").unwrap();
        assert_eq!(edit.range, 1..5);
        assert_eq!(edit.selection, 2..2);
        assert_eq!(edit.input_type, InputType::InsertText);
    }

    #[test]
    fn replace_while_composing_is_a_composition_edit() {
        let mut state = caret_at("abk", 3);
        state.composition = Some(2..3);
        let edit = state.replace(None, "か").unwrap();
        assert_eq!(edit.input_type, InputType::InsertCompositionText);
        assert_eq!(edit.range, 2..3);
        assert_eq!(edit.composition, None);
    }

    #[rstest]
    #[case::default_caret("ab", 1..2, None, "k", None, (1..2, 2..2, Some(1..2)))]
    #[case::selected("", 0..0, None, "か", Some(0..1), (0..0, 0..3, Some(0..3)))]
    #[case::empty_text("ab", 1..2, None, "", None, (1..2, 1..1, None))]
    #[case::explicit_range("a😀b", 0..0, Some(1..3), "k", None, (1..5, 2..2, Some(1..2)))]
    fn compose_marks_the_new_text(
        #[case] value: &str,
        #[case] selection: Range<usize>,
        #[case] range: Option<Range<usize>>,
        #[case] text: &str,
        #[case] selected: Option<Range<usize>>,
        #[case] want: (Range<usize>, Range<usize>, Option<Range<usize>>),
    ) {
        let edit = at(value, selection, false).compose(range, text, selected);
        assert_eq!(edit.input_type, InputType::InsertCompositionText);
        assert_eq!(edit.text, text);
        assert_eq!((edit.range, edit.selection, edit.composition), want);
    }

    #[rstest]
    #[case::back("abc", 2..2, false, 1..2, InputType::DeleteContentBackward)]
    #[case::back_combining("e\u{301}x", 3..3, false, 1..3, InputType::DeleteContentBackward)]
    #[case::forward_combining("e\u{301}x", 0..0, true, 0..3, InputType::DeleteContentForward)]
    #[case::selection("abcd", 1..3, false, 1..3, InputType::DeleteContentBackward)]
    fn delete_removes_the_range_of_its_direction(
        #[case] value: &str,
        #[case] selection: Range<usize>,
        #[case] forward: bool,
        #[case] want: Range<usize>,
        #[case] input_type: InputType,
    ) {
        let edit = at(value, selection, false).delete(forward, Unit::Grapheme);
        assert_eq!(edit.range, want);
        assert_eq!(edit.input_type, input_type);
        assert_eq!(edit.text, "");
        assert_eq!(edit.selection, want.start..want.start);
        assert_eq!(edit.composition, None);
    }

    #[rstest]
    #[case::back_at_start(0, false, 0..0)]
    #[case::forward_at_end(3, true, 3..3)]
    fn delete_at_an_edge_is_an_empty_edit(
        #[case] caret: usize,
        #[case] forward: bool,
        #[case] want: Range<usize>,
    ) {
        assert_eq!(
            caret_at("abc", caret).delete(forward, Unit::Grapheme).range,
            want
        );
    }

    #[rstest]
    #[case::back("foo bar baz", 11..11, false, 8..11, InputType::DeleteWordBackward)]
    #[case::forward("foo bar baz", 0..0, true, 0..3, InputType::DeleteWordForward)]
    #[case::selection_back("foo bar baz", 1..6, false, 1..6, InputType::DeleteContentBackward)]
    #[case::selection_forward("foo bar baz", 1..6, true, 1..6, InputType::DeleteContentForward)]
    fn delete_by_word_removes_up_to_the_stop(
        #[case] value: &str,
        #[case] selection: Range<usize>,
        #[case] forward: bool,
        #[case] want: Range<usize>,
        #[case] input_type: InputType,
    ) {
        let edit = at(value, selection, false).delete(forward, Unit::Word(Words::Segmented));
        assert_eq!(edit.range, want);
        assert_eq!(edit.input_type, input_type);
    }

    #[rstest]
    #[case::back_at_start(0, false, 0..0)]
    #[case::forward_at_end(3, true, 3..3)]
    fn delete_by_word_at_an_edge_is_an_empty_edit(
        #[case] caret: usize,
        #[case] forward: bool,
        #[case] want: Range<usize>,
    ) {
        let edit = caret_at("abc", caret).delete(forward, Unit::Word(Words::Segmented));
        assert_eq!(edit.range, want);
    }

    #[rstest]
    #[case::back(11, false, 0..11, InputType::DeleteWordBackward)]
    #[case::forward(4, true, 4..11, InputType::DeleteWordForward)]
    fn delete_by_whole_word_removes_to_the_end_of_the_value(
        #[case] caret: usize,
        #[case] forward: bool,
        #[case] want: Range<usize>,
        #[case] input_type: InputType,
    ) {
        let edit = caret_at("foo bar baz", caret).delete(forward, Unit::Word(Words::Whole));
        assert_eq!(edit.range, want);
        assert_eq!(edit.input_type, input_type);
    }

    #[rstest]
    #[case::after_an_lf("foo\nbar", 4, 3..4)]
    #[case::after_an_empty_line("foo\n\nbar", 5, 4..5)]
    #[case::inside_a_line("foo\nbar", 7, 4..7)]
    #[case::after_the_first_line("foo\nbar", 3, 0..3)]
    fn delete_by_word_back_after_an_lf_removes_the_lf_alone(
        #[case] value: &str,
        #[case] caret: usize,
        #[case] want: Range<usize>,
    ) {
        let edit = lines_at(value, caret..caret).delete(false, Unit::Word(Words::Segmented));
        assert_eq!(edit.range, want);
        assert_eq!(edit.input_type, InputType::DeleteWordBackward);
    }

    #[test]
    fn delete_by_word_back_with_a_selection_removes_the_selection() {
        let edit = lines_at("foo\nbar", 2..5).delete(false, Unit::Word(Words::Segmented));
        assert_eq!(edit.range, 2..5);
        assert_eq!(edit.input_type, InputType::DeleteContentBackward);
    }

    #[test]
    fn cut_takes_the_selection() {
        let edit = at("abcd", 1..3, false).cut().unwrap();
        assert_eq!(edit.input_type, InputType::DeleteByCut);
        assert_eq!(edit.range, 1..3);
        assert_eq!(edit.selection, 1..1);
    }

    #[test]
    fn cut_of_an_empty_selection_is_no_edit() {
        assert!(at("abcd", 2..2, false).cut().is_none());
    }

    #[test]
    fn apply_writes_the_edit() {
        let mut state = at("abcd", 1..3, true);
        state.composition = Some(1..2);
        state.apply(&Edit {
            input_type: InputType::InsertCompositionText,
            range: 1..3,
            text: "xy".to_owned(),
            selection: 3..3,
            composition: Some(1..3),
            data: None,
            before_input_type: InputType::InsertCompositionText,
        });
        assert_eq!(state.value(), "axyd");
        assert_eq!(state.selection(), 3..3);
        assert!(!state.reversed());
        assert_eq!(state.composition(), Some(1..3));
    }

    #[rstest]
    #[case::select(SelectionMode::Select, 0..0, (1, 4))]
    #[case::start(SelectionMode::Start, 0..0, (1, 1))]
    #[case::end(SelectionMode::End, 0..0, (4, 4))]
    #[case::preserve_before(SelectionMode::Preserve, 0..1, (0, 1))]
    #[case::preserve_inside(SelectionMode::Preserve, 2..2, (1, 4))]
    #[case::preserve_after(SelectionMode::Preserve, 4..5, (5, 6))]
    #[case::preserve_around(SelectionMode::Preserve, 1..6, (1, 7))]
    fn range_text_places_the_selection_by_the_mode(
        #[case] mode: SelectionMode,
        #[case] selection: Range<usize>,
        #[case] want: (u32, u32),
    ) {
        let state = at("abcdef", selection, false);
        let (edit, selected) = state.range_text("XYZ", Some((1, 3)), mode).unwrap();

        assert_eq!((edit.range, edit.text.as_str()), (1..3, "XYZ"));
        assert_eq!(selected, want);
    }

    #[rstest]
    #[case::select(SelectionMode::Select, (3, 4))]
    #[case::start(SelectionMode::Start, (3, 3))]
    #[case::end(SelectionMode::End, (4, 4))]
    fn range_text_inside_a_pair_places_the_selection_at_the_inserted_text(
        #[case] mode: SelectionMode,
        #[case] want: (u32, u32),
    ) {
        let state = at("a😀b", 0..0, false);
        let (_, selected) = state.range_text("X", Some((2, 2)), mode).unwrap();

        assert_eq!(selected, want);
    }

    #[test]
    fn range_text_with_a_start_after_the_end_is_refused() {
        let state = at("abc", 0..0, false);

        assert_eq!(
            state.range_text("x", Some((2, 1)), SelectionMode::End),
            Err(RangeError::IndexSize)
        );
    }

    #[test]
    fn range_text_clamps_an_end_past_the_text() {
        let state = at("abc", 0..0, false);
        let (edit, selected) = state
            .range_text("x", Some((1, 99)), SelectionMode::End)
            .unwrap();

        assert_eq!(edit.range, 1..3);
        assert_eq!(selected, (2, 2));
    }

    #[test]
    fn range_text_without_a_range_replaces_the_selection() {
        let state = at("abc", 1..2, false);
        let (edit, selected) = state.range_text("xy", None, SelectionMode::Select).unwrap();

        assert_eq!(edit.range, 1..2);
        assert_eq!(selected, (1, 3));
    }

    #[test]
    fn range_text_counts_the_replacement_in_utf16_units_without_line_breaks() {
        let state = at("abc", 3..3, false);
        let (edit, selected) = state
            .range_text("😀\r\n", None, SelectionMode::End)
            .unwrap();

        assert_eq!(edit.text, "😀");
        assert_eq!(selected, (5, 5));
    }
}
