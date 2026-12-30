// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Fires one event along the path of a node and resolves its targets.

use gpui::{App, Window};
use inca_document::flags_at;
use inca_document::{EventPayload, MousePayload, PointerSource};
use inca_node::NodeId;
use inca_node::form::is_disabled;

use crate::dispatch::EventDispatcher;
use inca_document::EventTargetId;
use inca_document::Walk;

/// Returns `payload` with `screenX`/`screenY` set to the window's position
/// on the screen plus the client position.
#[must_use]
pub(crate) fn with_screen(mut payload: EventPayload, window: &Window) -> EventPayload {
    let origin = window.bounds().origin;
    if let Some(mouse) = payload.mouse_mut() {
        mouse.screen_x = f32::from(origin.x) + mouse.client_x;
        mouse.screen_y = f32::from(origin.y) + mouse.client_y;
    }
    payload
}

impl EventDispatcher {
    /// Dispatches `event` along the path of `target`, with `target` as its
    /// target, and reports what the listeners threw. Returns whether a
    /// listener prevented the default action and whether the walk entered the
    /// script. `cut` lists the nodes whose listeners stay silent.
    pub(super) fn walk(
        &self,
        target: EventTargetId,
        event: &str,
        payload: &EventPayload,
        cut: &[NodeId],
    ) -> (bool, bool) {
        let document = self
            .cells
            .document
            .with(|document, ()| document.tree().document(), ());
        let at_document = matches!(target, EventTargetId::Node(id) if Some(id) == document);
        let outcome = self.script.walk(&Walk {
            name: event,
            flags: flags_at(
                event,
                match payload {
                    EventPayload::Input(input) => Some(input.input_type),
                    _ => None,
                },
                at_document,
            ),
            target,
            cut,
            payload,
            trusted: true,
        });
        // Reported after the walk: a reporter is free to do anything, and
        // re-entering the script from inside a walk can panic.
        self.report_pending();
        (outcome.canceled, outcome.entered)
    }

    /// `payload` as a listener sees it: a `related_target` that left the tree
    /// reads `None`, and the buttons, movement, screen and offset fields are
    /// set. `target` is the node the event fires at.
    fn prepare(
        &self,
        event: &str,
        target: NodeId,
        payload: &EventPayload,
        window: &Window,
    ) -> EventPayload {
        let payload = self.live_related(payload.clone());
        let payload = self.with_held_buttons(event, payload);
        let payload = self.with_movement(payload, event);
        let payload = with_screen(payload, window);
        self.with_offset(target, payload)
    }

    /// Fires `event` at `start` with `start` as the `target`. The capture
    /// listeners from `window` down to `start` run first, then the bubble
    /// listeners of `start` and, while the event bubbles, of each ancestor,
    /// until one calls `stopPropagation()`. Every listener receives the same
    /// event object, whose `eventId` is larger than the one of the event
    /// fired before. Returns whether a listener prevented the default
    /// action. `preventDefault()` calls from a passive listener are ignored.
    /// A pointer `click` or `dblclick` skips a disabled form control and its ancestors, as
    /// `mousedown` and `mouseup` do. A `start` that left the tree fires nothing. When a
    /// listener ran, the job queue drains after the walk, and the window refreshes when the turn
    /// changed what a frame reads. A call made while the window draws has no refresh to make, and
    /// the caller requests the next frame.
    ///
    /// The script runs the listeners through [`Script::walk`](crate::Script::walk). A listener
    /// that throws is reported, and the remaining listeners run.
    pub fn fire(
        &self,
        start: NodeId,
        event: &str,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if !self.in_tree(start) {
            return false;
        }
        self.fire_inner(start, event, payload, window, cx)
    }

    pub(super) fn fire_inner(
        &self,
        start: NodeId,
        event: &str,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.turn(window, cx, |window, cx| {
            let payload = &self.prepare(event, start, payload, window);
            let cut = self.cut_by_disabled_control(event, start, payload, cx);
            let (canceled, entered) = self.walk(EventTargetId::Node(start), event, payload, &cut);
            if entered {
                self.drain_observed();
            }
            canceled
        })
    }

