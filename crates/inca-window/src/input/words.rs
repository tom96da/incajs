// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The word moves and word deletes of a text control.

use crate::dispatch::EventDispatcher;
use gpui::{App, Keystroke, Window};
use inca_document::{Motion, Unit};
use inca_node::NodeId;

impl EventDispatcher {
    /// Runs the word move or the word delete that `keystroke` asks of the text control `node`.
    /// Returns whether the key was one. A `readonly` control moves but deletes nothing.
    pub(super) fn word_key(
        &self,
        node: NodeId,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let modifiers = keystroke.modifiers;
        let word = if cfg!(target_os = "macos") {
            modifiers.alt && !modifiers.control && !modifiers.platform
        } else {
            modifiers.control && !modifiers.alt && !modifiers.platform
        };
        if !word {
            return false;
        }
        let words = self
            .cells
            .document
            .with(inca_document::DocumentState::text_control_words, node);
        match keystroke.key.as_str() {
            key @ ("left" | "right") => {
                let motion = if key == "left" {
                    Motion::WordBack(words)
                } else {
                    Motion::WordForward(words)
                };
                self.cells.document.with_mut(
                    |document, (node, motion, extend)| {
                        let macos = cfg!(target_os = "macos");
                        document.move_text_control_caret(node, motion, extend, macos);
                    },
                    (node, motion, modifiers.shift),
                );
                self.text_changed(node, window, cx);
            }
            key @ ("backspace" | "delete") if !modifiers.shift => {
                if self.editable(node) {
                    let edit = self
                        .text_control_state(node)
                        .delete(key == "delete", Unit::Word(words));
                    self.run_edit(node, &edit, None, window, cx);
                }
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::tests::input::{InputScene, edited, input_scene, keydown, log, record, row};
    use gpui::TestAppContext;
    use inca_test_macros::gpui_cases;

    /// The word modifier of the platform.
    fn word_modifier() -> &'static str {
        if cfg!(target_os = "macos") {
            "alt"
        } else {
            "ctrl"
        }
    }

    /// The other of the two modifiers, which the platform keeps.
    fn other_modifier() -> &'static str {
        if cfg!(target_os = "macos") {
            "ctrl"
        } else {
            "alt"
        }
    }

    /// The chord of the word modifier of the platform with `key`.
    fn word(key: &str) -> String {
        format!("{}-{key}", word_modifier())
    }

    /// The chord of the other of the two modifiers with `key`, which the platform keeps.
    fn other(key: &str) -> String {
        format!("{}-{key}", other_modifier())
    }

    fn typed_as(s: &InputScene, kind: &str) {
        s.cells.document.with_mut(
            |document, (input, kind): (_, String)| {
                document
                    .set_attribute(input, "type", kind.as_str())
                    .unwrap();
            },
            (s.input, kind.to_owned()),
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::back("left", (12, 12), 9..9, false)]
    #[case::forward("right", (0, 0), 3..3, false)]
    #[case::extend_back("shift-left", (12, 12), 9..12, true)]
    #[case::extend_forward("shift-right", (4, 4), 4..7, false)]
    #[case::back_from_a_forward_selection("left", (1, 6), 4..4, false)]
    #[case::forward_from_a_backward_selection("right", (6, 1), 3..3, false)]
    #[case::extend_a_backward_selection("shift-left", (6, 1), 0..6, true)]
    fn a_word_move_goes_from_the_caret(
        cx: &mut TestAppContext,
        key: &str,
        (anchor, focus): (usize, usize),
        selection: std::ops::Range<usize>,
        reversed: bool,
    ) {
        let s = input_scene(cx, "foo bar  baz");
        s.focus(cx, s.input);
        s.select(anchor, focus);
        assert!(s.key(cx, &word(key)));
        assert_eq!(edited(&s), ("foo bar  baz".to_owned(), selection, reversed));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::backspace("backspace", (7, 7), "deleteWordBackward", "foo   baz", 4)]
    #[case::delete("delete", (4, 4), "deleteWordForward", "foo   baz", 4)]
    fn a_word_delete_names_its_input_type(
        cx: &mut TestAppContext,
        key: &str,
        (anchor, focus): (usize, usize),
        input_type: &str,
        value: &str,
        caret: usize,
    ) {
        let s = input_scene(cx, "foo bar  baz");
        record(&s, s.input, &["beforeinput", "input"]);
        s.focus(cx, s.input);
        s.select(anchor, focus);
        s.key(cx, &word(key));
        assert_eq!(
            log(&s),
            [
                row(
                    "beforeinput",
                    Some(input_type),
                    None,
                    Some(false),
                    true,
                    "foo bar  baz"
                ),
                row("input", Some(input_type), None, Some(false), false, value),
            ]
        );
        assert_eq!(edited(&s), (value.to_owned(), caret..caret, false));
    }

    #[gpui::test]
    fn a_word_delete_over_a_selection_removes_the_selection(cx: &mut TestAppContext) {
        let s = input_scene(cx, "foo bar  baz");
        s.focus(cx, s.input);
        s.select(1, 6);
        s.key(cx, &word("backspace"));
        assert_eq!(edited(&s), ("fr  baz".to_owned(), 1..1, false));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::backspace_at_start("backspace", 0, "deleteWordBackward")]
    #[case::delete_at_end("delete", 12, "deleteWordForward")]
    fn a_word_delete_with_nothing_to_delete_fires_only_beforeinput(
        cx: &mut TestAppContext,
        key: &str,
        caret: usize,
        input_type: &str,
    ) {
        let s = input_scene(cx, "foo bar  baz");
        record(&s, s.input, &["keydown", "beforeinput", "input"]);
        s.focus(cx, s.input);
        s.select(caret, caret);
        s.key(cx, &word(key));
        assert_eq!(
            log(&s),
            [
                keydown(false, "foo bar  baz"),
                row(
                    "beforeinput",
                    Some(input_type),
                    None,
                    Some(false),
                    true,
                    "foo bar  baz"
                ),
            ]
        );
        assert_eq!(s.state().value(), "foo bar  baz");
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::password_forward("password", "right", 0, 11)]
    #[case::password_back("password", "left", 11, 0)]
    #[case::search_forward("search", "right", 0, 3)]
    #[case::search_back("search", "left", 11, 8)]
    fn a_word_move_in_a_typed_input_follows_its_type(
        cx: &mut TestAppContext,
        kind: &str,
        key: &str,
        from: usize,
        to: usize,
    ) {
        let s = input_scene(cx, "foo bar baz");
        typed_as(&s, kind);
        s.focus(cx, s.input);
        s.select(from, from);
        s.key(cx, &word(key));
        assert_eq!(s.state().selection(), to..to);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::password("password", "", 0)]
    #[case::search("search", "foo bar ", 8)]
    fn a_word_delete_in_a_typed_input_follows_its_type(
        cx: &mut TestAppContext,
        kind: &str,
        value: &str,
        caret: usize,
    ) {
        let s = input_scene(cx, "foo bar baz");
        typed_as(&s, kind);
        record(&s, s.input, &["beforeinput", "input"]);
        s.focus(cx, s.input);
        s.select(11, 11);
        s.key(cx, &word("backspace"));
        assert_eq!(
            log(&s),
            [
                row(
                    "beforeinput",
                    Some("deleteWordBackward"),
                    None,
                    Some(false),
                    true,
                    "foo bar baz"
                ),
                row(
                    "input",
                    Some("deleteWordBackward"),
                    None,
                    Some(false),
                    false,
                    value
                ),
            ]
        );
        assert_eq!(edited(&s), (value.to_owned(), caret..caret, false));
    }

    #[gpui::test]
    fn a_readonly_input_moves_by_word(cx: &mut TestAppContext) {
        let s = input_scene(cx, "foo bar  baz");
        s.set_attribute("readonly");
        s.focus(cx, s.input);
        s.select(0, 0);
        s.key(cx, &word("right"));
        assert_eq!(s.state().selection(), 3..3);
    }

    #[gpui::test]
    fn a_readonly_input_keeps_its_text_on_a_word_delete(cx: &mut TestAppContext) {
        let s = input_scene(cx, "foo bar  baz");
        s.set_attribute("readonly");
        s.focus(cx, s.input);
        s.select(7, 7);
        assert!(s.key(cx, &word("backspace")));
        assert_eq!(edited(&s), ("foo bar  baz".to_owned(), 7..7, false));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::left("left")]
    #[case::backspace("backspace")]
    fn a_chord_of_the_other_modifier_leaves_the_input(cx: &mut TestAppContext, key: &str) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.input);
        s.select(2, 2);
        let before = s.state();
        assert!(!s.key(cx, &other(key)));
        assert_eq!(s.state(), before);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::backspace("backspace")]
    #[case::delete("delete")]
    fn a_word_delete_chord_with_shift_leaves_the_input(cx: &mut TestAppContext, key: &str) {
        let s = input_scene(cx, "abcd");
        record(&s, s.input, &["beforeinput", "input"]);
        s.focus(cx, s.input);
        s.select(2, 2);
        let before = s.state();
        assert!(!s.key(cx, &format!("{}-shift-{key}", word_modifier())));
        assert_eq!(s.state(), before);
        assert_eq!(log(&s), Vec::<serde_json::Value>::new());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::other_modifier(other_modifier())]
    #[case::platform("cmd")]
    fn a_word_chord_with_a_second_modifier_leaves_the_input(cx: &mut TestAppContext, extra: &str) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.input);
        s.select(2, 2);
        let before = s.state();
        assert!(!s.key(cx, &format!("{}-{extra}-left", word_modifier())));
        assert_eq!(s.state(), before);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::from_0_to_the_line_end("right", 0, 3)]
    #[case::from_the_line_end_past_the_break("right", 3, 4)]
    #[case::to_the_next_line_end("right", 4, 7)]
    #[case::back_to_the_line_start("left", 7, 4)]
    #[case::back_stays_at_a_line_start("left", 4, 4)]
    fn a_word_move_in_a_textarea_stops_at_a_line_break(
        cx: &mut TestAppContext,
        key: &str,
        from: usize,
        to: usize,
    ) {
        let s = crate::tests::input::textarea_scene(cx, "foo\nbar");
        s.focus(cx, s.input);
        s.select(from, from);
        assert!(s.key(cx, &word(key)));
        assert_eq!(s.state().selection(), to..to);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::back_over_a_break("backspace", 4, "foobar", 3)]
    #[case::forward_over_a_break("delete", 3, "foobar", 3)]
    #[case::back_at_a_line_start_removes_only_the_break("backspace", 3, "\nbar", 0)]
    #[case::forward_at_a_line_start_removes_the_break("delete", 4, "foo\n", 4)]
    fn a_word_delete_in_a_textarea_takes_a_line_break_alone(
        cx: &mut TestAppContext,
        key: &str,
        caret: usize,
        value: &str,
        after: usize,
    ) {
        let s = crate::tests::input::textarea_scene(cx, "foo\nbar");
        s.focus(cx, s.input);
        s.select(caret, caret);
        s.key(cx, &word(key));
        assert_eq!(s.state().value(), value);
        assert_eq!(s.state().selection(), after..after);
    }
}
