// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::rc::Rc;

use gpui::{App, MouseUpEvent, ScrollHandle, Window};
use inca_document::TextControlState;
use inca_document::{Close, EventPayload, buttons_mask};
use inca_gpui::{A11yRequest, EventSink, InputRequest, Reveal, TextControlLayout};
use inca_node::NodeId;

use crate::dispatch::EventDispatcher;
use inca_document::EventTargetId;

impl EventSink for EventDispatcher {
    fn tracks_pointer(&self) -> bool {
        self.tracks_pointer()
    }

    fn clear_layout(&self) {
        self.cells
            .window
            .with(|window, ()| window.clear_layout(), ());
    }

    fn record_layout(&self, node_id: NodeId, layout: inca_gpui::NodeLayout) {
        self.cells.window.with(
            |window, (node_id, layout)| window.record_layout(node_id, layout),
            (node_id, layout),
        );
    }

    fn fire(
        &self,
        start: NodeId,
        event: &str,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let pressed = (window.window_handle().window_id(), start);
        if event == "blur" {
            for slot in [&self.state.space_down, &self.state.mouse_held] {
                if slot.get() == Some(pressed) {
                    slot.set(None);
                }
            }
            self.state.type_ahead.with_mut(
                |search, blurred| {
                    search.take_if(|(select, ..)| *select == blurred);
                },
                start,
            );
        }
        // A press that closed a popup reaches no node, its `contextmenu` included.
        if let ("contextmenu", EventPayload::Mouse(mouse)) = (event, payload)
            && self.state.swallowed_buttons.get() & buttons_mask(mouse.button) != 0
        {
            return false;
        }
        // The `contextmenu` of a press goes to the target of its `pointerdown`.
        let start = self
            .state
            .press_target
            .get()
            .filter(|_| event == "contextmenu")
            .unwrap_or(start);
        self.fire(start, event, payload, window, cx)
    }

    fn focus_handle(&self, node_id: NodeId) -> Option<gpui::FocusHandle> {
        self.cells.focus_handle(node_id).or_else(|| {
            let top = self
                .cells
                .document
                .with(|document, ()| document.tree().document_element(), ());
            (Some(node_id) == top)
                .then(|| {
                    self.cells
                        .window
                        .with(|window, ()| window.focus.parked_handle(), ())
                })
                .flatten()
        })
    }

    fn scroll_handle(&self, node_id: NodeId) -> Option<ScrollHandle> {
        Some(
            self.cells
                .window
                .with(super::view::WindowState::scroll_handle, node_id),
        )
    }

    fn wheel_axes(&self, node_id: NodeId) -> Option<inca_style::WheelAxes> {
        self.cells.document.with(
            |document, node_id| inca_style::wheel_axes(document.tree(), document.style(), node_id),
            node_id,
        )
    }

    /// The first call of an update computes the delta and defers clearing it,
    /// so later calls in that update keep it.
    fn pointer_moved(&self, position: gpui::Point<gpui::Pixels>, cx: &mut App) {
        if self.state.current_movement.get().is_some() {
            return;
        }
        let here = (f32::from(position.x), f32::from(position.y));
        let movement = self
            .state
            .last_position
            .replace(Some(here))
            .map_or((0.0, 0.0), |(x, y)| (here.0 - x, here.1 - y));
        self.state.current_movement.set(Some(movement));
        let current = Rc::clone(&self.state);
        cx.defer(move |_| current.current_movement.set(None));
    }

    fn modifiers_changed(&self, modifiers: gpui::Modifiers, window: &mut Window, cx: &mut App) {
        self.fire_modifier_keys(modifiers, window, cx);
    }

    fn pointer_left(&self) {
        self.state.last_position.set(None);
    }

    fn pointer_over(&self, node_id: NodeId, window: &mut Window, cx: &mut App) {
        self.state.hover_settled.set(true);
        self.report_hover(Some(node_id), window, cx);
        self.schedule_hover_report(window, cx);
    }

