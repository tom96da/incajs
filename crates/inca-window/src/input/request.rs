// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The requests of the platform's text input at a text control.

use crate::dispatch::EventDispatcher;
use gpui::App;
use gpui::Window;
use inca_document::EventPayload;
use inca_document::InputPayload;
use inca_document::InputType;
use inca_gpui::InputRequest;
use inca_node::NodeId;

impl EventDispatcher {
    /// Applies a call of the platform's text input at `node`. A disabled control, and a `readonly`
    /// one with a running composition, take a selection only. An idle `readonly` one also fires
    /// `beforeinput` for typed text. A typed text that is only a line break in a multi-line
    /// control is a line break. An `input` that takes no text takes nothing.
    pub(crate) fn apply_input_request(
        &self,
        node: NodeId,
        request: InputRequest,
        window: &mut Window,
        cx: &mut App,
    ) {
        let lines = self.lines_of(node);
        match request {
            InputRequest::Select(range) => {
                if !self.takes_text(node) {
                    return;
                }
                let range = self.text_control_state(node).range_from_utf16(&range);
                self.cells.document.with_mut(
                    |document, (node, start, end)| {
                        document.select_text_control_bytes(node, start, end);
                    },
                    (node, range.start, range.end),
                );
                self.text_changed(node, window, cx);
            }
            InputRequest::Replace { text, .. } if self.readonly_idle(node) => {
                let text = lines.typed(&text);
                if !text.is_empty() {
                    let payload = EventPayload::Input(InputPayload {
                        data: Some(text),
                        input_type: InputType::InsertText,
                        is_composing: false,
                    });
                    self.fire(node, "beforeinput", &payload, window, cx);
                }
            }
            // A disabled control loses its focus at the next frame, so a request to end its
            // composition still ends it. A `readonly` one keeps it, as in Chromium.
            InputRequest::Unmark if matches!(self.input_flags(node), Some((Some(_), _, true))) => {
                self.apply_unmark(node, window, cx);
            }
            _ if !self.editable(node) => {}
            InputRequest::Replace { range, text } => {
                let composing = self.composing(node);
                // An `input` drops the Tab and Enter the platform passes as text and keeps its
                // selection.
                let text = if composing {
                    lines.composed(&text)
                } else {
                    lines.typed(&text)
                };
                if composing {
                    self.fire_composition(node, "compositionupdate", &text, window, cx);
                } else if text.is_empty() {
                    return;
                }
                let state = self.text_control_state(node);
                let edit = if !composing && self.is_multiline(node) && text == "\n" {
                    state.typed_line_break(range)
                } else {
                    state.replace(range, &text)
                };
                if let Some(edit) = edit {
                    self.run_edit(node, &edit, None, window, cx);
                }
                if composing {
                    self.fire_composition(node, "compositionend", &text, window, cx);
                }
            }
            InputRequest::Mark {
                range,
                text,
                selected,
            } => self.apply_mark(node, range, &text, selected, window, cx),
            InputRequest::Unmark => self.apply_unmark(node, window, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::tests::input::{edited, input_scene, keydown, log, record, replace, row};
    use crate::tests::input::{set_maxlength, textarea_scene, types};
    use gpui::TestAppContext;
    use inca_gpui::InputRequest;
    use inca_test_macros::gpui_cases;

    #[gpui::test]
    fn typing_inserts_at_the_caret(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.focus(cx, s.input);
        s.select(1, 1);
        s.key(cx, "x");
        assert_eq!(edited(&s), ("axb".to_owned(), 2..2, false));
    }

    #[gpui::test]
    fn typing_replaces_the_selection(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        s.focus(cx, s.input);
        s.select(0, 2);
        s.key(cx, "x");
        assert_eq!(edited(&s), ("xc".to_owned(), 1..1, false));
    }

    #[gpui::test]
    fn a_typed_control_character_inserts_nothing(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.select(1, 3);
        let before = s.state();
        s.request(cx, replace("\n"));
        assert_eq!(s.state(), before);
    }

    #[gpui::test]
    fn a_typed_text_drops_its_control_characters(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.select(1, 1);
        s.request(cx, replace("x\ty"));
        assert_eq!(edited(&s), ("axyb".to_owned(), 3..3, false));
    }

    #[gpui::test]
    fn typing_into_a_readonly_input_fires_only_beforeinput(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.set_attribute("readonly");
        record(&s, s.input, &["keydown", "beforeinput", "input"]);
        s.focus(cx, s.input);
        s.key(cx, "x");
        assert_eq!(
            log(&s),
            [
                keydown(false, ""),
                row(
                    "beforeinput",
                    Some("insertText"),
                    Some("x"),
                    Some(false),
                    true,
                    ""
                ),
            ]
        );
        assert_eq!(s.state().value(), "");
    }

    #[gpui::test]
    fn a_typed_control_character_into_a_readonly_input_fires_nothing(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.set_attribute("readonly");
        record(&s, s.input, &["beforeinput"]);
        s.request(cx, replace("\n"));
        assert_eq!(types(&s), Vec::<String>::new());
    }

    #[gpui::test]
    fn typing_past_maxlength_inserts_the_text_that_fits(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        set_maxlength(&s, "4");
        record(&s, s.input, &["beforeinput", "input"]);
        s.focus(cx, s.input);
        s.select(2, 2);
        s.request(cx, replace("cdef"));
        assert_eq!(
            log(&s),
            [
                row(
                    "beforeinput",
                    Some("insertText"),
                    Some("cdef"),
                    Some(false),
                    true,
                    "ab"
                ),
                row(
                    "input",
                    Some("insertText"),
                    Some("cd"),
                    Some(false),
                    false,
                    "abcd"
                ),
            ]
        );
        assert_eq!(edited(&s), ("abcd".to_owned(), 4..4, false));
    }

    #[gpui::test]
    fn typing_at_maxlength_fires_beforeinput_only(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        set_maxlength(&s, "4");
        record(&s, s.input, &["keydown", "beforeinput", "input"]);
        s.focus(cx, s.input);
        s.select(4, 4);
        s.key(cx, "x");
        assert_eq!(
            log(&s),
            [
                keydown(false, "abcd"),
                row(
                    "beforeinput",
                    Some("insertText"),
                    Some("x"),
                    Some(false),
                    true,
                    "abcd"
                ),
            ]
        );
        assert_eq!(edited(&s), ("abcd".to_owned(), 4..4, false));
    }

    #[gpui::test]
    fn typing_over_a_script_value_past_maxlength_fires_beforeinput_only(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcdef");
        set_maxlength(&s, "4");
        record(&s, s.input, &["beforeinput", "input"]);
        s.focus(cx, s.input);
        s.select(6, 6);
        s.key(cx, "x");
        assert_eq!(types(&s), ["beforeinput"]);
        assert_eq!(edited(&s), ("abcdef".to_owned(), 6..6, false));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::line_feed("\n")]
    #[case::carriage_return("\r")]
    #[case::crlf("\r\n")]
    fn a_typed_lone_line_break_in_a_textarea_is_a_line_break(cx: &mut TestAppContext, text: &str) {
        let s = textarea_scene(cx, "ab");
        s.select(1, 1);
        record(&s, s.input, &["beforeinput", "input"]);
        s.request(cx, replace(text));
        let line = |kind, input_type, data, cancelable, value| {
            row(kind, Some(input_type), data, Some(false), cancelable, value)
        };
        assert_eq!(
            log(&s),
            [
                line("beforeinput", "insertText", Some("\n"), true, "ab"),
                line("input", "insertLineBreak", None, false, "a\nb"),
            ]
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::tab("\t", "a\tb")]
    #[case::inner_tab("x\ty", "ax\tyb")]
    #[case::control("x\u{1}y", "ax\u{1}yb")]
    fn a_typed_text_keeps_its_control_characters_in_a_textarea(
        cx: &mut TestAppContext,
        text: &str,
        value: &str,
    ) {
        let s = textarea_scene(cx, "ab");
        s.select(1, 1);
        s.request(cx, replace(text));
        assert_eq!(s.state().value(), value);
    }

    #[gpui::test]
    fn a_typed_line_break_replaces_the_range_of_the_platform(cx: &mut TestAppContext) {
        let s = textarea_scene(cx, "abc");
        s.select(3, 3);
        record(&s, s.input, &["beforeinput", "input"]);
        s.request(
            cx,
            InputRequest::Replace {
                range: Some(1..2),
                text: "\r\n".to_owned(),
            },
        );
        let line = |kind, input_type, data, cancelable, value| {
            row(kind, Some(input_type), data, Some(false), cancelable, value)
        };
        assert_eq!(
            log(&s),
            [
                line("beforeinput", "insertText", Some("\n"), true, "abc"),
                line("input", "insertLineBreak", None, false, "a\nc"),
            ]
        );
    }

    #[gpui::test]
    fn a_typed_line_break_into_a_readonly_textarea_fires_only_beforeinput(cx: &mut TestAppContext) {
        let s = textarea_scene(cx, "ab");
        s.set_attribute("readonly");
        record(&s, s.input, &["beforeinput", "input"]);
        s.request(cx, replace("\n"));
        assert_eq!(
            log(&s),
            [row(
                "beforeinput",
                Some("insertText"),
                Some("\n"),
                Some(false),
                true,
                "ab"
            )]
        );
    }
}
