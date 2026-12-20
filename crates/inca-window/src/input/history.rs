// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The undo and redo keys of a text control.

use crate::dispatch::EventDispatcher;
use gpui::{App, Keystroke, Window};
use inca_document::platform;
use inca_node::NodeId;

impl EventDispatcher {
    /// Runs the undo or the redo that `keystroke` asks of the focused `input` `node`. The step
    /// belongs to the document, so its events fire at the node of the step, which may not be
    /// `node`. A `readonly` `node` and an empty history do nothing. Returns whether the key was
    /// one.
    pub(super) fn history_key(
        &self,
        node: NodeId,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let modifiers = keystroke.modifiers;
        let secondary = if platform::macos() {
            modifiers.platform && !modifiers.control && !modifiers.alt
        } else {
            modifiers.control && !modifiers.alt && !modifiers.platform
        };
        let redo = match keystroke.key.as_str() {
            "z" if secondary => modifiers.shift,
            "y" if secondary && !modifiers.shift && !platform::macos() => true,
            _ => return false,
        };
        if self.editable(node) {
            let step = self.cells.document.with(
                |document, redo| {
                    if redo {
                        document.redo_edit()
                    } else {
                        document.undo_edit()
                    }
                },
                redo,
            );
            if let Some((target, step, edit)) = step {
                self.run_edit(target, &edit, Some(step), window, cx);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::test_support::{append, create, remove};
    use crate::tests::input::{
        InputScene, cancel_beforeinput, forget, input_scene, log, mark, record, row, walked,
    };
    use gpui::TestAppContext;
    use inca_document::platform::force_macos;
    use inca_gpui::InputRequest;
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;

    /// A second `input` beside the one of the scene, with no text.
    fn second_input(s: &InputScene) -> NodeId {
        let node = create(&s.cells, "input");
        append(&s.cells, s.parent, node);
        s.cells.document.with_mut(
            |document, node| document.set_style_prop(node, "width", 100.0).unwrap(),
            node,
        );
        s.cells.document.with_mut(
            |document, node| document.set_style_prop(node, "text_size", 10.0).unwrap(),
            node,
        );
        node
    }

    /// Takes `node` out of the parent of the scene and appends it again.
    fn reattach(s: &InputScene, node: NodeId) {
        remove(&s.cells, s.parent, node);
        append(&s.cells, s.parent, node);
    }

    fn value_of(s: &InputScene, node: NodeId) -> String {
        s.cells.document.with(
            |document, node| {
                document
                    .text_control(node)
                    .map_or_else(String::new, |state| state.value().to_owned())
            },
            node,
        )
    }

    /// The `beforeinput` and `input` walks since the last [`forget`], as `type@node`.
    fn input_walks(s: &InputScene) -> Vec<String> {
        walked(s)
            .into_iter()
            .filter(|label| label.starts_with("beforeinput@") || label.starts_with("input@"))
            .collect()
    }

    /// Types `aa` into `node`, which gets the focus.
    fn type_aa(s: &InputScene, cx: &mut TestAppContext, node: NodeId) {
        s.focus(cx, node);
        s.key(cx, "a a");
    }

    #[gpui::test]
    fn secondary_z_restores_the_text_before_the_typing(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.key(cx, "a b");
        assert!(s.key(cx, "secondary-z"));
        assert_eq!((s.state().value(), s.state().selection()), ("", 0..0));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::shift_z("secondary-shift-z")]
    fn a_redo_key_puts_back_the_undone_text(cx: &mut TestAppContext, keys: &str) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.key(cx, "a b secondary-z");
        assert!(s.key(cx, keys));
        assert_eq!((s.state().value(), s.state().selection()), ("ab", 2..2));
    }

    // `secondary-` follows the build platform, so a forced platform takes `ctrl-`.
    #[gpui::test]
    fn ctrl_y_puts_back_the_undone_text_off_macos(cx: &mut TestAppContext) {
        let _platform = force_macos(false);
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.key(cx, "a b ctrl-z");
        assert!(s.key(cx, "ctrl-y"));
        assert_eq!((s.state().value(), s.state().selection()), ("ab", 2..2));
    }

    #[gpui::test]
    fn an_undo_fires_beforeinput_and_input_without_data(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.key(cx, "a b");
        record(&s, s.input, &["beforeinput", "input"]);
        s.key(cx, "secondary-z");
        assert_eq!(
            log(&s),
            [
                row(
                    "beforeinput",
                    Some("historyUndo"),
                    None,
                    Some(false),
                    true,
                    "ab"
                ),
                row("input", Some("historyUndo"), None, Some(false), false, ""),
            ]
        );
    }

    #[gpui::test]
    fn a_canceled_undo_keeps_the_step(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.key(cx, "a b");
        cancel_beforeinput(&s);
        s.key(cx, "secondary-z");
        assert_eq!(s.state().value(), "ab");
        assert!(
            s.cells
                .document
                .with(|document, ()| document.undo_edit().is_some(), ())
        );
    }

    #[gpui::test]
    fn an_undo_with_nothing_to_undo_fires_nothing(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        record(&s, s.input, &["beforeinput", "input"]);
        s.focus(cx, s.input);
        assert!(s.key(cx, "secondary-z"));
        assert_eq!(log(&s), Vec::<serde_json::Value>::new());
    }

    #[gpui::test]
    fn a_readonly_input_ignores_undo(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.key(cx, "a b");
        s.set_attribute("readonly");
        record(&s, s.input, &["beforeinput", "input"]);
        assert!(s.key(cx, "secondary-z"));
        assert_eq!(log(&s), Vec::<serde_json::Value>::new());
        assert_eq!(s.state().value(), "ab");
    }

    #[gpui::test]
    fn an_undo_removes_the_whole_composed_text(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.request(cx, mark("ab"));
        s.request(cx, InputRequest::Unmark);
        s.key(cx, "secondary-z");
        assert_eq!(s.state().value(), "");
    }

    #[gpui::test]
    fn an_undo_key_while_composing_is_left_to_the_platform(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.request(cx, mark("k"));
        assert!(!s.key(cx, "secondary-z"));
        assert_eq!(s.state().value(), "k");
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::password("password")]
    #[case::search("search")]
    fn undo_and_redo_act_the_same_in_every_input_type(cx: &mut TestAppContext, kind: &str) {
        let s = input_scene(cx, "");
        s.cells.document.with_mut(
            |document, (input, kind)| document.set_attribute(input, "type", kind).unwrap(),
            (s.input, kind),
        );
        s.focus(cx, s.input);
        s.key(cx, "a b");
        record(&s, s.input, &["beforeinput", "input"]);
        s.key(cx, "secondary-z");
        assert_eq!((s.state().value(), s.state().selection()), ("", 0..0));
        s.key(cx, "secondary-shift-z");
        assert_eq!((s.state().value(), s.state().selection()), ("ab", 2..2));
        let types: Vec<_> = log(&s)
            .iter()
            .map(|r| r[1].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            types,
            ["historyUndo", "historyUndo", "historyRedo", "historyRedo"]
        );
    }

    #[gpui::test]
    fn an_undo_acts_on_the_input_of_the_step_whichever_is_focused(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        let b = second_input(&s);
        type_aa(&s, cx, s.input);
        type_aa(&s, cx, b);
        s.focus(cx, s.input);
        forget(&s);
        s.key(cx, "secondary-z");
        assert_eq!(
            (value_of(&s, s.input), value_of(&s, b)),
            ("aa".to_owned(), String::new())
        );
        assert_eq!(
            input_walks(&s),
            [format!("beforeinput@{b}"), format!("input@{b}")]
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::readonly("readonly")]
    #[case::disabled("disabled")]
    fn an_undo_of_an_uneditable_input_fires_its_events(cx: &mut TestAppContext, attribute: &str) {
        let s = input_scene(cx, "");
        let b = second_input(&s);
        type_aa(&s, cx, b);
        s.cells.document.with_mut(
            |document, (b, attribute)| document.set_attribute(b, attribute, true).unwrap(),
            (b, attribute),
        );
        s.focus(cx, s.input);
        forget(&s);
        s.key(cx, "secondary-z");
        assert_eq!(
            (value_of(&s, s.input), value_of(&s, b)),
            (String::new(), "aa".to_owned())
        );
        assert_eq!(
            input_walks(&s),
            [format!("beforeinput@{b}"), format!("input@{b}")]
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::readonly("readonly")]
    #[case::disabled("disabled")]
    fn a_step_of_an_uneditable_input_applies_when_it_is_editable_again(
        cx: &mut TestAppContext,
        attribute: &str,
    ) {
        let s = input_scene(cx, "");
        let b = second_input(&s);
        type_aa(&s, cx, s.input);
        s.key(cx, "secondary-z");
        s.key(cx, "secondary-shift-z");
        type_aa(&s, cx, b);
        s.cells.document.with_mut(
            |document, (b, attribute)| document.set_attribute(b, attribute, true).unwrap(),
            (b, attribute),
        );
        s.focus(cx, s.input);
        s.key(cx, "secondary-z");
        assert_eq!(value_of(&s, b), "aa");
        s.key(cx, "secondary-z");
        assert_eq!(s.state().value(), "");
        s.cells.document.with_mut(
            |document, (b, attribute)| document.remove_attribute(b, attribute).unwrap(),
            (b, attribute),
        );
        forget(&s);
        s.key(cx, "secondary-shift-z");
        assert_eq!(s.state().value(), "aa");
        assert_eq!(
            input_walks(&s),
            [
                format!("beforeinput@{}", s.input),
                format!("input@{}", s.input)
            ]
        );
        forget(&s);
        s.key(cx, "secondary-shift-z");
        assert_eq!(value_of(&s, b), "aaaa");
        assert_eq!(
            input_walks(&s),
            [format!("beforeinput@{b}"), format!("input@{b}")]
        );
    }

    #[gpui::test]
    fn a_redo_of_an_inert_step_keeps_the_text(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.input);
        s.select(4, 4);
        s.key(cx, "backspace backspace secondary-z");
        s.write_value("wxyz");
        record(&s, s.input, &["beforeinput", "input"]);
        s.key(cx, "secondary-shift-z");
        assert_eq!(
            log(&s),
            [
                row(
                    "beforeinput",
                    Some("historyRedo"),
                    None,
                    Some(false),
                    true,
                    "wxyz"
                ),
                row(
                    "input",
                    Some("historyRedo"),
                    None,
                    Some(false),
                    false,
                    "wxyz"
                ),
            ]
        );
        assert_eq!(s.state().value(), "wxyz");
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::ctrl_alt_z("ctrl-alt-z")]
    #[case::ctrl_shift_y("ctrl-shift-y")]
    #[case::ctrl_cmd_z("ctrl-cmd-z")]
    fn a_history_chord_with_another_modifier_leaves_the_input(cx: &mut TestAppContext, keys: &str) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.key(cx, "a b");
        record(&s, s.input, &["beforeinput", "input"]);
        assert!(!s.key(cx, keys));
        assert_eq!(log(&s), Vec::<serde_json::Value>::new());
        assert_eq!(s.state().value(), "ab");
    }

    #[gpui::test]
    fn an_undo_after_a_script_write_clears_the_selection(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.key(cx, "a b c");
        s.write_value("xyz");
        record(&s, s.input, &["beforeinput", "input"]);
        s.key(cx, "secondary-z");
        assert_eq!(
            log(&s),
            [
                row(
                    "beforeinput",
                    Some("historyUndo"),
                    None,
                    Some(false),
                    true,
                    "xyz"
                ),
                row(
                    "input",
                    Some("historyUndo"),
                    None,
                    Some(false),
                    false,
                    "xyz"
                ),
            ]
        );
        assert_eq!((s.state().value(), s.state().selection()), ("xyz", 0..0));
    }

    #[gpui::test]
    fn the_steps_of_a_removed_input_are_dropped_for_undo(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        let b = second_input(&s);
        type_aa(&s, cx, s.input);
        type_aa(&s, cx, b);
        s.focus(cx, s.input);
        reattach(&s, b);
        forget(&s);
        s.key(cx, "secondary-z");
        assert_eq!(
            (value_of(&s, s.input), value_of(&s, b)),
            (String::new(), "aa".to_owned())
        );
        s.key(cx, "secondary-z");
        assert_eq!(
            input_walks(&s),
            [
                format!("beforeinput@{}", s.input),
                format!("input@{}", s.input)
            ]
        );
    }

    #[gpui::test]
    fn the_steps_of_a_removed_input_are_dropped_for_redo(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        let b = second_input(&s);
        type_aa(&s, cx, b);
        type_aa(&s, cx, s.input);
        s.key(cx, "secondary-z secondary-z");
        reattach(&s, b);
        forget(&s);
        s.key(cx, "secondary-shift-z");
        assert_eq!(
            (value_of(&s, s.input), value_of(&s, b)),
            ("aa".to_owned(), String::new())
        );
        s.key(cx, "secondary-shift-z");
        assert_eq!(
            input_walks(&s),
            [
                format!("beforeinput@{}", s.input),
                format!("input@{}", s.input)
            ]
        );
    }

    #[gpui::test]
    fn the_steps_of_an_input_below_a_removed_element_are_dropped(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        let b = second_input(&s);
        let parent = {
            let parent = create(&s.cells, "div");
            append(&s.cells, s.parent, parent);
            append(&s.cells, parent, b);
            parent
        };
        type_aa(&s, cx, s.input);
        type_aa(&s, cx, b);
        s.focus(cx, s.input);
        reattach(&s, parent);
        forget(&s);
        s.key(cx, "secondary-z");
        assert_eq!(
            (value_of(&s, s.input), value_of(&s, b)),
            (String::new(), "aa".to_owned())
        );
        s.key(cx, "secondary-z");
        assert_eq!(
            input_walks(&s),
            [
                format!("beforeinput@{}", s.input),
                format!("input@{}", s.input)
            ]
        );
    }

    #[gpui::test]
    fn undo_and_redo_step_through_the_line_breaks_of_a_textarea(cx: &mut TestAppContext) {
        let s = crate::tests::input::textarea_scene(cx, "");
        s.focus(cx, s.input);
        s.key(cx, "a b enter c d");
        assert_eq!(s.state().value(), "ab\ncd");
        for _ in 0..10 {
            s.key(cx, "secondary-z");
        }
        assert_eq!(s.state().value(), "");
        for _ in 0..10 {
            s.key(cx, "secondary-shift-z");
        }
        assert_eq!(s.state().value(), "ab\ncd");
    }
}