    fn pointer_released(
        &self,
        event: &MouseUpEvent,
        pressed: Option<NodeId>,
        released: NodeId,
        window: &mut Window,
        cx: &mut App,
    ) {
        let captured = self.state.captured_release.take();
        let target = captured.map(|(target, _)| target);
        if !self.state.release_swallowed.take() {
            self.fire_clicks(event, pressed, released, target, window, cx);
        }
        if let Some((_, button)) = captured {
            self.report_hover_with(self.deepest_hovered(), button, window, cx);
        }
    }

    fn pointer_input(
        &self,
        event: &str,
        target: NodeId,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        match (event, payload) {
            ("mousemove", _) if self.hover_held() => {}
            ("mousemove", _) => self.pointer_move(target, payload, window, cx),
            ("mousedown", EventPayload::Mouse(mouse)) => {
                if !self.popup_press(mouse.button, window, cx) {
                    self.pointer_down(target, mouse.button, payload, window, cx);
                }
            }
            ("mouseup", EventPayload::Mouse(mouse)) => {
                if self.take_press_in_popup(mouse.button) {
                    return;
                }
                self.popup_release(mouse.button);
                self.pointer_up(target, mouse.button, true, payload, window, cx);
            }
            // The page sees no wheel input while a popup is open. A zero delta is no wheel step.
            ("wheel", EventPayload::Wheel(wheel)) if self.popup().is_some() => {
                if wheel.delta_x != 0.0 || wheel.delta_y != 0.0 {
                    self.close_popup_and_fire(Close::Pending, window, cx);
                }
                window.prevent_default();
            }
            // The wheel step reads `Window::default_prevented`.
            _ => {
                if self.fire_inner(target, event, payload, window, cx) && event == "wheel" {
                    window.prevent_default();
                }
            }
        }
    }

    fn hover_changed(&self, node_id: NodeId, hovered: bool, window: &mut Window, cx: &mut App) {
        self.state.hovered.with_mut(
            |set, (node_id, hovered)| {
                if hovered {
                    set.insert(node_id);
                } else {
                    set.remove(&node_id);
                }
            },
            (node_id, hovered),
        );
        self.schedule_hover_report(window, cx);
    }

    fn bar_pressed(
        &self,
        node_id: NodeId,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let EventPayload::Mouse(mouse) = payload
            && !self.popup_press(mouse.button, window, cx)
        {
            self.bar_press(node_id, mouse.button, payload, window, cx);
        }
    }

    fn bar_released(
        &self,
        node_id: NodeId,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let EventPayload::Mouse(mouse) = payload
            && !self.take_press_in_popup(mouse.button)
        {
            self.bar_release(node_id, mouse.button, payload, window, cx);
        }
    }

    fn bar_drag(&self, node_id: NodeId, active: bool, window: &mut Window, cx: &mut App) {
        if active {
            self.state.bar_drag.set(Some(node_id));
        } else {
            self.end_bar_drag(Some(node_id), window, cx);
        }
    }

    fn key_input(
        &self,
        keystroke: &gpui::Keystroke,
        up: bool,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.turn(window, cx, |window, cx| {
            if let (false, EventPayload::Key(key)) = (up, payload) {
                let held = key.modifiers;
                self.key_pressed(!(held.control() || held.alt() || held.platform()), window);
            }
            let repeat = matches!(payload, EventPayload::Key(key) if key.repeat);
            if self.popup_takes_key(keystroke, up, repeat, window, cx) {
                window.prevent_default();
                cx.stop_propagation();
                return;
            }
            let Some(target) = self.key_target(window, cx) else {
                return;
            };
            let event = if up { "keyup" } else { "keydown" };
            let target = EventTargetId::Node(target);
            let mut payload = payload.clone();
            if let EventPayload::Key(key) = &mut payload {
                key.is_composing = self.composing_at_focus(window, cx);
            }
            let canceled = self.walk_key(target, event, &payload);
            if canceled {
                // Handled for the platform: a shortcut or an input method sees nothing.
                window.prevent_default();
                cx.stop_propagation();
            }
            // A canceled keypress keeps the default of Space that runs on key up, which a `select`
            // does not have.
            let typed_canceled = !up
                && !canceled
                && (keystroke.key != "enter" || self.focused_link(window, cx).is_none())
                && self.keypress_canceled(keystroke, target, &payload, window, cx)
                && (keystroke.key != "space" || self.focused_select(window, cx).is_some());
            self.key_default(keystroke, up, canceled || typed_canceled, window, cx);
        });
    }