    /// `payload` with `offsetX`/`offsetY` measured from the padding edge of
    /// `target` in the last drawn frame, or equal to the client position when
    /// `target` has no recorded box.
    fn with_offset(&self, target: NodeId, mut payload: EventPayload) -> EventPayload {
        let layout = self
            .cells
            .window
            .with(super::view::WindowState::layout_of, target);
        if let Some(mouse) = payload.mouse_mut() {
            let (left, top) = layout.map_or((0.0, 0.0), |l| {
                let border = f32::from(l.border);
                (
                    f32::from(l.bounds.origin.x) + border,
                    f32::from(l.bounds.origin.y) + border,
                )
            });
            mouse.offset_x = mouse.client_x - left;
            mouse.offset_y = mouse.client_y - top;
        }
        payload
    }

    /// `payload` with a `related_target` that left the tree set to `None`.
    fn live_related(&self, mut payload: EventPayload) -> EventPayload {
        let gone = |id: &NodeId| !self.in_tree(*id);
        match &mut payload {
            EventPayload::Focus { related_target } => {
                if related_target.as_ref().is_some_and(gone) {
                    *related_target = None;
                }
            }
            other => {
                if let Some(mouse) = other.mouse_mut()
                    && mouse.related_target.as_ref().is_some_and(gone)
                {
                    mouse.related_target = None;
                }
            }
        }
        payload
    }

    /// Whether the tree has `node`.
    fn in_tree(&self, node: NodeId) -> bool {
        self.cells
            .document
            .with(|document, node| document.tree().get(node).is_some(), node)
    }

    /// `target` and its ancestors up to the document, nearest first.
    pub(super) fn path_from(&self, target: NodeId) -> Vec<NodeId> {
        self.cells.document.with(
            |document, target| document.tree().ancestors(target).collect(),
            target,
        )
    }

    /// The nodes that receive no pointer `mousedown`, `mouseup`, `click` or `dblclick`: a
    /// disabled form control on the path from the mouse target or the pressed target of the
    /// event, and the ancestors of that control. Listeners below the control run. A keyboard
    /// click always runs.
    fn cut_by_disabled_control(
        &self,
        event: &str,
        start: NodeId,
        payload: &EventPayload,
        cx: &App,
    ) -> Vec<NodeId> {
        let keyboard = matches!(
            payload,
            EventPayload::Mouse(MousePayload {
                pointer: Some(PointerSource::Keyboard),
                ..
            })
        );
        if keyboard || !matches!(event, "mousedown" | "mouseup" | "click" | "dblclick") {
            return Vec::new();
        }
        let disabled = |id: &NodeId| {
            self.cells
                .document
                .with(|document, id| is_disabled(document.tree(), id), *id)
        };
        let targets = match payload {
            // Where the pointer rests says nothing about a press the window makes.
            EventPayload::Mouse(mouse) if mouse.simulated => [Some(start), None],
            EventPayload::Mouse(mouse) => [
                inca_gpui::mouse_target(cx),
                inca_gpui::pressed_target(cx, mouse.button),
            ],
            _ => [inca_gpui::mouse_target(cx), None],
        };
        let mut cut = Vec::new();
        for start in targets.into_iter().flatten() {
            let path = self.path_from(start);
            if let Some(button) = path.iter().position(disabled) {
                cut.extend_from_slice(&path[button..]);
            }
        }
        cut
    }

    /// The default action of a `mousedown` that reached `target`: the nearest
    /// node on its path that can take focus takes it, else the window blurs.
    /// A prevented `mousedown` leaves the focus, the last input and the indication alone. Every
    /// press records `target` as where Tab starts while no node is focused.
    pub(super) fn focus_on_press(
        &self,
        target: NodeId,
        prevented: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let path = self.path_from(target);
        let platform = self.cells.platform_focus(window, cx);
        let handle = self.cells.document.with_mut_viewing(
            &self.cells.window,
            |document, window_state, (target, path, prevented, platform): (_, Vec<_>, _, _)| {
                let handles = &window_state.focus;
                let focusing = if prevented {
                    None
                } else {
                    document.focus().press_target(&path)
                };
                let focused = document.focus().held_node(platform);
                let top = document.top();
                document.press_start(
                    target,
                    top,
                    focusing.filter(|&node| Some(node) != focused),
                    prevented,
                );
                // The handles index the nodes that take focus, so the press target has one.
                debug_assert!(
                    focusing.is_none_or(|node| handles.handle(node).is_some()),
                    "the press target {focusing:?} has no handle"
                );
                focusing.and_then(|node| handles.handle(node))
            },
            (target, path, prevented, platform),
        );
        if prevented {
            return;
        }
        match handle {
            Some(handle) => handle.focus(window, cx),
            None => window.blur(cx),
        }
    }

