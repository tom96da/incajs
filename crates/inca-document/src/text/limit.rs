// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The cut of an edit to the maximum length of a value.

use super::payload::{Edit, InputType};

impl Edit {
    /// The edit cut to the maximum value length `max` (UTF-16 units) over `value`, the text that
    /// the edit applies to. An insertion is cut to the longest prefix of whole chars that fits.
    /// `None` when nothing of it fits and it replaces no selection, which refuses the insertion.
    /// The commit of a composition is never refused and puts no text over the composition when
    /// nothing fits. Every other edit is returned as it is.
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::ops::Range;

    use super::*;
    use crate::tests::{at, caret_at};
    use crate::text::Unit;
    use rstest::rstest;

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