    fn text_control(&self, node_id: NodeId) -> Option<TextControlState> {
        self.is_text_control(node_id)
            .then(|| self.text_control_state(node_id))
    }

    fn text_control_layout(&self, node_id: NodeId) -> TextControlLayout {
        EventDispatcher::text_control_layout(self, node_id)
    }

    fn record_text_control(&self, node_id: NodeId, layout: TextControlLayout) {
        self.cells.window.with(
            |window, (node_id, layout)| window.record_text_control(node_id, layout),
            (node_id, layout),
        );
    }

    fn input_request(
        &self,
        node_id: NodeId,
        request: InputRequest,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.apply_input_request(node_id, request, window, cx);
    }

    fn a11y_action(
        &self,
        node_id: NodeId,
        request: A11yRequest,
        window: &mut Window,
        cx: &mut App,
    ) {
        EventDispatcher::a11y_action(self, node_id, request, window, cx);
    }

    fn popup_highlight(&self, _: NodeId, option: NodeId, window: &mut Window, _: &mut App) {
        self.highlight_row(option, window);
    }

    fn popup_choose(&self, select: NodeId, option: NodeId, window: &mut Window, cx: &mut App) {
        self.release_on_row(select, option, window, cx);
    }

    fn popup_pressed(&self, payload: &EventPayload, _: &mut Window, _: &mut App) {
        if let EventPayload::Mouse(mouse) = payload {
            self.press_in_popup(mouse.button);
        }
    }

    fn popup_released(&self, payload: &EventPayload, window: &mut Window, _: &mut App) {
        if let EventPayload::Mouse(mouse) = payload {
            self.release_in_popup(mouse.button, window);
        }
    }

    fn popup_rows(&self, _select: NodeId, shown: usize) {
        self.state.popup_rows.set(shown);
    }

    fn take_caret_reveal(&self, node_id: NodeId) -> Option<Reveal> {
        let (node, reveal) = self.state.caret_reveal.get()?;
        (node == node_id).then(|| {
            self.state.caret_reveal.set(None);
            reveal
        })
    }
}