    /// The target of a key event: the node of the platform focus while it is in the tree, else
    /// the key target fallback of the document. `None` dispatches no key event.
    pub(super) fn key_target(&self, window: &mut Window, cx: &mut App) -> Option<NodeId> {
        let platform = self.cells.platform_focus(window, cx);
        self.cells.document.with(
            |document, platform| {
                let held = document.focus().held_node(platform);
                held.filter(|id| document.tree().get(*id).is_some())
                    .or_else(|| document.key_target_fallback())
            },
            platform,
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]
    use super::with_screen;
    use crate::Cells;
    use crate::test_support::{append, body_of, create};
    use crate::tests::input::{cut_of, input_scene};
    use crate::tests::{FakeScript, Walked, at, fake_dispatcher, tree_of_three, wheel_at};
    use gpui::{AppContext as _, TestAppContext, point, px};
    use gpui::{MouseButton, VisualTestContext};
    use inca_document::{EventPayload, EventTargetId, MousePayload};
    use inca_gpui::mouse_at;
    use inca_node::NodeId;

    use std::rc::Rc;

    #[gpui::test]
    fn tracks_pointer_only_with_a_listener_or_a_focusable_node(cx: &mut TestAppContext) {
        let (dispatcher, cells, _fake) = fake_dispatcher();
        let node = create(&cells, "div");
        let root = body_of(&cells);
        append(&cells, root, node);
        assert!(!dispatcher.tracks_pointer());

        cells.document.with_mut(
            |document, node| {
                document.add_plain_listener(inca_document::EventTargetId::Node(node), "keydown", 1)
            },
            node,
        );
        assert!(dispatcher.tracks_pointer());
        let removed = cells.document.with_mut(
            |document, node| {
                document.remove_listener(inca_document::EventTargetId::Node(node), "keydown", 1)
            },
            node,
        );
        assert!(removed.is_some());
        assert!(!dispatcher.tracks_pointer());

        cells.document.with_mut(
            |document, node| document.set_attribute(node, "tabindex", "0").unwrap(),
            node,
        );
        let cx = cx.add_empty_window();
        cx.update(|window, cx| {
            let _ = crate::tests::apply_focus(&cells, window, cx);
        });
        assert!(dispatcher.tracks_pointer());
    }

    #[inca_test_macros::gpui_cases]
    #[gpui::test]
    #[case::hover_rule(".a:hover { width: 1px }", true)]
    #[case::focus_rule(".a:focus { width: 1px }", false)]
    fn tracks_pointer_when_a_rule_names_hover_or_active(
        _cx: &mut TestAppContext,
        #[case] css: &str,
        #[case] expected: bool,
    ) {
        let (dispatcher, cells, _fake) = fake_dispatcher();
        crate::tests::add_sheet(&cells, css);

        assert_eq!(dispatcher.tracks_pointer(), expected);
    }

    #[gpui::test]
    fn a_press_on_a_control_in_a_disabled_fieldset_cuts_it_and_its_ancestors(
        cx: &mut TestAppContext,
    ) {
        let s = input_scene(cx, "abcd");
        s.disable_by_fieldset();
        s.draw(cx);
        let mut visual = VisualTestContext::from_window(s.window.into(), cx);
        visual.simulate_mouse_down(at(13.0, 5.0), MouseButton::Left, gpui::Modifiers::none());
        let cut = cut_of(&s, "mousedown");
        assert!(cut.contains(&s.input) && cut.contains(&s.parent));
    }

    fn record_box(cells: &Rc<Cells>, node: NodeId, left: f32, top: f32, border: f32) {
        cells.window.with(
            |window, (node, left, top, border)| {
                window.layout.with_mut(
                    |layout, (node, left, top, border)| {
                        layout.insert(
                            node,
                            inca_gpui::NodeLayout {
                                bounds: gpui::Bounds::new(
                                    point(px(left), px(top)),
                                    gpui::size(px(100.0), px(50.0)),
                                ),
                                border: px(border),
                                scroll: gpui::Point::default(),
                                gutter: gpui::Size::default(),
                            },
                        )
                    },
                    (node, left, top, border),
                )
            },
            (node, left, top, border),
        );
    }

    /// Fires `event` at `start` on a fake script and returns the walks it recorded.
    fn fire_walked(
        cx: &mut TestAppContext,
        dispatcher: &crate::EventDispatcher,
        fake: &FakeScript,
        start: NodeId,
        event: &str,
        payload: &EventPayload,
    ) -> Vec<Walked> {
        let cx = cx.add_empty_window();
        cx.update(|window, cx| {
            dispatcher.fire(start, event, payload, window, cx);
        });
        fake.take()
    }

    fn offsets(walked: &Walked) -> (f32, f32, f32, f32) {
        let mouse = walked.mouse();
        (
            mouse.offset_x,
            mouse.offset_y,
            mouse.client_x,
            mouse.client_y,
        )
    }

    fn click_at_60_40() -> EventPayload {
        EventPayload::Mouse(MousePayload::at(
            60.0,
            40.0,
            inca_document::Modifiers::none(),
        ))
    }

    #[gpui::test]
    fn offset_falls_back_to_the_client_position_when_unrecorded(cx: &mut TestAppContext) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let [_, _, child] = tree_of_three(&cells);

        let walks = fire_walked(cx, &dispatcher, &fake, child, "click", &click_at_60_40());

        assert_eq!(walks.len(), 1);
        assert_eq!(offsets(&walks[0]), (60.0, 40.0, 60.0, 40.0));
    }

