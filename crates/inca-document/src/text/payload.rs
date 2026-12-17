// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `inputType` and the data of an edit, and the cut of an edit to the `maxlength` of its
//! control.

use std::ops::Range;

/// The `inputType` of an edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputType {
    InsertText,
    InsertFromPaste,
    InsertCompositionText,
    /// A line break (Enter).
    InsertLineBreak,
    /// A deletion with no direction.
    DeleteContent,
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
            Self::DeleteContent => "deleteContent",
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
    /// The `inputType` of the `beforeinput` of this edit.
    pub before_input_type: InputType,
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
            input_type: if before {
                self.before_input_type
            } else {
                self.input_type
            },
            is_composing: self.input_type == InputType::InsertCompositionText,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use inca_node::input_text::LineBreaks;

    use super::*;
    use crate::TextControlState;
    use crate::tests::lines_at;
    use rstest::rstest;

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
            before_input_type: input_type,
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
    #[case(InputType::DeleteContent, "deleteContent")]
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

    #[test]
    fn a_cut_typed_text_keeps_the_full_text_for_beforeinput_and_the_cut_one_for_input() {
        let edit = lines_at("ab", 2..2)
            .insert("cdef", InputType::InsertText)
            .unwrap();
        let cut = edit.limited("ab", 4).unwrap();

        assert_eq!(cut.payload(true).data.as_deref(), Some("cdef"));
        assert_eq!(cut.payload(false).data.as_deref(), Some("cd"));
    }

    /// The edit of a paste of `x\r\ny` into `ab`, cut to four units.
    fn cut_paste() -> Edit {
        let raw = "x\r\ny";
        let edit = lines_at("ab", 2..2)
            .insert(&LineBreaks::Keep.pasted(raw), InputType::InsertFromPaste)
            .unwrap();
        Edit {
            data: Some(raw.to_owned()),
            ..edit
        }
        .limited("ab", 4)
        .unwrap()
    }

    #[test]
    fn a_cut_paste_counts_a_crlf_as_one_lf() {
        assert_eq!(cut_paste().payload(false).data.as_deref(), Some("x\n"));
    }

    #[test]
    fn a_cut_paste_keeps_the_raw_text_for_beforeinput() {
        assert_eq!(cut_paste().payload(true).data.as_deref(), Some("x\r\ny"));
    }

    #[rstest]
    #[case::enter(TextControlState::line_break)]
    #[case::typed(|state: &TextControlState| state.typed_line_break(None))]
    fn a_line_break_with_no_room_is_refused(
        #[case] line_break: fn(&TextControlState) -> Option<Edit>,
    ) {
        let state = lines_at("abcd", 4..4);

        assert_eq!(line_break(&state).unwrap().limited("abcd", 4), None);
    }
}