impl EventDispatcher {
    /// Runs the key step of the focus before the dispatch, so a `keydown` listener sees the
    /// indication, and redraws when a rule reads it. Returns whether it redrew.
    pub(crate) fn key_pressed(&self, counts: bool, window: &mut Window) -> bool {
        let changed = self
            .cells
            .document
            .with_mut(inca_document::DocumentState::key_pressed, counts);
        self.restyle(changed, false, window)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::EventDispatcher;
    use crate::test_support::{body, body_of, cells, document_node, html_of, remove};
    use crate::tests::keys::{Scene, scene, send_key};
    use crate::tests::{FakeScript, Walked, fake_dispatcher};
    use gpui::{Keystroke, Modifiers, TestAppContext, VisualTestContext};
    use inca_document::{DocumentState, EventPayload};
    use inca_gpui::EventSink;
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;
    use std::rc::Rc;

    /// `inca-gpui` only ever produces a `button` index in `0..=4`, but
    /// `update_held_buttons` takes a plain `u8`. A value outside that
    /// range must not panic, only fail to set any bit.
    #[test]
    fn an_out_of_range_button_does_not_panic() {
        let (dispatcher, _host, _fake) = fake_dispatcher();
        assert_eq!(dispatcher.update_held_buttons("mousedown", 200), 0);
        assert_eq!(
            dispatcher
                .cells
                .window
                .with(|window, ()| window.held_buttons, ()),
            0
        );
    }

    #[test]
    fn a_right_mousedown_sets_the_right_buttons_bit() {
        let (dispatcher, _host, _fake) = fake_dispatcher();
        assert_eq!(dispatcher.update_held_buttons("mousedown", 2), 0b0_0010);
    }

    #[test]
    fn a_middle_mousedown_sets_the_middle_buttons_bit() {
        let (dispatcher, _host, _fake) = fake_dispatcher();
        assert_eq!(dispatcher.update_held_buttons("mousedown", 1), 0b0_0100);
    }

    /// Builds the parked handle the way a frame does.
    fn park(cx: &mut TestAppContext, dispatcher: &crate::EventDispatcher) {
        let cx = cx.add_empty_window();
        cx.update(|window, cx| {
            let _ = crate::tests::apply_focus(&dispatcher.cells, window, cx);
        });
    }

    #[gpui::test]
    fn the_element_of_the_document_answers_with_the_parked_handle(cx: &mut TestAppContext) {
        let (dispatcher, cells, _fake) = fake_dispatcher();
        park(cx, &dispatcher);
        let html = html_of(&cells);

        assert!(inca_gpui::EventSink::focus_handle(&dispatcher, html).is_some());
    }

    #[gpui::test]
    fn html_outside_the_document_answers_with_no_handle(cx: &mut TestAppContext) {
        let (dispatcher, cells, _fake) = fake_dispatcher();
        park(cx, &dispatcher);
        let html = html_of(&cells);
        remove(&cells, document_node(&cells), html);

        assert!(inca_gpui::EventSink::focus_handle(&dispatcher, html).is_none());
    }

    /// `type@target:key` of each key walk in `walks`.
    fn key_labels(walks: &[Walked]) -> Vec<String> {
        walks
            .iter()
            .filter_map(|walked| match &walked.payload {
                EventPayload::Key(key) => Some(format!("{}:{}", walked.label(), key.key)),
                _ => None,
            })
            .collect()
    }

    /// `type@target:key` of each key walk of the scene.
    fn key_walks(s: &Scene) -> Vec<String> {
        key_labels(&s.walks())
    }

    /// A dispatcher over the default document with `child` of `parent` removed, in an empty
    /// window that draws no node, so the detached tree is never rendered.
    fn detached(
        cx: &mut TestAppContext,
        removed: fn(&DocumentState) -> (NodeId, NodeId),
    ) -> (
        EventDispatcher,
        Rc<FakeScript>,
        NodeId,
        &mut VisualTestContext,
    ) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let html = html_of(&cells);
        let (parent, child) = cells.document.with(
            |document, removed: fn(&DocumentState) -> (NodeId, NodeId)| removed(document),
            removed,
        );
        remove(&cells, parent, child);
        (dispatcher, fake, html, cx.add_empty_window())
    }

    #[gpui::test]
    fn a_key_with_nothing_focused_and_no_body_targets_html(cx: &mut TestAppContext) {
        let (dispatcher, fake, html, cx) =
            detached(cx, |document| (document.top(), body(document)));

        cx.update(|window, cx| send_key(&dispatcher, "f5", false, window, cx));

        assert_eq!(key_labels(&fake.take()), [format!("keydown@{html}:f5")]);
    }

    #[gpui::test]
    fn a_key_without_a_document_element_is_left_to_the_platform(cx: &mut TestAppContext) {
        let (dispatcher, fake, _, cx) =
            detached(cx, |document| (document.document(), document.top()));
        fake.on_walk(|_| true);

        let prevented = cx.update(|window, cx| {
            // A keystroke through the empty window clears the flag that a window starts with.
            let keystroke = Keystroke::parse_with_os("f5", cx.platform_info().os).unwrap();
            window.dispatch_keystroke(keystroke, cx);
            send_key(&dispatcher, "a", false, window, cx);
            send_key(&dispatcher, "a", true, window, cx);
            window.default_prevented()
        });

        assert_eq!(key_labels(&fake.take()), Vec::<String>::new());
        assert!(!prevented);
    }

    #[gpui::test]
    fn a_key_after_the_focused_node_left_the_tree_targets_body(cx: &mut TestAppContext) {
        let s = scene(cx);
        let body = body_of(&s.cells);
        s.focus(cx, s.first);
        let (other, _wake) = cells();
        // A view other than the window's keeps the handle, so the platform focus names a gone node.
        drop(s.cells.document.with_mut_both(
            &other.window,
            |document, window, first| document.destroy_node(window, first),
            s.first,
        ));
        s.forget();

        s.key(cx, "f5", false, false);

        assert_eq!(key_walks(&s), [format!("keydown@{body}:f5")]);
    }

    /// A scene whose first button holds a pointer-press focus, which is not indicated.
    fn pressed(cx: &mut TestAppContext) -> Scene {
        let s = scene(cx);
        s.mouse_down(cx, s.first);
        assert!(!indicated(&s, s.first));
        s
    }

