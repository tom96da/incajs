// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `change` event of a text control and the commit of its text.

use gpui::{App, Window};
use inca_document::{EventPayload, FocusTransition};
use inca_gpui::Reveal;
use inca_node::NodeId;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Fires `change` at `node`.
    pub(super) fn fire_change(&self, node: NodeId, window: &mut Window, cx: &mut App) {
        self.fire(node, "change", &EventPayload::None, window, cx);
    }

    /// Fires `change` for a text control the window leaves while it keeps its focus.
    pub(crate) fn input_window_blur(&self, node: NodeId, window: &mut Window, cx: &mut App) {
        if self.is_text_control(node) && self.commit_control(node, true) {
            self.fire_change(node, window, cx);
        }
    }

    /// Commits the text of `node` and returns whether a `change` is due. The borrow of the
    /// document ends when it returns. `leaving` tells that the window loses its activation.
    pub(super) fn commit_control(&self, node: NodeId, leaving: bool) -> bool {
        self.cells.document.with_mut(
            |document, (node, leaving)| document.commit_text_control(node, leaving),
            (node, leaving),
        )
    }

    /// Ends the composition and fires `change` of a text control that loses focus, and records the
    /// text of one that takes it. A multi-line control that takes it scrolls to its caret.
    pub(crate) fn input_focus_moved(
        &self,
        transition: &FocusTransition,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(node) = transition
            .blurred()
            .filter(|&node| self.is_text_control(node))
        {
            self.apply_unmark(node, window, cx);
            if self
                .cells
                .document
                .with_mut(inca_document::DocumentState::end_text_control_focus, node)
            {
                if self.state.range_drag.get() == Some(node) {
                    let value = self.control_value(node);
                    self.set_range_pressed(Some(value));
                }
                self.fire_change(node, window, cx);
            }
        }
        if let Some(node) = transition
            .focused()
            .filter(|&node| self.is_text_control(node))
        {
            self.cells
                .document
                .with_mut(inca_document::DocumentState::begin_text_control_focus, node);
            // The press that focuses a dragged range moves it before the focus arrives.
            if self.state.range_drag.get() == Some(node)
                && let Some(pressed) = self.range_pressed()
            {
                self.cells.document.with_mut(
                    |document, (node, pressed): (_, String)| {
                        document.set_change_baseline(node, &pressed);
                    },
                    (node, pressed),
                );
            }
            if self.is_multiline(node) {
                self.state.caret_reveal.set(Some((node, Reveal::Nearest)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::tests::input::{InputScene, input_scene, log, point_at, record, types};
    use crate::tests::input::{act_at, forget, record_window_blur, user_valid, walked};
    use gpui::TestAppContext;
    use std::cell::Cell;
    use std::rc::Rc;

    #[gpui::test]
    fn change_fires_before_blur_when_focus_moves(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        record(&s, s.input, &["change", "blur", "focusout"]);
        s.focus(cx, s.input);
        s.key(cx, "x");
        s.focus(cx, s.button);
        assert_eq!(types(&s), ["change", "blur", "focusout"]);
    }

    #[gpui::test]
    fn change_fires_before_blur_on_a_script_blur(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        record(&s, s.input, &["change", "blur", "focusout"]);
        s.focus(cx, s.input);
        s.key(cx, "x");
        script_blur(&s, cx);
        assert_eq!(types(&s), ["change", "blur", "focusout"]);
    }

    #[gpui::test]
    fn no_change_fires_for_a_value_back_at_its_focus_value(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        record(&s, s.input, &["change"]);
        s.focus(cx, s.input);
        s.key(cx, "x backspace");
        s.focus(cx, s.button);
        assert_eq!(types(&s), Vec::<String>::new());
    }

    #[gpui::test]
    fn enter_fires_change_once(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        record(&s, s.input, &["change"]);
        s.focus(cx, s.input);
        s.key(cx, "x enter");
        s.focus(cx, s.button);
        assert_eq!(types(&s), ["change"]);
    }

    #[gpui::test]
    fn enter_without_an_edit_fires_no_change(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        record(&s, s.input, &["change"]);
        s.focus(cx, s.input);
        s.key(cx, "enter");
        assert_eq!(types(&s), Vec::<String>::new());
    }

    #[gpui::test]
    fn a_script_write_after_an_edit_fires_one_change(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        record(&s, s.input, &["change"]);
        s.focus(cx, s.input);
        s.key(cx, "x");
        s.write_value("z");
        s.focus(cx, s.button);
        assert_eq!(types(&s), ["change"]);
    }

    #[gpui::test]
    fn a_script_write_alone_fires_no_change(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        record(&s, s.input, &["change"]);
        s.focus(cx, s.input);
        s.write_value("z");
        s.focus(cx, s.button);
        assert_eq!(types(&s), Vec::<String>::new());
    }

    /// Types in the input and deactivates the window, recording the events of the input and the
    /// window's `blur`.
    fn typed_then_deactivated(cx: &mut TestAppContext) -> InputScene {
        let s = input_scene(cx, "");
        record(&s, s.input, &["change", "blur", "focusout"]);
        record_window_blur(&s);
        s.focus(cx, s.input);
        s.key(cx, "x");
        s.deactivate(cx);
        s
    }

    fn activate(s: &InputScene, cx: &mut TestAppContext) {
        s.in_window(cx, |scene, window, cx| {
            scene.dispatcher.window_activated(true, window, cx);
        });
        log(s);
    }

    #[gpui::test]
    fn a_window_deactivation_after_an_edit_back_sets_the_user_validity(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.key(cx, "x backspace");
        s.deactivate(cx);
        assert!(s.user_valid());
    }

    #[gpui::test]
    fn a_window_deactivation_without_an_edit_leaves_the_user_validity(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.focus(cx, s.input);
        s.deactivate(cx);
        assert!(!s.user_valid());
    }

    #[gpui::test]
    fn enter_after_an_edit_back_leaves_the_user_validity(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.key(cx, "x backspace enter");
        assert!(!s.user_valid());
    }

    /// Whether the user validity is set at the moment `change` is fired at the input.
    fn user_valid_at_change(s: &InputScene) -> Rc<Cell<bool>> {
        let seen = Rc::new(Cell::new(false));
        let (cells, input, seen_in) = (Rc::clone(&s.cells), s.input, Rc::clone(&seen));
        act_at(s, input, "change", move |_| {
            seen_in.set(user_valid(&cells, input));
        });
        seen
    }

    #[gpui::test]
    fn enter_sets_the_user_validity_before_it_fires_change(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        let seen = user_valid_at_change(&s);
        s.key(cx, "x enter");
        assert!(seen.get());
    }

    #[gpui::test]
    fn a_window_deactivation_sets_the_user_validity_before_it_fires_change(
        cx: &mut TestAppContext,
    ) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        let seen = user_valid_at_change(&s);
        s.key(cx, "x");
        s.deactivate(cx);
        assert!(seen.get());
    }

    #[gpui::test]
    fn a_blur_after_an_edit_back_sets_the_user_validity(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.focus(cx, s.input);
        s.key(cx, "x backspace");
        s.focus(cx, s.button);
        assert!(s.user_valid());
    }

    #[gpui::test]
    fn a_window_deactivation_fires_change_before_blur(cx: &mut TestAppContext) {
        let s = typed_then_deactivated(cx);
        assert_eq!(types(&s), ["change", "blur", "focusout", "window blur"]);
    }

    #[gpui::test]
    fn a_second_window_deactivation_with_the_same_value_fires_no_change(cx: &mut TestAppContext) {
        let s = typed_then_deactivated(cx);
        activate(&s, cx);
        s.deactivate(cx);
        assert_eq!(types(&s), ["blur", "focusout", "window blur"]);
    }

    #[gpui::test]
    fn an_edit_after_the_return_fires_change_at_the_next_deactivation(cx: &mut TestAppContext) {
        let s = typed_then_deactivated(cx);
        activate(&s, cx);
        s.key(cx, "y");
        s.deactivate(cx);
        assert_eq!(types(&s), ["change", "blur", "focusout", "window blur"]);
    }

    #[gpui::test]
    fn a_deactivation_in_a_press_frame_fires_the_left_change_before_the_focus(
        cx: &mut TestAppContext,
    ) {
        let s = input_scene(cx, "");
        for (name, value) in [("width", 20.0), ("height", 20.0)] {
            s.cells.document.with_mut(
                |document, (button, name, value): (_, &str, f64)| {
                    document.set_style_prop(button, name, value).unwrap();
                },
                (s.button, name, value),
            );
        }
        s.focus(cx, s.input);
        s.key(cx, "x");
        forget(&s);

        s.press_and_deactivate(cx, point_at(&s, s.button, 2.0));

        let events: Vec<_> = walked(&s)
            .into_iter()
            .filter(|label| ["change", "blur", "focus"].contains(&label.split('@').next().unwrap()))
            .take(3)
            .collect();
        let (input, button) = (s.input, s.button);
        assert_eq!(
            events,
            [
                format!("change@{input}"),
                format!("blur@{input}"),
                format!("focus@{button}")
            ]
        );
    }

    /// Blurs the input through the script and draws the frame that applies it.
    fn script_blur(s: &InputScene, cx: &mut TestAppContext) {
        s.cells
            .document
            .with_mut(inca_document::DocumentState::request_blur, s.input);
        s.draw(cx);
        cx.run_until_parked();
    }
}
