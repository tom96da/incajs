// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The edits of an input value and their event payloads.

use std::ops::Range;

use inca_node::input_text::sanitized;

use super::TextControlState;
use super::selection::Direction;
use super::state::bytes_of_units;
use super::word::Words;

/// The `inputType` of an edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputType {
    InsertText,
    InsertFromPaste,
    InsertCompositionText,
    /// A line break (Enter).
    InsertLineBreak,
    DeleteContentBackward,
    DeleteContentForward,
    DeleteWordBackward,
    DeleteWordForward,
    DeleteByCut,
    HistoryUndo,
    HistoryRedo,
}

impl InputType {
    /// The `inputType` string of the variant.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InsertText => "insertText",
            Self::InsertFromPaste => "insertFromPaste",
            Self::InsertCompositionText => "insertCompositionText",
            Self::InsertLineBreak => "insertLineBreak",
            Self::DeleteContentBackward => "deleteContentBackward",
            Self::DeleteContentForward => "deleteContentForward",
            Self::DeleteWordBackward => "deleteWordBackward",
            Self::DeleteWordForward => "deleteWordForward",
            Self::DeleteByCut => "deleteByCut",
            Self::HistoryUndo => "historyUndo",
            Self::HistoryRedo => "historyRedo",
        }
    }
}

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

/// A change to the value and the state after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub input_type: InputType,
    /// The bytes of the value that `text` replaces.
    pub range: Range<usize>,
    pub text: String,
    /// The selection after the edit.
    pub selection: Range<usize>,
    /// The composition after the edit.
    pub composition: Option<Range<usize>>,
    /// The `data` of the `beforeinput` of this edit.
    pub data: Option<String>,
}

/// The fields of `beforeinput` and `input`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputPayload {
    /// The inserted text, `None` for a deletion and a line break, and on `input` for an
    /// empty composition text.
    pub data: Option<String>,
    /// The kind of edit.
    pub input_type: InputType,
    /// A composition is active.
    pub is_composing: bool,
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
    }
}

impl Edit {
    /// The fields of the `beforeinput` of this edit when `before` is true, else
    /// of its `input`.
    #[must_use]
    pub fn payload(&self, before: bool) -> InputPayload {
        let data = if before {
            self.data.clone()
        } else {
            match self.input_type {
                InputType::InsertText => Some(self.text.clone()),
                InputType::InsertFromPaste if !self.text.is_empty() => Some(self.text.clone()),
                InputType::InsertCompositionText
                    if !self.text.is_empty()
                        || self.data.as_deref().is_some_and(|data| data != self.text) =>
                {
                    Some(self.text.clone())
                }
                _ => None,
            }
        };
        InputPayload {
            data,
            input_type: self.input_type,
            is_composing: self.input_type == InputType::InsertCompositionText,
        }
    }
}