    fn indicated(s: &Scene, node: NodeId) -> bool {
        s.cells.document.with(
            |document, node| document.tree().is_focus_indicated(node),
            node,
        )
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::letter("a", true)]
    #[case::shift_letter("shift-a", true)]
    #[case::arrow("down", true)]
    #[case::escape("escape", true)]
    #[case::enter("enter", true)]
    #[case::space("space", true)]
    #[case::function("f2", true)]
    #[case::control_letter("ctrl-c", false)]
    #[case::alt_letter("alt-a", false)]
    #[case::alt_arrow("alt-down", false)]
    #[case::alt_shift_letter("alt-shift-a", false)]
    #[case::meta_letter("cmd-c", false)]
    fn a_key_press_indicates_the_focus_only_when_it_counts(
        cx: &mut TestAppContext,
        #[case] key: &str,
        #[case] expected: bool,
    ) {
        let s = pressed(cx);

        s.key(cx, key, false, false);

        assert_eq!(indicated(&s, s.first), expected);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::counting(true, true)]
    #[case::not_counting(false, false)]
    fn a_key_press_redraws_only_when_the_indication_changes(
        cx: &mut TestAppContext,
        #[case] counts: bool,
        #[case] expected: bool,
    ) {
        let s = pressed(cx);

        let redrawn = s.in_window(cx, |s, window, _| s.dispatcher.key_pressed(counts, window));

        assert_eq!(redrawn, expected);
    }

    #[gpui::test]
    fn a_key_release_leaves_the_focus_unindicated(cx: &mut TestAppContext) {
        let s = pressed(cx);

        s.key(cx, "a", true, false);

        assert!(!indicated(&s, s.first));
    }

    #[gpui::test]
    fn a_canceled_keydown_still_indicates_the_focus(cx: &mut TestAppContext) {
        let s = pressed(cx);

        s.key(cx, "a", false, true);

        assert!(indicated(&s, s.first));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::shift(Modifiers { shift: true, ..Modifiers::none() }, true)]
    #[case::control(Modifiers { control: true, ..Modifiers::none() }, false)]
    #[case::alt(Modifiers { alt: true, ..Modifiers::none() }, false)]
    #[case::meta(Modifiers { platform: true, ..Modifiers::none() }, false)]
    #[case::shift_with_alt(Modifiers { shift: true, alt: true, ..Modifiers::none() }, false)]
    fn a_pressed_modifier_indicates_the_focus_only_when_it_counts(
        cx: &mut TestAppContext,
        #[case] modifiers: Modifiers,
        #[case] expected: bool,
    ) {
        let s = pressed(cx);

        s.in_window(cx, |s, window, cx| {
            s.dispatcher.modifiers_changed(modifiers, window, cx);
        });

        assert_eq!(indicated(&s, s.first), expected);
    }

    #[gpui::test]
    fn a_key_with_nothing_focused_indicates_the_next_script_focus(cx: &mut TestAppContext) {
        let s = pressed(cx);
        s.blur(cx, s.first);
        s.key(cx, "a", false, false);

        s.focus(cx, s.second);

        assert!(indicated(&s, s.second));
    }

    #[gpui::test]
    fn a_lone_shift_with_nothing_focused_indicates_the_next_script_focus(cx: &mut TestAppContext) {
        let s = pressed(cx);
        s.blur(cx, s.first);
        let shift = Modifiers {
            shift: true,
            ..Modifiers::none()
        };
        s.in_window(cx, |s, window, cx| {
            s.dispatcher.modifiers_changed(shift, window, cx);
        });

        s.focus(cx, s.second);

        assert!(indicated(&s, s.second));
    }

    #[gpui::test]
    fn a_prevented_mousedown_leaves_the_keyboard_as_the_last_input(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.key(cx, "a", false, false);
        s.cells.document.with_mut(
            |document, first| document.request_focus_visible(first, false, false),
            s.first,
        );
        s.focus(cx, s.first);
        s.cancel_at(s.second, "mousedown");
        s.mouse_down(cx, s.second);

        s.focus(cx, s.field);

        assert!(indicated(&s, s.field));
    }
}
