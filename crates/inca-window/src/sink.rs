// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::rc::Rc;

use gpui::{App, MouseUpEvent, ScrollHandle, Window};
use inca_document::TextControlState;
use inca_document::{EventPayload, KeyPayload};
use inca_gpui::{A11yRequest, EventSink, InputRequest, Reveal, TextControlLayout, modifiers_of};
use inca_node::NodeId;

use crate::dispatch::EventDispatcher;
use inca_document::EventTargetId;

impl EventSink for EventDispatcher {
    fn tracks_pointer(&self) -> bool {
        self.tracks_pointer()
    }

    fn clear_layout(&self) {
        self.cells.window.borrow().layout.borrow_mut().clear();
    }

    fn record_layout(&self, node_id: NodeId, layout: inca_gpui::NodeLayout) {
        self.cells
            .window
            .borrow()
            .layout
            .borrow_mut()
            .insert(node_id, layout);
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
        let document = self.cells.document.borrow();
        let window = self.cells.window.borrow();
        window.focus.handle(node_id).or_else(|| {
            (Some(node_id) == document.tree().document_element())
                .then(|| window.focus.parked_handle())
                .flatten()
        })
    }

    fn scroll_handle(&self, node_id: NodeId) -> Option<ScrollHandle> {
        Some(self.cells.window.borrow().scroll_handle(node_id))
    }

    fn wheel_axes(&self, node_id: NodeId) -> Option<inca_style::WheelAxes> {
        let document = self.cells.document.borrow();
        inca_style::wheel_axes(document.tree(), document.style(), node_id)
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

    /// Changed flags fire in the order Shift, Control, Alt, Meta.
    fn modifiers_changed(&self, modifiers: gpui::Modifiers, window: &mut Window, cx: &mut App) {
        let before = self
            .state
            .held_modifiers
            .replace(Some(modifiers))
            .unwrap_or(modifiers);
        if modifiers.shift && !before.shift {
            let counts = !(modifiers.control || modifiers.alt || modifiers.platform);
            self.key_pressed(counts, window);
        }
        let Some(start) = self.key_target(window, cx) else {
            return;
        };
        let is_composing = self.composing_at_focus(window, cx);
        for (key, was, is) in [
            ("Shift", before.shift, modifiers.shift),
            ("Control", before.control, modifiers.control),
            ("Alt", before.alt, modifiers.alt),
            ("Meta", before.platform, modifiers.platform),
        ] {
            if was != is {
                let payload = EventPayload::Key(KeyPayload {
                    key: key.to_owned(),
                    printed: key.to_owned(),
                    repeat: false,
                    modifiers: modifiers_of(modifiers),
                    is_composing,
                });
                let event = if is { "keydown" } else { "keyup" };
                self.fire(start, event, &payload, window, cx);
            }
        }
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
        self.fire_clicks(event, pressed, released, target, window, cx);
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
            ("mousemove", _) => self.pointer_move(target, payload, window, cx),
            ("mousedown", EventPayload::Mouse(mouse)) => {
                self.pointer_down(target, mouse.button, payload, window, cx);
            }
            ("mouseup", EventPayload::Mouse(mouse)) => {
                self.pointer_up(target, mouse.button, payload, window, cx);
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
        {
            let mut set = self.state.hovered.borrow_mut();
            if hovered {
                set.insert(node_id);
            } else {
                set.remove(&node_id);
            }
        }
        self.schedule_hover_report(window, cx);
    }

    fn bar_pressed(
        &self,
        node_id: NodeId,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let EventPayload::Mouse(mouse) = payload {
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
        if let EventPayload::Mouse(mouse) = payload {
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
            // A canceled keypress keeps the default of Space, which runs on key up.
            let typed_canceled = !up
                && !canceled
                && (keystroke.key != "enter" || self.focused_link(window, cx).is_none())
                && self.keypress_canceled(keystroke, target, &payload, window, cx)
                && keystroke.key != "space";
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
        let window = self.cells.window.borrow();
        window
            .text_control_layouts
            .borrow_mut()
            .insert(node_id, layout);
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
    fn key_pressed(&self, counts: bool, window: &mut Window) -> bool {
        let changed = self.cells.document.borrow_mut().key_pressed(counts);
        self.restyle(changed, false, window)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::EventDispatcher;
    use crate::test_support::{body, cells};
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
        assert_eq!(dispatcher.cells.window.borrow().held_buttons, 0);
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
        let html = cells.document.borrow().tree().document_element().unwrap();

        assert!(inca_gpui::EventSink::focus_handle(&dispatcher, html).is_some());
    }

    #[gpui::test]
    fn html_outside_the_document_answers_with_no_handle(cx: &mut TestAppContext) {
        let (dispatcher, cells, _fake) = fake_dispatcher();
        park(cx, &dispatcher);
        let html = {
            let state = &mut *cells.document.borrow_mut();
            let document = state.document();
            let html = state.tree().document_element().unwrap();
            state
                .remove_child(&*cells.window.borrow(), document, html)
                .unwrap();
            html
        };

        assert!(inca_gpui::EventSink::focus_handle(&dispatcher, html).is_none());
    }

    /// `html`, `body` and the document of the scene.
    fn top_nodes(s: &Scene) -> (NodeId, NodeId, NodeId) {
        let document = s.cells.document.borrow();
        let html = document.tree().document_element().unwrap();
        (html, body(&document), document.document())
    }

    /// Takes `child` out of `parent` in the document of the scene.
    fn remove(s: &Scene, parent: NodeId, child: NodeId) {
        s.cells
            .document
            .borrow_mut()
            .remove_child(&*s.cells.window.borrow(), parent, child)
            .unwrap();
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
        removed: impl Fn(&DocumentState) -> (NodeId, NodeId),
    ) -> (
        EventDispatcher,
        Rc<FakeScript>,
        NodeId,
        &mut VisualTestContext,
    ) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let html = cells.document.borrow().tree().document_element().unwrap();
        let (parent, child) = removed(&cells.document.borrow());
        cells
            .document
            .borrow_mut()
            .remove_child(&*cells.window.borrow(), parent, child)
            .unwrap();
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
    fn a_modifier_change_without_a_document_element_only_updates_the_flags(
        cx: &mut TestAppContext,
    ) {
        let s = scene(cx);
        let (html, body, document) = top_nodes(&s);
        let shift = Modifiers {
            shift: true,
            ..Modifiers::none()
        };
        let both = Modifiers {
            control: true,
            ..shift
        };
        s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .modifiers_changed(Modifiers::none(), window, cx);
        });
        remove(&s, document, html);
        s.in_window(cx, |s, window, cx| {
            s.dispatcher.modifiers_changed(shift, window, cx);
        });
        let without = key_walks(&s);
        s.cells
            .document
            .borrow_mut()
            .append_child(&*s.cells.window.borrow(), document, html)
            .unwrap();

        s.in_window(cx, |s, window, cx| {
            s.dispatcher.modifiers_changed(both, window, cx);
        });

        assert_eq!(without, Vec::<String>::new());
        assert_eq!(key_walks(&s), [format!("keydown@{body}:Control")]);
    }

    /// The `keydown` and `keyup` walks as `type@target:key:shiftKey:controlKey`.
    fn modifier_walks(s: &Scene) -> Vec<String> {
        s.walks()
            .iter()
            .filter_map(|walked| match &walked.payload {
                EventPayload::Key(key) => Some(format!(
                    "{}:{}:{}:{}",
                    walked.label(),
                    key.key,
                    key.modifiers.shift(),
                    key.modifiers.control()
                )),
                _ => None,
            })
            .collect()
    }

    /// Reports `modifiers` as the held ones, after a baseline of none.
    fn hold(s: &Scene, cx: &mut TestAppContext, modifiers: &[Modifiers]) {
        s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .modifiers_changed(Modifiers::none(), window, cx);
            for modifiers in modifiers {
                s.dispatcher.modifiers_changed(*modifiers, window, cx);
            }
        });
    }

    fn shift() -> Modifiers {
        Modifiers {
            shift: true,
            ..Modifiers::none()
        }
    }

    fn shift_control() -> Modifiers {
        Modifiers {
            control: true,
            ..shift()
        }
    }

    #[gpui::test]
    fn releasing_shift_fires_keyup_with_shift_false(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        hold(&s, cx, &[shift()]);
        s.forget();

        s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .modifiers_changed(Modifiers::none(), window, cx);
        });

