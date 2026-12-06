// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The state reads of an `input`, its editing keys, the clipboard and the mouse selection.

use gpui::{App, ClipboardItem, Keystroke, MouseButton, Window};
use inca_document::{EventPayload, MousePayload};
use inca_document::{InputPayload, InputType, Motion, TextControlState, Unit};
use inca_gpui::{TextControlLayout, TextInputHandler, opens_context_menu};
use inca_node::input_text::pasted;
use inca_node::{NodeId, is_disabled_control, is_read_only_control};

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Whether `node` is an HTML `input`.
    pub(crate) fn is_input(&self, node: NodeId) -> bool {
        let document = self.cells.document.borrow();
        document
            .tree()
            .get(node)
            .is_some_and(|node| node.is_html("input"))
    }

    /// The input handler of the focused node and whether that node takes edits, `None` when the
    /// focus is not on a text control.
    #[must_use]
    pub fn focused_text_handler(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<(TextInputHandler<Self>, bool)> {
        let node = self.cells.focused_node(window, cx)?;
        let (true, read_only, _) = self.input_flags(node)? else {
            return None;
        };
        let editable = !read_only;
        Some((
            TextInputHandler::new(self.clone(), node, editable),
            editable,
        ))
    }

    /// Reads `node` once: whether it is an `input`, takes no edits, and is a disabled control.
    fn input_flags(&self, node: NodeId) -> Option<(bool, bool, bool)> {
        let document = self.cells.document.borrow();
        document.tree().get(node).map(|node| {
            (
                node.is_html("input"),
                is_read_only_control(node),
                is_disabled_control(node),
            )
        })
    }

    /// Whether `node` is a `readonly` input, not disabled and with no composition.
    pub(super) fn readonly_idle(&self, node: NodeId) -> bool {
        let readonly = matches!(self.input_flags(node), Some((true, true, false)));
        readonly && !self.composing(node)
    }

    /// Whether `node` is an HTML `input` that takes edits: neither `readonly` nor disabled.
    pub(super) fn editable(&self, node: NodeId) -> bool {
        matches!(self.input_flags(node), Some((true, false, false)))
    }

    /// Whether the text state of `node` has a composition.
    pub(super) fn composing(&self, node: NodeId) -> bool {
        let document = self.cells.document.borrow();
        document
            .text_control(node)
            .is_some_and(|state| state.composition().is_some())
    }

    /// A copy of the text state of `node`, the default state without one.
    pub(crate) fn text_control_state(&self, node: NodeId) -> TextControlState {
        let document = self.cells.document.borrow();
        document.text_control(node).cloned().unwrap_or_default()
    }

    /// Where the last frame drew the text of `node`, empty without one.
    pub(crate) fn text_control_layout(&self, node: NodeId) -> TextControlLayout {
        let window = self.cells.window.borrow();
        window
            .text_control_layouts
            .borrow()
            .get(&node)
            .cloned()
            .unwrap_or_default()
    }

    /// Redraws after an edit or a selection change, and tells the platform to ask again where the
    /// text is.
    pub(crate) fn input_changed(&self, window: &mut Window, cx: &mut App) {
        window.invalidate_character_coordinates();
        window.refresh();
        self.schedule_selection_events(window, cx);
    }

    /// Whether the focused node is an `input` with a composition.
    pub(crate) fn composing_at_focus(&self, window: &Window, cx: &App) -> bool {
        let focused = self.cells.focused_node(window, cx);
        focused.is_some_and(|node| self.composing(node))
    }

    /// Runs the default action of a key press at the focused `input`. Returns whether the key
    /// was handled. A composition leaves every key to the platform's input method.
    pub(crate) fn input_key(
        &self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let focused = self.cells.focused_node(window, cx);
        let Some(node) = focused.filter(|&node| self.is_input(node) && !self.composing(node))
        else {
            return false;
        };
        if self.word_key(node, keystroke, window, cx)
            || self.history_key(node, keystroke, window, cx)
        {
            return true;
        }
        let modifiers = keystroke.modifiers;
        let plain = !(modifiers.control || modifiers.alt || modifiers.platform);
        let secondary = modifiers.secondary(cx);
        let editable = self.editable(node);
        let key = keystroke.key.as_str();
        match key {
            "left" | "right" | "home" | "end" | "up" | "down" if plain => {
                let motion = match key {
                    "left" => Motion::Back,
                    "right" => Motion::Forward,
                    "home" | "up" => Motion::Start,
                    _ => Motion::End,
                };
                self.cells.document.borrow_mut().move_text_control_caret(
                    node,
                    motion,
                    modifiers.shift,
                    cfg!(target_os = "macos"),
                );
                self.input_changed(window, cx);
            }
            key @ ("backspace" | "delete") if plain => {
                if editable {
                    let edit = self
                        .text_control_state(node)
                        .delete(key == "delete", Unit::Grapheme);
                    self.run_edit(node, &edit, None, window, cx);
                }
            }
            "a" if secondary => {
                self.select_input(node);
                self.input_changed(window, cx);
            }
            "c" if secondary => self.copy(node, cx),
            "x" if secondary => {
                if editable {
                    self.copy(node, cx);
                    if let Some(edit) = self.text_control_state(node).cut() {
                        self.run_edit(node, &edit, None, window, cx);
                    }
                }
            }
            "v" if secondary => {
                if editable {
                    self.paste(node, window, cx);
                }
            }
            "enter" if plain => {
                let payload = EventPayload::Input(InputPayload {
                    data: None,
                    input_type: InputType::InsertLineBreak,
                    is_composing: false,
                });
                self.fire(node, "beforeinput", &payload, window, cx);
                if self.is_input(node) && self.commit_control(node, false) {
                    self.fire_change(node, window, cx);
                }
                return false;
            }
            _ => return false,
        }
        true
    }

    /// Writes the selected text of `node` to the clipboard. An empty selection leaves it.
    fn copy(&self, node: NodeId, cx: &mut App) {
        let text = self.text_control_state(node).selected_text().to_owned();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Inserts the clipboard text, with its line breaks as spaces, at the caret of `node`.
    fn paste(&self, node: NodeId, window: &mut Window, cx: &mut App) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let edit = self
            .text_control_state(node)
            .insert(&pasted(&text), InputType::InsertFromPaste);
        if let Some(mut edit) = edit {
            edit.data = Some(text);
            self.run_edit(node, &edit, None, window, cx);
        }
    }

    /// Puts the caret of the `input` `target` under the mouse press `mouse`, extends the
    /// selection with Shift and starts a drag. Only the left button does.
    /// A press that opens the context menu on `macos` keeps a selection it lands in or on
    /// its edge and starts no drag.
    pub(crate) fn input_press(
        &self,
        target: NodeId,
        mouse: &MousePayload,
        macos: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let enabled_input = matches!(self.input_flags(target), Some((true, _, false)));
        if mouse.button != 0 || !enabled_input {
            return;
        }
        let menu = opens_context_menu(
            MouseButton::Left,
            gpui::Modifiers {
                control: mouse.modifiers.control(),
                ..gpui::Modifiers::none()
            },
            macos,
        );
        let (offset, _) = self
            .text_control_layout(target)
            .offset_at(mouse.client_x, mouse.client_y);
        let (extend, places) = if menu {
            let selection = self
                .cells
                .document
                .borrow()
                .text_control(target)
                .map(TextControlState::selection)
                .unwrap_or_default();
            (false, !(selection.start..=selection.end).contains(&offset))
        } else {
            (mouse.modifiers.shift(), true)
        };
        if places {
            self.cells
                .document
                .borrow_mut()
                .place_text_control_caret(target, offset, extend, false, macos);
        }
        if !menu {
            self.state.input_drag.set(Some(target));
        }
        self.input_changed(window, cx);
    }

    /// Extends the selection of the `input` a held left press started in to the mouse at `mouse`.
    pub(crate) fn input_drag_to(&self, mouse: &MousePayload, window: &mut Window, cx: &mut App) {
        let Some(node) = self.state.input_drag.get() else {
            return;
        };
        let (offset, _) = self
            .text_control_layout(node)
            .offset_at(mouse.client_x, mouse.client_y);
        self.cells.document.borrow_mut().place_text_control_caret(
            node,
            offset,
            true,
            false,
            cfg!(target_os = "macos"),
        );
        self.input_changed(window, cx);
    }

    /// Selects all the text of `node` when it is an `input`.
    pub(crate) fn select_input(&self, node: NodeId) {
        if self.is_input(node) {
            let macos = cfg!(target_os = "macos");
            self.cells
                .document
                .borrow_mut()
                .select_all_text_control(node, macos);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::tests::SVG;
    use crate::tests::at;
    use crate::tests::input::{InputScene, input_scene, mouse_of};
    use crate::tests::input::{cancel, cut_of, forget, replace, set_attributes, walked};
    use gpui::{MouseButton, TestAppContext, VisualTestContext};
    use inca_gpui::{EventSink as _, InputRequest, Row, TextControlLayout};
    use inca_test_macros::gpui_cases;

    impl InputScene {
        fn move_to(&self, cx: &mut TestAppContext, x: f32) {
            self.pointer(cx, "mousemove", self.input, mouse_of(x, 0, false));
        }
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::readonly("readonly")]
    #[case::disabled("disabled")]
    fn a_write_to_a_readonly_or_disabled_input_changes_nothing(
        cx: &mut TestAppContext,
        attribute: &str,
    ) {
        let s = input_scene(cx, "abcd");
        s.set_attribute(attribute);
        let before = s.state();
        s.request(cx, replace("x"));
        assert_eq!(s.state(), before);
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
    fn control_press(
        s: &InputScene,
        cx: &mut TestAppContext,
        macos: bool,
        selection: (usize, usize),
    ) {
        s.select(selection.0, selection.1);
        let mut mouse = mouse_of(13.0, 0, false);
        mouse.modifiers = mouse.modifiers.set(inca_document::Modifiers::CONTROL, true);
        s.in_window(cx, |scene, window, cx| {
            scene
                .dispatcher
                .input_press(scene.input, &mouse, macos, window, cx);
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
        control_press(&s, cx, macos, selection);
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
        control_press(&s, cx, macos, selection);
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
    fn a_right_release_keeps_the_drag(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.press(cx, 13.0, false);
        s.pointer(cx, "mousedown", s.input, mouse_of(13.0, 2, false));
        s.pointer(cx, "mouseup", s.input, mouse_of(13.0, 2, false));
        s.move_to(cx, 25.0);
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
    fn tab_into_an_input_selects_its_text(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.button);
        s.key(cx, "shift-tab");
        assert_eq!(s.state().selection(), 0..4);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::editable(&[])]
    #[case::readonly(&["readonly"])]
    fn a_select_request_sets_the_selection(cx: &mut TestAppContext, attributes: &[&str]) {
        let s = input_scene(cx, "ab");
        set_attributes(&s, attributes);
        s.request(cx, InputRequest::Select(0..1));
        assert_eq!(s.state().selection(), 0..1);
    }

    #[gpui::test]
    fn the_sink_reports_input_state_for_an_input_node(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        assert!(s.dispatcher.text_control(s.input).is_some());
    }

    #[gpui::test]
    fn the_sink_reports_no_input_state_for_a_div(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        assert!(s.dispatcher.text_control(s.parent).is_none());
    }

    #[gpui::test]
    fn record_text_control_stores_the_layout(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        let layout = TextControlLayout {
            x: 1.0,
            y: 2.0,
            line_height: 3.0,
            scroll: 4.0,
            multiline: false,
            rows: vec![Row {
                start: 0,
                end: 0,
                soft: false,
                stops: vec![(0, 0.0)],
            }],
        };
        s.dispatcher.record_text_control(s.input, layout.clone());
        assert_eq!(s.dispatcher.text_control_layout(s.input), layout);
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

    #[gpui::test]
    fn an_svg_input_takes_no_edit_request(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        let svg_input = s
            .cells
            .document
            .borrow_mut()
            .create_element_ns(Some(SVG), None, "input")
            .unwrap();
        s.cells
            .document
            .borrow_mut()
            .append_child(&*s.cells.window.borrow(), s.parent, svg_input)
            .unwrap();
        s.cells
            .document
            .borrow_mut()
            .seed_text_control_value(svg_input, "");
        forget(&s);
        s.in_window(cx, |scene, window, cx| {
            scene
                .dispatcher
                .input_request(svg_input, replace("x"), window, cx);
        });
        assert_eq!(walked(&s), Vec::<String>::new());
    }

    #[gpui::test]
    fn the_focused_input_has_a_handler_that_takes_edits(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.input);
        let found = s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .focused_text_handler(window, cx)
                .map(|(_, editable)| editable)
        });
        assert_eq!(found, Some(true));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::readonly("readonly")]
    #[case::disabled("disabled")]
    fn a_readonly_or_disabled_focused_input_reports_no_edits(
        cx: &mut TestAppContext,
        attribute: &str,
    ) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.input);
        s.set_attribute(attribute);
        let found = s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .focused_text_handler(window, cx)
                .map(|(_, editable)| editable)
        });
        assert_eq!(found, Some(false));
    }

    #[gpui::test]
    fn a_focused_node_that_is_no_input_has_no_handler(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.button);
        let found = s.in_window(cx, |s, window, cx| {
            s.dispatcher.focused_text_handler(window, cx).is_some()
        });
        assert!(!found);
    }
}
