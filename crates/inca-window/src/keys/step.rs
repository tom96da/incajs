// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The keys that step the value of a number or range `input`.

use gpui::{App, Keystroke, Window};
use inca_document::{EventPayload, InputPayload, InputType};
use inca_node::NodeId;
use inca_node::form::{InputKind, RangeMotion, StepCall, is_disabled, is_read_only_control};

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Runs the step of a key press at the focused number or range `input` that the user can
    /// change. Returns whether the key belongs to the input, whether or not the value changed. A
    /// composition leaves every key to the platform's input method.
    pub(super) fn step_key(
        &self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let focused = self.cells.focused_node(window, cx);
        let Some(node) = focused.filter(|&node| !self.composing(node)) else {
            return false;
        };
        let key = keystroke.key.as_str();
        match self.input_kind_of(node) {
            Some(InputKind::Number) => {
                let up = match key {
                    "up" => true,
                    // Alt+ArrowDown keeps its text editing.
                    "down" if !keystroke.modifiers.alt => false,
                    _ => return false,
                };
                if self.is_locked(node) {
                    return false;
                }
                self.step_number(node, up, window, cx);
            }
            Some(InputKind::Range) => {
                let motion = match key {
                    "up" => RangeMotion::Up,
                    "down" => RangeMotion::Down,
                    "left" => RangeMotion::Left,
                    "right" => RangeMotion::Right,
                    "pageup" => RangeMotion::PageUp,
                    "pagedown" => RangeMotion::PageDown,
                    "home" => RangeMotion::Home,
                    "end" => RangeMotion::End,
                    _ => return false,
                };
                // `readonly` does not apply to a range.
                let disabled = self
                    .cells
                    .document
                    .with(|document, node| is_disabled(document.tree(), node), node);
                if disabled {
                    return false;
                }
                self.step_range(node, motion, window, cx);
            }
            _ => return false,
        }
        true
    }

    fn is_locked(&self, node: NodeId) -> bool {
        self.cells.document.with(
            |document, node| is_read_only_control(document.tree(), node),
            node,
        )
    }

    /// Steps the number `input` `node` once for the user. `beforeinput` fires first, unless the
    /// value jumps to a limit, and `input` after a change. Nothing is written when a listener of
    /// `beforeinput` cancels it or locks the input.
    pub(crate) fn step_number(&self, node: NodeId, up: bool, window: &mut Window, cx: &mut App) {
        let call = StepCall {
            up,
            n: 1,
            by_key: true,
        };
        let stepped = self.cells.document.with(
            |document, (node, call)| document.stepped_input(node, call).ok().flatten(),
            (node, call),
        );
        let Some(stepped) = stepped else {
            return;
        };
        if stepped.announced {
            let payload = EventPayload::Input(InputPayload {
                data: Some(stepped.text.clone()),
                input_type: InputType::InsertText,
                is_composing: false,
            });
            if self.fire(node, "beforeinput", &payload, window, cx) {
                return;
            }
            // A listener may have locked the input.
            if self.is_locked(node) {
                return;
            }
        }
        let changed = self.cells.document.with_mut(
            |document, (node, text): (_, String)| document.write_stepped(node, &text, true),
            (node, stepped.text),
        );
        if changed {
            self.stepped(node, window, cx);
        }
    }

    /// Moves the range `node` by `motion` for the user, then fires `input`.
    pub(crate) fn step_range(
        &self,
        node: NodeId,
        motion: RangeMotion,
        window: &mut Window,
        cx: &mut App,
    ) {
        let changed = self.cells.document.with_mut(
            |document, (node, motion)| document.move_range(node, motion),
            (node, motion),
        );
        if changed {
            self.stepped(node, window, cx);
        }
    }

    /// Redraws and fires `input` after the user changed the value of `node`.
    pub(crate) fn stepped(&self, node: NodeId, window: &mut Window, cx: &mut App) {
        self.text_changed(node, window, cx);
        self.fire(node, "input", &EventPayload::None, window, cx);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::TestAppContext;
    use inca_gpui::InputRequest;
    use inca_test_macros::gpui_cases;
    use serde_json::json;

    use crate::tests::input::{
        InputScene, act_at, cancel, cancel_beforeinput, input_scene, log, record, row, types,
        write_value,
    };

    const EVENTS: &[&str] = &["keydown", "beforeinput", "input", "change", "keyup"];
    const EDITS: &[&str] = &["beforeinput", "input", "change"];

    /// A focused `input` of `kind` holding `value`, with `events` recorded at it.
    fn step_scene(cx: &mut TestAppContext, kind: &str, value: &str, events: &[&str]) -> InputScene {
        let s = input_scene(cx, "");
        s.set_valued(cx, "type", kind);
        s.write_value(value);
        s.focus(cx, s.input);
        record(&s, s.input, events);
        s
    }

    fn value(s: &InputScene) -> String {
        s.state().value().to_owned()
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::up(("min", ""), "1", "up", "2", &["beforeinput", "input"], 1)]
    #[case::down(("min", ""), "1", "down", "0", &["beforeinput", "input"], 1)]
    #[case::empty_value(("min", ""), "", "up", "1", &["beforeinput", "input"], 1)]
    #[case::jump_to_the_minimum(("min", "5"), "2", "up", "5", &["input"], 1)]
    #[case::nothing_to_change(("max", "5"), "9", "up", "9", &[], 1)]
    fn an_arrow_steps_a_focused_number(
        cx: &mut TestAppContext,
        (limit, bound): (&str, &str),
        before: &str,
        key: &str,
        after: &str,
        events: &[&str],
        caret: usize,
    ) {
        let s = input_scene(cx, "");
        s.set_valued(cx, "type", "number");
        s.set_valued(cx, limit, bound);
        s.write_value(before);
        s.focus(cx, s.input);
        record(&s, s.input, EDITS);

        let handled = s.key(cx, key);

        assert!(handled);
        assert_eq!(value(&s), after);
        assert_eq!(types(&s), events);
        assert_eq!(s.state().caret(), caret);
    }

    #[gpui::test]
    fn a_step_fires_an_insert_text_beforeinput_then_a_plain_input(cx: &mut TestAppContext) {
        let s = step_scene(cx, "number", "1", EVENTS);

        s.key(cx, "up");
        s.key_up(cx, "up");

        let key = |kind, value| row(kind, None, None, Some(false), true, value);
        assert_eq!(
            log(&s),
            [
                key("keydown", "1"),
                row(
                    "beforeinput",
                    Some("insertText"),
                    Some("2"),
                    Some(false),
                    true,
                    "1"
                ),
                json!(["input", null, null, null, false, "2"]),
                key("keyup", "2"),
            ]
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::shift_up("shift-up", "2", &["beforeinput", "input"])]
    #[case::control_up("ctrl-up", "2", &["beforeinput", "input"])]
    #[case::alt_up("alt-up", "2", &["beforeinput", "input"])]
    #[case::meta_up("cmd-up", "2", &["beforeinput", "input"])]
    #[case::shift_down("shift-down", "0", &["beforeinput", "input"])]
    #[case::control_down("ctrl-down", "0", &["beforeinput", "input"])]
    #[case::meta_down("cmd-down", "0", &["beforeinput", "input"])]
    #[case::alt_down("alt-down", "1", &[])]
    #[case::page_up("pageup", "1", &[])]
    #[case::page_down("pagedown", "1", &[])]
    fn a_modifier_changes_no_step_of_a_number_but_alt_down(
        cx: &mut TestAppContext,
        key: &str,
        want: &str,
        events: &[&str],
    ) {
        let s = step_scene(cx, "number", "1", EDITS);

        s.key(cx, key);

        assert_eq!(value(&s), want);
        assert_eq!(types(&s), events);
    }

    #[gpui::test]
    fn a_canceled_beforeinput_stops_a_step_and_its_change(cx: &mut TestAppContext) {
        let s = step_scene(cx, "number", "1", EDITS);
        cancel_beforeinput(&s);

        s.key(cx, "up");
        s.focus(cx, s.button);

        assert_eq!(value(&s), "1");
        assert_eq!(types(&s), ["beforeinput"]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::another_value("5", "2", &["beforeinput", "input"])]
    #[case::the_stepped_value("2", "2", &["beforeinput"])]
    fn a_step_overwrites_a_value_that_beforeinput_wrote(
        cx: &mut TestAppContext,
        written: &'static str,
        want: &str,
        events: &[&str],
    ) {
        let s = step_scene(cx, "number", "1", EDITS);
        let input = s.input;
        act_at(&s, input, "beforeinput", move |cells| {
            write_value(cells, input, written);
        });

        s.key(cx, "up");

        assert_eq!(value(&s), want);
        assert_eq!(types(&s), events);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::readonly("readonly")]
    #[case::disabled("disabled")]
    fn a_step_is_dropped_when_beforeinput_locks_the_input(
        cx: &mut TestAppContext,
        name: &'static str,
    ) {
        let s = step_scene(cx, "number", "1", EDITS);
        let input = s.input;
        act_at(&s, input, "beforeinput", move |cells| {
            cells.document.with_mut(
                |document, (input, name): (_, String)| {
                    document.set_attribute(input, &name, "").unwrap();
                },
                (input, name.to_owned()),
            );
        });

        s.key(cx, "up");
        s.focus(cx, s.button);

        assert_eq!(value(&s), "1");
        assert_eq!(types(&s), ["beforeinput"]);
    }

    #[gpui::test]
    fn a_canceled_keydown_steps_nothing(cx: &mut TestAppContext) {
        let s = step_scene(cx, "number", "1", EDITS);
        cancel(&s, s.input, "keydown");

        s.key(cx, "up");

        assert_eq!(value(&s), "1");
        assert_eq!(types(&s), Vec::<String>::new());
    }

    #[gpui::test]
    fn a_composition_keeps_the_arrows_from_stepping(cx: &mut TestAppContext) {
        let s = step_scene(cx, "number", "1", EDITS);
        s.request(
            cx,
            InputRequest::Mark {
                range: None,
                text: "2".to_owned(),
                selected: None,
            },
        );
        let composed = value(&s);
        record(&s, s.input, EDITS);

        s.key(cx, "up");

        assert_eq!(value(&s), composed);
        assert_eq!(types(&s), Vec::<String>::new());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::readonly("readonly", 0)]
    #[case::disabled("disabled", 2)]
    fn an_arrow_at_a_locked_number_is_left_to_text_editing(
        cx: &mut TestAppContext,
        attribute: &str,
        caret: usize,
    ) {
        let s = step_scene(cx, "number", "12", EDITS);
        s.set_attribute(attribute);

        // No frame runs first, so a disabled input still holds the focus.
        s.in_window(cx, |_, window, cx| {
            window.dispatch_keystroke(gpui::Keystroke::parse("up").unwrap(), cx)
        });

        assert_eq!(value(&s), "12");
        assert_eq!(types(&s), Vec::<String>::new());
        assert_eq!(s.state().caret(), caret);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::up("up", "51")]
    #[case::down("down", "49")]
    #[case::left("left", "49")]
    #[case::right("right", "51")]
    #[case::page_up("pageup", "60")]
    #[case::page_down("pagedown", "40")]
    #[case::home("home", "0")]
    #[case::end("end", "100")]
    #[case::shift_up("shift-up", "51")]
    #[case::control_right("ctrl-right", "51")]
    #[case::alt_down("alt-down", "49")]
    #[case::meta_page_up("cmd-pageup", "60")]
    fn a_key_moves_a_focused_range_and_fires_only_input(
        cx: &mut TestAppContext,
        key: &str,
        want: &str,
    ) {
        let s = step_scene(cx, "range", "50", EDITS);

        let handled = s.key(cx, key);

        assert!(handled);
        assert_eq!(value(&s), want);
        assert_eq!(types(&s), ["input"]);
    }

    #[gpui::test]
    fn a_readonly_range_still_steps(cx: &mut TestAppContext) {
        let s = step_scene(cx, "range", "50", EDITS);
        s.set_attribute("readonly");

        s.key(cx, "up");

        assert_eq!(value(&s), "51");
    }

    #[gpui::test]
    fn a_disabled_range_takes_no_key(cx: &mut TestAppContext) {
        let s = step_scene(cx, "range", "50", EDITS);
        s.set_attribute("disabled");

        s.in_window(cx, |_, window, cx| {
            window.dispatch_keystroke(gpui::Keystroke::parse("up").unwrap(), cx)
        });

        assert_eq!(value(&s), "50");
    }

    #[gpui::test]
    fn a_key_that_leaves_the_value_fires_nothing(cx: &mut TestAppContext) {
        let s = step_scene(cx, "range", "100", EDITS);

        let handled = s.key(cx, "up");

        assert!(handled);
        assert_eq!(types(&s), Vec::<String>::new());
    }

    #[gpui::test]
    fn several_key_steps_fire_one_change_at_the_blur(cx: &mut TestAppContext) {
        let s = step_scene(cx, "range", "50", EDITS);

        s.key(cx, "up up");
        assert!(!s.user_valid());
        s.focus(cx, s.button);

        assert_eq!(types(&s), ["input", "input", "change"]);
        assert!(s.user_valid());
    }

    #[gpui::test]
    fn undo_after_a_step_keeps_the_stepped_value(cx: &mut TestAppContext) {
        let s = step_scene(cx, "number", "1", EDITS);
        s.key(cx, "up");
        record(&s, s.input, EDITS);

        s.key(cx, "secondary-z");

        assert_eq!(value(&s), "2");
        assert_eq!(types(&s), Vec::<String>::new());
    }
}