impl Edit {
    /// The edit cut to the maximum value length `max` (UTF-16 units) over `value`, the text that
    /// the edit applies to. An insertion is cut to the longest prefix of whole chars that fits.
    /// `None` when nothing of it fits and it replaces no selection, which refuses the insertion.
    /// The commit of a composition
    /// is never refused and puts no text over the composition when nothing fits. Every other
    /// edit is returned as it is.
    #[must_use]
    pub(crate) fn limited(&self, value: &str, max: u32) -> Option<Edit> {
        let commit = self.input_type == InputType::InsertCompositionText;
        let limited = match self.input_type {
            InputType::InsertText | InputType::InsertFromPaste | InputType::InsertLineBreak => true,
            _ => commit && self.composition.is_none(),
        };
        if !limited {
            return Some(self.clone());
        }
        let kept = value.encode_utf16().count() - value[self.range.clone()].encode_utf16().count();
        let mut room = (max as usize).saturating_sub(kept);
        let mut end = 0;
        for char in self.text.chars() {
            room = match room.checked_sub(char.len_utf16()) {
                Some(room) => room,
                None => break,
            };
            end += char.len_utf8();
        }
        if end == self.text.len() {
            return Some(self.clone());
        }
        if end == 0 && !commit && self.range.is_empty() {
            return None;
        }
        let caret = self.range.start + end;
        Some(Edit {
            text: self.text[..end].to_owned(),
            selection: caret..caret,
            ..self.clone()
        })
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
        })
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
    /// the end of the text. The text of the edit has no CR and LF.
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
        let length = u32::try_from(self.len_utf16()).unwrap_or(u32::MAX);
        let (start, end) = (start.min(length), end.min(length));
        let text = sanitized(replacement);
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
        let range = self.from_utf16(start as usize)..self.from_utf16(end as usize);
        let caret = range.start + text.len();
        let edit = Edit {
            input_type: InputType::InsertText,
            range,
            data: Some(text.clone()),
            text,
            selection: caret..caret,
            composition: None,
        };
        Ok((edit, selection))
    }

    /// Puts the text of `edit` over its range for a script. It ends the composition and leaves the
    /// edited flag unset, so no `change` event follows.
    pub(crate) fn splice(&mut self, edit: &Edit) {
        self.value.replace_range(edit.range.clone(), &edit.text);
        self.selection = edit.selection.clone();
        self.direction = Direction::None;
        self.range_units = None;
        self.composition = None;
    }

    /// Writes `edit` into the text, the selection and the composition.
    pub(crate) fn apply(&mut self, edit: &Edit) {
        self.value.replace_range(edit.range.clone(), &edit.text);
        self.selection = edit.selection.clone();
        self.direction = Direction::None;
        self.range_units = None;
        self.composition.clone_from(&edit.composition);
        self.edited = true;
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
    use crate::tests::{at, caret_at};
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
        };
        assert_eq!(edit, want);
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
        });
        assert_eq!(state.value(), "axyd");
        assert_eq!(state.selection(), 3..3);
        assert!(!state.reversed());
        assert_eq!(state.composition(), Some(1..3));
    }

    #[rstest]
    #[case::insert_before(InputType::InsertText, "x", Some("x"), true, Some("x"))]
    #[case::insert_after(InputType::InsertText, "x", Some("x"), false, Some("x"))]
    #[case::paste_before(InputType::InsertFromPaste, "x y", Some("x\ny"), true, Some("x\ny"))]
    #[case::paste_after(InputType::InsertFromPaste, "x y", Some("x\ny"), false, Some("x y"))]
    #[case::cut_insert_after(InputType::InsertText, "", Some("x"), false, Some(""))]
    #[case::cut_paste_after(InputType::InsertFromPaste, "", Some("xyz"), false, None)]
    #[case::delete_before(InputType::DeleteContentBackward, "", None, true, None)]
    #[case::delete_after(InputType::DeleteContentBackward, "", None, false, None)]
    #[case::empty_composition_before(
        InputType::InsertCompositionText,
        "",
        Some(""),
        true,
        Some("")
    )]
    #[case::empty_composition_after(InputType::InsertCompositionText, "", Some(""), false, None)]
    #[case::cut_commit_before(InputType::InsertCompositionText, "x", Some("xy"), true, Some("xy"))]
    #[case::cut_commit_after(InputType::InsertCompositionText, "x", Some("xy"), false, Some("x"))]
    #[case::commit_with_no_room_after(
        InputType::InsertCompositionText,
        "",
        Some("x"),
        false,
        Some("")
    )]
    fn an_edit_payload_reads_data_per_event(
        #[case] input_type: InputType,
        #[case] text: &str,
        #[case] data: Option<&str>,
        #[case] before: bool,
        #[case] want: Option<&str>,
    ) {
        let edit = Edit {
            input_type,
            range: 0..0,
            text: text.to_owned(),
            selection: 0..0,
            composition: None,
            data: data.map(str::to_owned),
        };
        let payload = edit.payload(before);
        assert_eq!(payload.data.as_deref(), want);
        assert_eq!(payload.input_type, input_type);
        assert_eq!(
            payload.is_composing,
            input_type == InputType::InsertCompositionText
        );
    }

    #[rstest]
    #[case::undo(InputType::HistoryUndo)]
    #[case::redo(InputType::HistoryRedo)]
    fn a_history_edit_has_no_data_on_either_event(#[case] input_type: InputType) {
        let edit = crate::text::unchanged(input_type, 0..0);

        for before in [true, false] {
            let payload = edit.payload(before);
            assert_eq!((payload.data, payload.is_composing), (None, false));
        }
    }

    #[rstest]
    #[case(InputType::InsertText, "insertText")]
    #[case(InputType::InsertFromPaste, "insertFromPaste")]
    #[case(InputType::InsertCompositionText, "insertCompositionText")]
    #[case(InputType::InsertLineBreak, "insertLineBreak")]
    #[case(InputType::DeleteContentBackward, "deleteContentBackward")]
    #[case(InputType::DeleteContentForward, "deleteContentForward")]
    #[case(InputType::DeleteWordBackward, "deleteWordBackward")]
    #[case(InputType::DeleteWordForward, "deleteWordForward")]
    #[case(InputType::DeleteByCut, "deleteByCut")]
    #[case(InputType::HistoryUndo, "historyUndo")]
    #[case(InputType::HistoryRedo, "historyRedo")]
    fn input_type_names_follow_input_events(#[case] input_type: InputType, #[case] want: &str) {
        assert_eq!(input_type.as_str(), want);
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

    #[rstest]
    #[case::cut("ab", 2..2, "cdef", 4, Some(("cd", 4)))]
    #[case::fits("ab", 2..2, "cd", 4, Some(("cd", 4)))]
    #[case::no_room("abcd", 4..4, "x", 4, None)]
    #[case::selection_counts_as_room("abcd", 1..3, "xyz", 4, Some(("xy", 3)))]
    #[case::value_over_the_maximum("abcdef", 6..6, "x", 4, None)]
    #[case::selection_removed_over_the_maximum("abcdef", 1..3, "x", 4, Some(("", 1)))]
    #[case::pair_does_not_fit("ab", 2..2, "😀", 3, None)]
    #[case::pair_is_not_split("ab", 2..2, "x😀", 3, Some(("x", 3)))]
    fn limited_cuts_an_insertion_to_the_room_left(
        #[case] value: &str,
        #[case] selection: Range<usize>,
        #[case] text: &str,
        #[case] max: u32,
        #[case] want: Option<(&str, usize)>,
    ) {
        let edit = at(value, selection, false)
            .insert(text, InputType::InsertText)
            .unwrap();

        assert_eq!(
            edit.limited(value, max)
                .map(|edit| (edit.text, edit.selection, edit.data)),
            want.map(|(cut, caret)| (cut.to_owned(), caret..caret, Some(text.to_owned())))
        );
    }

    #[rstest]
    #[case::paste(InputType::InsertFromPaste)]
    #[case::line_break(InputType::InsertLineBreak)]
    fn limited_cuts_a_paste_and_a_line_break(#[case] input_type: InputType) {
        let edit = caret_at("ab", 2).insert("xyz", input_type).unwrap();

        assert_eq!(edit.limited("ab", 4).unwrap().text, "xy");
    }

    #[test]
    fn limited_leaves_a_deletion_as_it_is() {
        let edit = caret_at("abcdef", 6).delete(false, Unit::Grapheme);

        assert_eq!(edit.limited("abcdef", 4), Some(edit));
    }

    #[rstest]
    #[case::undo(InputType::HistoryUndo)]
    #[case::redo(InputType::HistoryRedo)]
    fn limited_leaves_a_history_edit_as_it_is(#[case] input_type: InputType) {
        let edit = crate::text::unchanged(input_type, 0..0);

        assert_eq!(edit.limited("abcdef", 4), Some(edit));
    }

    #[test]
    fn limited_leaves_a_composition_that_is_still_marked() {
        let edit = caret_at("ab", 2).compose(None, "cdef", None);

        assert_eq!(edit.limited("ab", 4), Some(edit));
    }

    #[test]
    fn limited_cuts_the_commit_of_a_composition() {
        let mut state = caret_at("abcdef", 6);
        state.composition = Some(2..6);
        let edit = state.replace(None, "cdef").unwrap();
        let limited = edit.limited("abcdef", 4).unwrap();

        assert_eq!(
            (
                limited.text,
                limited.range,
                limited.selection,
                limited.composition
            ),
            ("cd".to_owned(), 2..6, 4..4, None)
        );
    }

    #[test]
    fn limited_puts_no_text_for_a_commit_with_no_room() {
        let mut state = caret_at("abcdx", 5);
        state.composition = Some(4..5);
        let edit = state.replace(None, "x").unwrap();
        let limited = edit.limited("abcdx", 4).unwrap();

        assert_eq!(
            (
                limited.text,
                limited.range,
                limited.selection,
                limited.composition,
                limited.data
            ),
            (String::new(), 4..5, 4..4, None, Some("x".to_owned()))
        );
    }
}