        assert_eq!(
            modifier_walks(&s),
            [format!("keyup@{}:Shift:false:false", s.first)]
        );
    }

    #[gpui::test]
    fn a_modifier_keydown_reports_the_modifiers_already_held(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        hold(&s, cx, &[shift()]);
        s.forget();

        s.in_window(cx, |s, window, cx| {
            s.dispatcher.modifiers_changed(shift_control(), window, cx);
        });

        assert_eq!(
            modifier_walks(&s),
            [format!("keydown@{}:Control:true:true", s.first)]
        );
    }

    #[gpui::test]
    fn modifiers_changed_together_fire_shift_before_control(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        hold(&s, cx, &[]);
        s.forget();

        s.in_window(cx, |s, window, cx| {
            s.dispatcher.modifiers_changed(shift_control(), window, cx);
        });

        let first = s.first;
        assert_eq!(
            modifier_walks(&s),
            [
                format!("keydown@{first}:Shift:true:true"),
                format!("keydown@{first}:Control:true:true"),
            ]
        );
    }

    #[gpui::test]
    fn a_modifier_released_while_inactive_fires_keydown_when_pressed_again(
        cx: &mut TestAppContext,
    ) {
        let s = scene(cx);
        s.focus(cx, s.first);
        hold(&s, cx, &[shift()]);
        s.in_window(cx, |s, window, cx| {
            s.dispatcher.window_activated(false, window, cx);
            // The test window reports no modifier held.
            s.dispatcher.window_activated(true, window, cx);
        });
        s.forget();

        s.in_window(cx, |s, window, cx| {
            s.dispatcher.modifiers_changed(shift(), window, cx);
        });

        assert_eq!(
            modifier_walks(&s),
            [format!("keydown@{}:Shift:true:false", s.first)]
        );
    }

    #[gpui::test]
    fn a_key_after_the_focused_node_left_the_tree_targets_body(cx: &mut TestAppContext) {
        let s = scene(cx);
        let (_, body, _) = top_nodes(&s);
        s.focus(cx, s.first);
        let (other, _wake) = cells();
        // A view other than the window's keeps the handle, so the platform focus names a gone node.
        drop(
            s.cells
                .document
                .borrow_mut()
                .destroy_node(&mut *other.window.borrow_mut(), s.first),
        );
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
        s.cells.document.borrow().tree().is_focus_indicated(node)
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
        s.cells
            .document
            .borrow_mut()
            .request_focus_visible(s.first, false, false);
        s.focus(cx, s.first);
        s.cancel_at(s.second, "mousedown");
        s.mouse_down(cx, s.second);

        s.focus(cx, s.field);

        assert!(indicated(&s, s.field));
    }
}
