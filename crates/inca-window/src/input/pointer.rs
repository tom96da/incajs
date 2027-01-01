// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The mouse selection of a text control: a press, a drag and the rows they land on.

use gpui::{App, MouseButton, Window};
use inca_document::{MousePayload, TextControlState};
use inca_gpui::opens_context_menu;
use inca_node::NodeId;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Puts the caret of the text control `target` under the mouse press `mouse`, extends the
    /// selection with Shift and starts a drag. Only the left button does.
    /// A press that opens the context menu keeps a selection it lands in or on its edge and starts
    /// no drag.
    pub(crate) fn input_press(
        &self,
        target: NodeId,
        mouse: &MousePayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        if mouse.button != 0 || !self.selectable(target) {
            return;
        }
        let menu = opens_context_menu(
            MouseButton::Left,
            gpui::Modifiers {
                control: mouse.modifiers.control(),
                ..gpui::Modifiers::none()
            },
        );
        let (offset, upstream) =
            self.text_control_offset_at(target, mouse.client_x, mouse.client_y);
        let (extend, places) = if menu {
            let selection = self.cells.document.with(
                |document, target| {
                    let state = document.text_control(target);
                    state.map_or_default(TextControlState::selection)
                },
                target,
            );
            (false, !(selection.start..=selection.end).contains(&offset))
        } else {
            (mouse.modifiers.shift(), true)
        };
        if places {
            self.cells.document.with_mut(
                |document, (target, offset, extend, upstream)| {
                    document.place_text_control_caret(target, offset, extend, upstream);
                },
                (target, offset, extend, upstream),
            );
        }
        if !menu {
            self.state.input_drag.set(Some(target));
        }
        self.text_changed(target, window, cx);
    }

    /// Extends the selection of the text control a held left press started in to the mouse at
    /// `mouse`.
    pub(crate) fn input_drag_to(&self, mouse: &MousePayload, window: &mut Window, cx: &mut App) {
        let Some(node) = self.state.input_drag.get() else {
            return;
        };
        if !self.selectable(node) {
            self.state.input_drag.set(None);
            return;
        }
        let (offset, upstream) = self.text_control_offset_at(node, mouse.client_x, mouse.client_y);
        self.cells.document.with_mut(
            |document, (node, offset, upstream)| {
                document.place_text_control_caret(node, offset, true, upstream);
            },
            (node, offset, upstream),
        );
        self.text_changed(node, window, cx);
    }

    /// Ends the selection drag that the release of the left button ends.
    pub(crate) fn input_release(&self, button: u8, window: &mut Window, cx: &mut App) {
        if button != 0 {
            return;
        }
        let Some(node) = self.state.input_drag.take() else {
            return;
        };
        let selected = self
            .cells
            .document
            .with_mut(inca_document::DocumentState::end_text_control_drag, node);
        if selected {
            window.refresh();
            self.schedule_selection_events(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::tests::at;
    use crate::tests::input::{InputScene, input_scene, mouse_of};
    use crate::tests::input::{cancel, cut_of, record, set_attributes, types};
    use gpui::{MouseButton, TestAppContext, VisualTestContext};
    use inca_document::MousePayload;
    use inca_document::platform::force_macos;
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;

    impl InputScene {
        fn move_to(&self, cx: &mut TestAppContext, x: f32) {
            self.pointer(cx, "mousemove", self.input, held(mouse_of(x, 0, false), 1));
        }

        /// A move with no button held.
        fn move_free(&self, cx: &mut TestAppContext, x: f32) {
            self.pointer(cx, "mousemove", self.input, mouse_of(x, 0, false));
        }
    }

    fn held(mouse: MousePayload, buttons: u8) -> MousePayload {
        MousePayload { buttons, ..mouse }
    }

    #[gpui::test]
    fn a_press_places_the_caret_at_the_nearest_stop(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.press(cx, 13.0, false);
        assert_eq!(s.state().selection(), 2..2);
    }

    #[gpui::test]
    fn a_shift_press_extends_the_selection(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.select(1, 1);
        s.press(cx, 19.0, true);
        assert_eq!(s.state().selection(), 1..3);
    }

    /// Presses the left button with Control held at x 13 on the input, which holds `selection`.
    fn control_press(s: &InputScene, cx: &mut TestAppContext, selection: (usize, usize)) {
        s.select(selection.0, selection.1);
        let mut mouse = mouse_of(13.0, 0, false);
        mouse.modifiers = mouse.modifiers.set(inca_document::Modifiers::CONTROL, true);
        s.in_window(cx, |scene, window, cx| {
            scene
                .dispatcher
                .input_press(scene.input, &mouse, window, cx);
        });
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::mac_outside(true, (0, 1), (2, 2))]
    #[case::mac_inside(true, (0, 3), (0, 3))]
    #[case::mac_empty(true, (1, 1), (2, 2))]
    #[case::linux(false, (0, 3), (2, 2))]
    fn a_control_press_follows_the_platform(
        cx: &mut TestAppContext,
        macos: bool,
        selection: (usize, usize),
        want: (usize, usize),
    ) {
        let s = input_scene(cx, "abcd");
        let _platform = force_macos(macos);
        control_press(&s, cx, selection);
        assert_eq!(s.state().selection(), want.0..want.1);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::mac(true, (0, 1), false)]
    #[case::linux(false, (0, 3), true)]
    fn a_control_press_starts_a_drag_off_macos_only(
        cx: &mut TestAppContext,
        macos: bool,
        selection: (usize, usize),
        dragged: bool,
    ) {
        let s = input_scene(cx, "abcd");
        let _platform = force_macos(macos);
        control_press(&s, cx, selection);
        let pressed = s.state().selection();
        s.move_to(cx, 25.0);
        assert_eq!(s.state().selection() != pressed, dragged);
    }

    #[gpui::test]
    fn a_drag_with_the_left_button_extends_the_selection(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.press(cx, 13.0, false);
        s.move_to(cx, 25.0);
        assert_eq!(s.state().selection(), 2..4);
    }

    #[gpui::test]
    fn a_move_after_the_release_leaves_the_selection(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.press(cx, 13.0, false);
        s.release(cx, 13.0);
        s.move_to(cx, 25.0);
        assert_eq!(s.state().selection(), 2..2);
    }

    #[gpui::test]
    fn a_drag_stops_when_the_control_becomes_disabled(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.press(cx, 13.0, false);
        s.set_attribute("disabled");
        s.move_to(cx, 25.0);
        assert_eq!(s.state().selection(), 2..2);
        assert_eq!(s.dispatcher.state.input_drag.get(), None);
    }

    #[gpui::test]
    fn a_drag_extends_the_selection_of_a_readonly_control(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.press(cx, 13.0, false);
        s.set_attribute("readonly");
        s.move_to(cx, 25.0);
        assert_eq!(s.state().selection(), 2..4);
    }

    #[gpui::test]
    fn a_right_release_keeps_the_drag(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.press(cx, 13.0, false);
        s.pointer(cx, "mousedown", s.input, mouse_of(13.0, 2, false));
        s.pointer(cx, "mouseup", s.input, mouse_of(13.0, 2, false));
        s.move_to(cx, 25.0);
        assert_eq!(s.state().selection(), 2..4);
    }

    #[gpui::test]
    fn a_move_with_no_button_ends_the_selection_drag(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.press(cx, 13.0, false);
        s.move_to(cx, 25.0);
        s.move_free(cx, 7.0);
        assert_eq!(s.dispatcher.state.input_drag.get(), None);
        s.move_to(cx, 7.0);
        assert_eq!(s.state().selection(), 2..4);
    }

    #[gpui::test]
    fn a_selection_drag_with_a_lost_release_fires_no_select(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.press(cx, 13.0, false);
        s.move_to(cx, 25.0);
        cx.run_until_parked();
        record(&s, s.input, &["select"]);
        s.move_free(cx, 7.0);
        s.focus(cx, s.button);
        cx.run_until_parked();
        assert_eq!(types(&s), Vec::<String>::new());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::plain(false, (1, 1), (1, 3))]
    #[case::shift(true, (1, 2), (2, 3))]
    fn a_press_after_a_lost_release_starts_a_new_drag(
        cx: &mut TestAppContext,
        shift: bool,
        pressed: (usize, usize),
        dragged: (usize, usize),
    ) {
        let s = input_scene(cx, "abcd");
        s.press(cx, 13.0, false);
        s.move_to(cx, 25.0);
        s.move_free(cx, 25.0);
        s.press(cx, 7.0, shift);
        assert_eq!(s.state().selection(), pressed.0..pressed.1);
        s.move_to(cx, 19.0);
        assert_eq!(s.state().selection(), dragged.0..dragged.1);
    }

    #[gpui::test]
    fn a_move_that_reports_only_the_right_button_keeps_the_drag(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.press(cx, 13.0, false);
        let drag = held(mouse_of(25.0, 0, false), 2);
        s.pointer(cx, "mousemove", s.input, drag);
        assert_eq!(s.state().selection(), 2..4);
    }

    #[gpui::test]
    fn a_move_after_a_window_deactivation_leaves_the_selection(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.press(cx, 13.0, false);
        s.deactivate(cx);
        s.move_to(cx, 25.0);
        assert_eq!(s.state().selection(), 2..2);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::right_button(&[], 2)]
    #[case::disabled(&["disabled"], 0)]
    fn a_press_that_the_input_ignores_leaves_the_caret(
        cx: &mut TestAppContext,
        attributes: &[&str],
        button: u8,
    ) {
        let s = input_scene(cx, "abcd");
        set_attributes(&s, attributes);
        s.select(1, 1);
        s.pointer(cx, "mousedown", s.input, mouse_of(13.0, button, false));
        assert_eq!(s.state().selection(), 1..1);
    }

    #[gpui::test]
    fn a_canceled_press_leaves_the_caret(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        cancel(&s, s.input, "mousedown");
        s.select(1, 1);
        s.pointer(cx, "mousedown", s.input, mouse_of(13.0, 0, false));
        assert_eq!(s.state().selection(), 1..1);
    }

    #[gpui::test]
    fn a_press_on_another_node_leaves_the_caret(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.select(1, 1);
        s.pointer(cx, "mousedown", s.button, mouse_of(13.0, 0, false));
        assert_eq!(s.state().selection(), 1..1);
    }

    #[gpui::test]
    fn a_press_on_a_disabled_input_reaches_no_listener_of_it_or_its_parent(
        cx: &mut TestAppContext,
    ) {
        let s = input_scene(cx, "abcd");
        s.set_attribute("disabled");
        s.draw(cx);
        let mut visual = VisualTestContext::from_window(s.window.into(), cx);
        visual.simulate_mouse_down(at(13.0, 5.0), MouseButton::Left, gpui::Modifiers::none());
        let cut = cut_of(&s, "mousedown");
        assert!(cut.contains(&s.input) && cut.contains(&s.parent));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::contextmenu("contextmenu")]
    #[case::auxclick("auxclick")]
    fn a_right_press_on_a_disabled_input_cuts_no_ancestor(cx: &mut TestAppContext, event: &str) {
        let s = input_scene(cx, "abcd");
        s.set_attribute("disabled");
        s.draw(cx);
        let mut visual = VisualTestContext::from_window(s.window.into(), cx);
        visual.simulate_mouse_down(at(13.0, 5.0), MouseButton::Right, gpui::Modifiers::none());
        visual.simulate_mouse_up(at(13.0, 5.0), MouseButton::Right, gpui::Modifiers::none());
        assert_eq!(cut_of(&s, event), Vec::<NodeId>::new());
    }

    use crate::tests::input::{mouse_at, textarea_scene};

    #[gpui::test]
    fn a_press_on_the_second_row_places_the_caret_there(cx: &mut TestAppContext) {
        let s = textarea_scene(cx, "abc\ndefg");
        let layout = s.layout();
        let y = layout.y + layout.line_height * 1.5;
        s.pointer(cx, "mousedown", s.input, mouse_at(layout.x + 7.0, y));
        assert_eq!(s.state().selection(), 5..5);
    }

    #[gpui::test]
    fn a_press_below_the_rows_goes_to_the_end(cx: &mut TestAppContext) {
        let s = textarea_scene(cx, "abc\ndefg");
        s.select(0, 0);
        let layout = s.layout();
        let y = layout.y + layout.line_height * 2.5;
        s.pointer(cx, "mousedown", s.input, mouse_at(layout.x, y));
        assert_eq!(s.state().selection(), 8..8);
    }

    #[gpui::test]
    fn a_drag_across_rows_extends_the_selection(cx: &mut TestAppContext) {
        let s = textarea_scene(cx, "abc\ndefg");
        let layout = s.layout();
        let (top, low) = (layout.y + 1.0, layout.y + layout.line_height * 1.5);
        s.pointer(cx, "mousedown", s.input, mouse_at(layout.x, top));
        let drag = held(mouse_at(layout.x + 13.0, low), 1);
        s.pointer(cx, "mousemove", s.input, drag);
        assert_eq!(s.state().selection(), 0..6);
    }

    #[gpui::test]
    fn a_press_right_of_a_soft_row_puts_the_caret_at_its_end(cx: &mut TestAppContext) {
        let s = textarea_scene(cx, "aaaaaaaaaaaaaaaaaaaaaaaa");
        let layout = s.layout();
        let end = layout.rows[0].end;
        s.pointer(
            cx,
            "mousedown",
            s.input,
            mouse_at(layout.x + 99.0, layout.y + 1.0),
        );
        assert!(s.state().upstream());
        assert_eq!(s.state().selection(), end..end);
    }
}
