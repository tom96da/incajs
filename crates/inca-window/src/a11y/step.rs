// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The increment and decrement that assistive technology asks for.

use gpui::{App, Window};
use inca_document::{AccessibleAction, EventPayload, KeyPayload, Modifiers};
use inca_node::NodeId;
use inca_node::form::{InputKind, RangeMotion};

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Steps a number or range `input` as `ArrowUp` or `ArrowDown` does, with no key event. Any
    /// other node gets the arrow key.
    pub(super) fn a11y_step(
        &self,
        node: NodeId,
        action: AccessibleAction,
        window: &mut Window,
        cx: &mut App,
    ) {
        let up = action == AccessibleAction::Increment;
        match self.input_kind_of(node) {
            Some(InputKind::Number) => {
                self.a11y_commit(node, action, window, cx, |this, window, cx| {
                    this.step_number(node, up, window, cx);
                });
            }
            Some(InputKind::Range) => {
                self.a11y_commit(node, action, window, cx, |this, window, cx| {
                    let motion = if up {
                        RangeMotion::Up
                    } else {
                        RangeMotion::Down
                    };
                    this.step_range(node, motion, window, cx);
                });
            }
            _ => {
                let key = if up { "ArrowUp" } else { "ArrowDown" };
                self.a11y_arrow(node, key, window, cx);
            }
        }
    }

    /// Fires `keydown` then `keyup` of `key` at `node`, without `keypress` or a default action.
    fn a11y_arrow(&self, node: NodeId, key: &str, window: &mut Window, cx: &mut App) {
        let payload = EventPayload::Key(KeyPayload {
            key: key.to_owned(),
            printed: key.to_owned(),
            repeat: false,
            modifiers: Modifiers::none(),
            is_composing: false,
        });
        for event in ["keydown", "keyup"] {
            self.fire(node, event, &payload, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::TestAppContext;
    use inca_document::EventPayload;
    use inca_gpui::{A11yRequest, EventSink};
    use inca_test_macros::gpui_cases;

    use crate::tests::input::{InputScene, input_scene as text_scene, log, record, row, types};
    use crate::tests::keys::{act, scene, set};

    #[gpui_cases]
    #[gpui::test]
    #[case::increment(A11yRequest::Increment, "ArrowUp")]
    #[case::decrement(A11yRequest::Decrement, "ArrowDown")]
    fn a_step_presses_an_arrow_at_the_node_without_a_keypress(
        cx: &mut TestAppContext,
        request: A11yRequest,
        key: &str,
    ) {
        let s = scene(cx);
        set(&s, s.plain, "role", "slider");
        s.focus(cx, s.field);
        s.forget();

        act(&s, cx, s.plain, request);

        let walks: Vec<_> = s
            .walks()
            .iter()
            .filter_map(|walked| match &walked.payload {
                EventPayload::Key(pressed) => Some(format!("{}:{}", walked.label(), pressed.key)),
                _ => None,
            })
            .collect();
        let plain = s.plain;
        assert_eq!(
            walks,
            [
                format!("keydown@{plain}:{key}"),
                format!("keyup@{plain}:{key}")
            ]
        );
    }

    /// A focused or unfocused `input` of `kind` holding `value`, with the events of a step
    /// recorded at it.
    fn step_scene(cx: &mut TestAppContext, kind: &str, value: &str, focused: bool) -> InputScene {
        let s = text_scene(cx, "");
        s.set_valued(cx, "type", kind);
        s.write_value(value);
        if focused {
            s.focus(cx, s.input);
        }
        record(&s, s.input, STEP_EVENTS);
        s
    }

    const STEP_EVENTS: &[&str] = &["keydown", "keyup", "beforeinput", "input", "change"];

    fn step(s: &InputScene, cx: &mut TestAppContext, request: A11yRequest) {
        s.in_window(cx, |s, window, cx| {
            EventSink::a11y_action(&s.dispatcher, s.input, request, window, cx);
        });
        cx.run_until_parked();
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::increment(A11yRequest::Increment, "6")]
    #[case::decrement(A11yRequest::Decrement, "4")]
    fn a_step_of_a_focused_number_changes_at_the_blur(
        cx: &mut TestAppContext,
        request: A11yRequest,
        want: &str,
    ) {
        let s = step_scene(cx, "number", "5", true);

        step(&s, cx, request);

        assert_eq!(
            log(&s),
            [
                row(
                    "beforeinput",
                    Some("insertText"),
                    Some(want),
                    Some(false),
                    true,
                    "5"
                ),
                row("input", None, None, None, false, want)
            ]
        );
        s.focus(cx, s.button);
        assert_eq!(types(&s), ["change"]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::increment(A11yRequest::Increment, "51")]
    #[case::decrement(A11yRequest::Decrement, "49")]
    fn a_step_of_an_unfocused_range_changes_at_once(
        cx: &mut TestAppContext,
        request: A11yRequest,
        want: &str,
    ) {
        let s = step_scene(cx, "range", "50", false);

        step(&s, cx, request);

        assert_eq!(types(&s), ["input", "change"]);
        assert_eq!(s.state().value(), want);
        assert!(s.user_valid());
    }
}