    #[gpui::test]
    fn the_offset_is_measured_from_the_target_not_from_an_ancestor(cx: &mut TestAppContext) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let [_, parent, child] = tree_of_three(&cells);
        record_box(&cells, parent, 500.0, 500.0, 9.0);
        record_box(&cells, child, 10.0, 20.0, 2.0);

        let walks = fire_walked(cx, &dispatcher, &fake, child, "click", &click_at_60_40());

        assert_eq!(walks.len(), 1);
        assert_eq!(walks[0].target_text(), child.to_string());
        assert_eq!(offsets(&walks[0]), (48.0, 18.0, 60.0, 40.0));
    }

    #[gpui::test]
    fn hover_events_measure_the_offset_from_the_node_they_fire_at(cx: &mut TestAppContext) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let [outer, parent, child] = tree_of_three(&cells);
        record_box(&cells, parent, 10.0, 20.0, 2.0);
        record_box(&cells, child, 30.0, 40.0, 0.0);

        // The pointer is over `child`: `mouseover` fires there and then `mouseenter` fires at
        // each node of the path. The pointer is at (0,0) in the test window.
        let cx = cx.add_empty_window();
        cx.update(|window, cx| dispatcher.report_hover(Some(child), window, cx));

        let rows: Vec<_> = fake
            .take()
            .iter()
            .filter(|walked| walked.name.starts_with("mouse"))
            .map(|walked| (walked.label(), offsets(walked)))
            .collect();
        assert_eq!(
            rows,
            [
                (format!("mouseover@{child}"), (-30.0, -40.0, 0.0, 0.0)),
                (format!("mouseenter@{outer}"), (0.0, 0.0, 0.0, 0.0)),
                (format!("mouseenter@{parent}"), (-12.0, -22.0, 0.0, 0.0)),
                (format!("mouseenter@{child}"), (-30.0, -40.0, 0.0, 0.0)),
            ]
        );
    }

    #[gpui::test]
    fn a_wheel_event_carries_the_offset(cx: &mut TestAppContext) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let [_, _, child] = tree_of_three(&cells);
        record_box(&cells, child, 10.0, 20.0, 0.0);

        let walks = fire_walked(
            cx,
            &dispatcher,
            &fake,
            child,
            "wheel",
            &wheel_at(60.0, 40.0),
        );

        assert_eq!(walks.len(), 1);
        let EventPayload::Wheel(wheel) = &walks[0].payload else {
            panic!("expected a wheel payload");
        };
        assert_eq!((wheel.mouse.offset_x, wheel.mouse.offset_y), (50.0, 20.0));
    }

    fn mouse_of(payload: EventPayload) -> MousePayload {
        match payload {
            EventPayload::Mouse(mouse) => mouse,
            other => panic!("expected a mouse payload, got {other:?}"),
        }
    }

    #[gpui::test]
    fn screen_coordinates_are_the_window_origin_plus_the_client_position(
        cx: &mut gpui::TestAppContext,
    ) {
        let bounds = gpui::Bounds::new(
            gpui::point(gpui::px(30.0), gpui::px(40.0)),
            gpui::size(gpui::px(100.0), gpui::px(100.0)),
        );
        let window = cx.update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                |_, cx| cx.new(|_| gpui::Empty),
            )
            .unwrap()
        });
        let position = gpui::point(gpui::px(12.0), gpui::px(34.0));
        let payload = EventPayload::Mouse(mouse_at(position, gpui::Modifiers::default()));

        let screen = cx
            .update_window(window.into(), |_, window, _| {
                mouse_of(with_screen(payload, window))
            })
            .unwrap();

        assert_eq!(screen.screen_x, 42.0);
        assert_eq!(screen.screen_y, 74.0);
    }

    /// A 200x200 `root` holding a disabled 100x50 `button`, drawn in a window, with a listener at
    /// both for each of `events`.
    fn disabled_button(
        cx: &mut TestAppContext,
        events: &[&'static str],
    ) -> (gpui::VisualTestContext, Rc<FakeScript>, [NodeId; 2]) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let [root, button] = {
            let [root, button] = ["div", "button"].map(|tag| create(&cells, tag));
            for (node, size) in [(root, (200.0, 200.0)), (button, (100.0, 50.0))] {
                cells.document.with_mut(
                    |document, (node, item)| document.set_style_prop(node, "width", item).unwrap(),
                    (node, size.0),
                );
                cells.document.with_mut(
                    |document, (node, item)| document.set_style_prop(node, "height", item).unwrap(),
                    (node, size.1),
                );
            }
            cells.document.with_mut(
                |document, button| document.set_attribute(button, "disabled", true).unwrap(),
                button,
            );
            append(&cells, root, button);
            let html = body_of(&cells);
            append(&cells, html, root);
            let mut id = 0;
            for node in [root, button] {
                for &event in events {
                    id += 1;
                    cells.document.with_mut(
                        |document, (node, event, id)| {
                            document.add_plain_listener(EventTargetId::Node(node), event, id)
                        },
                        (node, event, id),
                    );
                }
            }
            [root, button]
        };
        let window = crate::test_support::mount_root(cx, &dispatcher, root);
        (
            gpui::VisualTestContext::from_window(window.into(), cx),
            fake,
            [root, button],
        )
    }

    #[gpui::test]
    fn a_double_click_on_a_disabled_button_cuts_the_walk_at_the_button(cx: &mut TestAppContext) {
        let (mut visual, fake, [root, button]) = disabled_button(cx, &["dblclick"]);
        for click_count in [1, 2] {
            visual.simulate_event(gpui::MouseDownEvent {
                click_count,
                ..press_at_10()
            });
            visual.simulate_event(gpui::MouseUpEvent {
                position: at(10.0, 10.0),
                button: gpui::MouseButton::Left,
                modifiers: gpui::Modifiers::none(),
                click_count,
            });
        }

        let cut: Vec<_> = fake
            .take()
            .into_iter()
            .filter(|walked| walked.name == "dblclick")
            .map(|walked| walked.cut)
            .collect();
        assert_eq!(cut.len(), 1);
        assert!(cut[0].contains(&button) && cut[0].contains(&root));
    }

    #[gpui::test]
    fn a_disabled_button_cuts_no_hover_walk(cx: &mut TestAppContext) {
        let events = ["mouseover", "mouseenter", "mousemove"];
        let (mut visual, fake, _) = disabled_button(cx, &events);

        visual.simulate_mouse_move(at(250.0, 250.0), None, gpui::Modifiers::none());
        visual.simulate_mouse_move(at(10.0, 10.0), None, gpui::Modifiers::none());

        let walks: Vec<_> = fake
            .take()
            .into_iter()
            .filter(|walked| events.contains(&walked.name.as_str()))
            .collect();
        assert!(!walks.is_empty());
        assert!(walks.iter().all(|walked| walked.cut.is_empty()));
    }

    fn press_at_10() -> gpui::MouseDownEvent {
        gpui::MouseDownEvent {
            position: at(10.0, 10.0),
            button: gpui::MouseButton::Left,
            modifiers: gpui::Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        }
    }
}
