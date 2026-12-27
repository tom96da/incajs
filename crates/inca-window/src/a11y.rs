// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The actions that assistive technology requests, run through the events and default actions.

use gpui::{App, MouseButton, MouseDownEvent, MouseUpEvent, Window};
use inca_document::{AccessibleAction, Close, EventPayload, KeyPayload, Modifiers, MousePayload};
use inca_gpui::{A11yRequest, click_payload, mouse_down_payload, mouse_up_payload};
use inca_node::NodeId;
use inca_node::form::{InputKind, RangeMotion};

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Runs `request` at `node`. Nothing happens for a node that left the accessibility tree or
    /// that no longer supports the action.
    pub(crate) fn a11y_action(
        &self,
        node: NodeId,
        request: A11yRequest,
        window: &mut Window,
        cx: &mut App,
    ) {
        if !self.a11y_supports(node, request.action()) {
            return;
        }
        match request {
            A11yRequest::Click => self.a11y_click(node, window, cx),
            A11yRequest::Focus => {
                let requested = self.cells.document.with_mut(
                    |document, node| {
                        let target = document.focus_target(node);
                        if let Some(target) = target {
                            document.request_focus_visible(target, true, true);
                        }
                        target.is_some()
                    },
                    node,
                );
                if requested {
                    window.refresh();
                }
            }
            A11yRequest::SetValue(text) => self.a11y_edit(node, &text, true, window, cx),
            A11yRequest::ReplaceSelectedText(text) => {
                self.a11y_edit(node, &text, false, window, cx);
            }
            A11yRequest::SetTextSelection { anchor, focus } => {
                self.a11y_select(node, anchor, focus, window, cx);
            }
            A11yRequest::ScrollIntoView { block, inline } => {
                self.cells.reveal(node, block, inline);
                window.refresh();
            }
            A11yRequest::Increment => self.a11y_step(node, true, window, cx),
            A11yRequest::Decrement => self.a11y_step(node, false, window, cx),
            A11yRequest::ShowContextMenu => {
                self.fire_context_menu(Some(node), gpui::Modifiers::none(), window, cx);
            }
        }
    }

    fn a11y_supports(&self, node: NodeId, action: AccessibleAction) -> bool {
        self.cells.document.with(
            |document, (node, action)| {
                document.accessibility_tree().node(node).is_some()
                    && document.accessible_actions(node).contains(action)
            },
            (node, action),
        )
    }

    /// Presses a `select`, chooses an option of one, and fires `click` at any other node.
    fn a11y_click(&self, node: NodeId, window: &mut Window, cx: &mut App) {
        let (is_select, owner) = self.cells.document.with(
            |document, node| {
                let tree = document.tree();
                let is = |id, name| tree.get(id).is_some_and(|node| node.is_html(name));
                let owner = is(node, "option")
                    .then(|| tree.ancestors(node).find(|&id| is(id, "select")))
                    .flatten();
                (is(node, "select"), owner)
            },
            node,
        );
        let click = EventPayload::Mouse(MousePayload::keyboard_click(Modifiers::none()));
        if is_select {
            self.a11y_press_select(node, window, cx);
        } else if let Some(select) = owner {
            if self.popup().is_none_or(|popup| popup.select != select) {
                self.a11y_focus_select(select, window, cx);
                self.fire(select, "click", &click, window, cx);
                // The `click` listener may have removed or disabled the option.
                if !self.a11y_supports(node, AccessibleAction::Click) {
                    return;
                }
            }
            self.choose_and_fire(select, node, window, cx);
        } else {
            self.fire(node, "click", &click, window, cx);
        }
    }

    /// Focuses `select`, after the open popup of another one has chosen its pending option.
    fn a11y_focus_select(&self, select: NodeId, window: &mut Window, cx: &mut App) {
        if self.popup().is_some_and(|popup| popup.select != select) {
            self.close_popup_and_fire(Close::Pending, window, cx);
        }
        self.cells.document.with_mut(
            |document, select| document.request_focus_visible(select, true, true),
            select,
        );
        window.refresh();
    }

    /// Runs a primary press and release at the center of the box of `select`, then its click.
    /// While a button is held, the popup opens or closes without the press.
    fn a11y_press_select(&self, select: NodeId, window: &mut Window, cx: &mut App) {
        // A canceled `mousedown` leaves the press without its focus.
        self.a11y_focus_select(select, window, cx);
        let position = self
            .cells
            .window
            .with(crate::view::WindowState::layout_of, select)
            .map_or_else(Default::default, |layout| layout.bounds.center());
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position,
            click_count: 1,
            ..MouseDownEvent::default()
        };
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position,
            click_count: 1,
            ..MouseUpEvent::default()
        };
        let simulated = |mut payload: EventPayload| {
            if let Some(mouse) = payload.mouse_mut() {
                mouse.simulated = true;
            }
            payload
        };
        let click = simulated(click_payload(&up));
        // A simulated release would end the real press and its pointer capture.
        if self.cells.window.with(|window, ()| window.held_buttons, ()) == 0 {
            let down = simulated(mouse_down_payload(&down));
            self.pointer_down(select, 0, &down, window, cx);
            let up = simulated(mouse_up_payload(&up));
            self.pointer_up(select, 0, true, &up, window, cx);
        } else {
            self.open_popup_on_press(select, 0, window, cx);
        }
        self.fire(select, "click", &click, window, cx);
    }

    /// Steps a number or range `input` as `ArrowUp` or `ArrowDown` does, with no key event. Any
    /// other node gets the arrow key.
    fn a11y_step(&self, node: NodeId, up: bool, window: &mut Window, cx: &mut App) {
        match self.input_kind_of(node) {
            Some(InputKind::Number) => self.a11y_commit(node, window, cx, |this, window, cx| {
                this.step_number(node, up, window, cx);
            }),
            Some(InputKind::Range) => self.a11y_commit(node, window, cx, |this, window, cx| {
                let motion = if up {
                    RangeMotion::Up
                } else {
                    RangeMotion::Down
                };
                this.step_range(node, motion, window, cx);
            }),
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
    use crate::test_support::{append, body_of, create, html_of, mount_root, remove};
    use gpui::{AppContext as _, MouseButton, TestAppContext};
    use inca_document::{Align, EventPayload, EventTargetId, PointerSource};
    use inca_gpui::{A11yRequest, EventSink};
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;
    use std::rc::Rc;

    use crate::tests::Walked;
    use crate::tests::fake_dispatcher;
    use crate::tests::input::{InputScene, input_scene as text_scene, log, record, row, types};
    use crate::tests::keys::{Scene, scene};
    use crate::tests::select::{SelectScene, select_scene};

    fn act(s: &Scene, cx: &mut TestAppContext, node: NodeId, request: A11yRequest) {
        s.in_window(cx, |s, window, cx| {
            EventSink::a11y_action(&s.dispatcher, node, request, window, cx);
        });
        cx.run_until_parked();
    }

    fn set(s: &Scene, node: NodeId, name: &str, value: &str) {
        s.cells.document.with_mut(
            |document, (node, name, value): (_, String, String)| {
                document.set_attribute(node, &name, value.as_str()).unwrap();
            },
            (node, name.to_owned(), value.to_owned()),
        );
    }

    fn names_at(walks: &[Walked], node: NodeId) -> Vec<&str> {
        walks
            .iter()
            .filter(|walked| walked.target == EventTargetId::Node(node))
            .map(|walked| walked.name.as_str())
            .collect()
    }

    #[gpui::test]
    fn a_click_fires_one_keyboard_click_without_a_mousedown(cx: &mut TestAppContext) {
        let s = scene(cx);
        set(&s, s.plain, "role", "button");
        s.forget();

        act(&s, cx, s.plain, A11yRequest::Click);

        let walks = s.walks();
        assert_eq!(names_at(&walks, s.plain), ["click"]);
        let click = walks[0].mouse();
        assert_eq!(click.pointer, Some(PointerSource::Keyboard));
        assert_eq!((click.client_x, click.client_y), (0.0, 0.0));
    }

    #[gpui::test]
    fn a_click_leaves_the_focus(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.field);

        act(&s, cx, s.first, A11yRequest::Click);

        assert_eq!(s.focused(cx), Some(s.field));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::click_on_a_disabled_button("button", "disabled", "", A11yRequest::Click)]
    #[case::click_on_an_aria_disabled_button("div", "aria-disabled", "true", A11yRequest::Click)]
    #[case::increment_on_a_button("button", "title", "t", A11yRequest::Increment)]
    #[case::click_on_a_hidden_button("div", "aria-hidden", "true", A11yRequest::Click)]
    fn an_unsupported_action_fires_nothing(
        cx: &mut TestAppContext,
        tag: &str,
        name: &str,
        value: &str,
        request: A11yRequest,
    ) {
        let s = scene(cx);
        let node = if tag == "div" { s.plain } else { s.first };
        set(&s, node, "role", "button");
        set(&s, node, name, value);
        s.forget();

        act(&s, cx, node, request);

        assert_eq!(names_at(&s.walks(), node), Vec::<&str>::new());
    }

    #[gpui::test]
    fn a_focus_request_focuses_the_node_at_the_next_frame(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.forget();

        act(&s, cx, s.field, A11yRequest::Focus);

        assert_eq!(s.focused(cx), Some(s.field));
        assert!(s.cells.document.with(
            |document, field| document.tree().is_focus_indicated(field),
            s.field
        ));
        assert_eq!(s.types(s.field, &["focus"]), ["focus"]);
    }

    #[gpui::test]
    fn a_focus_request_at_an_option_focuses_its_listbox(cx: &mut TestAppContext) {
        let s = scene(cx);
        set(&s, s.field, "role", "listbox");
        set(&s, s.field, "aria-activedescendant", "");
        let option = {
            let option = create(&s.cells, "div");
            s.cells.document.with_mut(
                |document, option| document.set_attribute(option, "id", "o").unwrap(),
                option,
            );
            s.cells.document.with_mut(
                |document, option| document.set_attribute(option, "role", "option").unwrap(),
                option,
            );
            append(&s.cells, s.field, option);
            option
        };
        s.in_window(cx, |_, window, cx| window.draw(cx).clear(cx));

        act(&s, cx, option, A11yRequest::Focus);

        assert_eq!(s.focused(cx), Some(s.field));
    }

    #[gpui::test]
    fn a_focus_request_at_a_removed_node_does_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        // A script holds the node, so it outlives its removal.
        s.cells
            .document
            .with_mut(|document, field| document.hold(field).unwrap(), s.field);
        remove(&s.cells, s.parent, s.field);

        // The node returns before a frame runs, so only the request itself can focus it.
        s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .a11y_action(s.field, A11yRequest::Focus, window, cx);
            append(&s.cells, s.parent, s.field);
            window.draw(cx).clear(cx);
        });

        assert_eq!(s.focused(cx), None);
    }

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

    #[gpui::test]
    fn a_context_menu_request_targets_the_node_at_its_center(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        let center = s
            .cells
            .window
            .with(|window, field| window.layout_of(field).unwrap(), s.field);
        let center = center.bounds.center();
        s.forget();

        act(&s, cx, s.field, A11yRequest::ShowContextMenu);

        let walks = s.walks();
        assert_eq!(names_at(&walks, s.field), ["contextmenu"]);
        let menu = walks[0].mouse();
        assert_eq!(
            (menu.client_x, menu.client_y),
            (f32::from(center.x), f32::from(center.y))
        );
    }

    #[gpui::test]
    fn a_context_menu_request_at_a_node_without_a_box_targets_the_container_at_1_1(
        cx: &mut TestAppContext,
    ) {
        let s = scene(cx);
        let html = html_of(&s.cells);
        s.cells.window.with(
            |window, field| {
                window
                    .layout
                    .with_mut(|layout, field| layout.remove(&field), field)
            },
            s.field,
        );
        s.forget();

        act(&s, cx, s.field, A11yRequest::ShowContextMenu);

        let walks = s.walks();
        assert_eq!(names_at(&walks, html), ["contextmenu"]);
        let menu = walks[0].mouse();
        assert_eq!((menu.client_x, menu.client_y), (1.0, 1.0));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::scroll_into_view(A11yRequest::ScrollIntoView {
        block: Align::End,
        inline: Align::Nearest,
    })]
    #[case::focus(A11yRequest::Focus)]
    fn a_request_brings_the_node_into_view(cx: &mut TestAppContext, request: A11yRequest) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let (root, scroller, last) = {
            let [root, scroller] = ["div", "div"].map(|tag| create(&cells, tag));
            cells.document.with_mut(
                |document, scroller| document.set_style_prop(scroller, "width", 100.0).unwrap(),
                scroller,
            );
            cells.document.with_mut(
                |document, scroller| document.set_style_prop(scroller, "height", 100.0).unwrap(),
                scroller,
            );
            cells.document.with_mut(
                |document, scroller| {
                    document
                        .set_style_prop(scroller, "overflow_y", "scroll")
                        .unwrap();
                },
                scroller,
            );
            let mut last = scroller;
            for _ in 0..10 {
                last = create(&cells, "div");
                cells.document.with_mut(
                    |document, last| document.set_style_prop(last, "height", 30.0).unwrap(),
                    last,
                );
                append(&cells, scroller, last);
            }
            append(&cells, root, scroller);
            let parent = body_of(&cells);
            append(&cells, parent, root);
            cells.document.with_mut(
                |document, scroller| {
                    document.add_plain_listener(EventTargetId::Node(scroller), "scroll", 1)
                },
                scroller,
            );
            cells.document.with_mut(
                |document, last| document.set_attribute(last, "tabindex", "0").unwrap(),
                last,
            );
            (root, scroller, last)
        };
        let window = mount_root(cx, &dispatcher, root);
        fake.take();

        cx.update_window(window.into(), |_, window, cx| {
            dispatcher.a11y_action(last, request, window, cx);
        })
        .unwrap();
        cx.run_until_parked();

        let item = cells.window.with(
            |window, scroller| window.scroll_handle(scroller).offset().y,
            scroller,
        );
        assert!(f32::from(item) < 0.0);
        assert!(fake.take().iter().any(|walked| walked.name == "scroll"));
    }

    fn request_click(s: &mut SelectScene, node: NodeId) {
        let dispatcher = s.dispatcher.clone();
        s.cx.update(|window, cx| {
            EventSink::a11y_action(&dispatcher, node, A11yRequest::Click, window, cx);
        });
        s.draw();
    }

    #[gpui::test]
    fn a_click_on_a_select_runs_every_listener_while_the_pointer_rests_on_a_disabled_control(
        cx: &mut TestAppContext,
    ) {
        let mut s = select_scene(cx, 2);
        let button = create(&s.cells, "button");
        disable_with_box(&s.cells, button);
        append(&s.cells, body_of(&s.cells), button);
        s.draw();
        let resting = s
            .cells
            .window
            .with(crate::view::WindowState::layout_of, button)
            .unwrap()
            .bounds
            .center();
        s.cx.simulate_mouse_move(resting, None, gpui::Modifiers::none());
        s.draw();
        s.fake.take();
        let select = s.select;

        request_click(&mut s, select);

        let cut: Vec<_> = s
            .walks()
            .into_iter()
            .flat_map(|walked| walked.cut)
            .collect();
        assert!(cut.is_empty(), "{cut:?}");
    }

    #[gpui::test]
    fn a_click_on_an_option_of_another_select_chooses_in_the_open_popup_first(
        cx: &mut TestAppContext,
    ) {
        let mut s = select_scene(cx, 2);
        let body = body_of(&s.cells);
        let other = create(&s.cells, "select");
        append(&s.cells, body, other);
        let option = create(&s.cells, "option");
        append(&s.cells, other, option);
        s.draw();
        let open = s.select;
        request_click(&mut s, open);
        let pending = s.options[1];
        s.cells.document.with_mut(
            |document, pending| {
                document.highlight(pending, true);
            },
            pending,
        );
        s.fake.take();

        request_click(&mut s, option);

        let fired: Vec<_> = s
            .fake
            .take()
            .into_iter()
            .filter(|walked| matches!(walked.name.as_str(), "input" | "change" | "click"))
            .map(|walked| (walked.name, walked.target))
            .collect();
        let at = |name: &str, node| (name.to_owned(), EventTargetId::Node(node));
        assert_eq!(
            fired,
            [at("input", open), at("change", open), at("click", other)]
        );
    }

    /// Makes `button` a disabled control with a box.
    fn disable_with_box(cells: &crate::Cells, button: NodeId) {
        cells.document.with_mut(
            |document, button| {
                for (name, value) in [("style", "width: 100px; height: 20px"), ("disabled", "")] {
                    document.set_attribute(button, name, value).unwrap();
                }
            },
            button,
        );
    }

    #[gpui::test]
    fn a_click_on_a_select_opens_its_popup_through_a_press(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 2);
        let select = s.select;

        request_click(&mut s, select);

        assert_eq!(s.dispatcher.popup().map(|popup| popup.select), Some(select));
        let names = [
            "pointerdown",
            "mousedown",
            "pointerup",
            "mouseup",
            "click",
            "focus",
        ];
        assert_eq!(s.names(), names);
    }

    #[gpui::test]
    fn a_click_on_a_select_is_at_the_center_of_its_box(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 2);
        let select = s.select;

        request_click(&mut s, select);

        let mouse = s.walks()[0].mouse();
        assert_eq!((mouse.client_x, mouse.client_y), (50.0, 10.0));
    }

    #[gpui::test]
    fn a_click_on_an_open_select_closes_it_with_the_pending_option(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 2);
        let select = s.select;
        s.open();
        s.key("down");
        s.fake.take();

        request_click(&mut s, select);

        assert_eq!(s.dispatcher.popup(), None);
        assert_eq!(s.selected(), [1]);
        assert_eq!(s.only(&["input", "change"]), ["input", "change"]);
    }

    #[gpui::test]
    fn a_click_on_another_select_chooses_the_pending_option(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 2);
        let body = body_of(&s.cells);
        let other = create(&s.cells, "select");
        append(&s.cells, body, other);
        s.draw();
        s.open();
        s.key("down");

        request_click(&mut s, other);

        assert_eq!(s.selected(), [1]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::mousedown("mousedown", &["pointerdown", "mousedown", "pointerup", "mouseup", "click", "focus"])]
    #[case::pointerdown("pointerdown", &["pointerdown", "pointerup", "click", "focus"])]
    fn a_click_on_a_select_with_a_canceled_press_opens_nothing(
        cx: &mut TestAppContext,
        #[case] canceled: &'static str,
        #[case] want: &[&str],
    ) {
        let mut s = select_scene(cx, 2);
        let select = s.select;
        s.fake.on_walk(move |walked| walked.name == canceled);

        request_click(&mut s, select);

        assert!(!s.is_open());
        assert_eq!(s.names(), want);
    }

    #[gpui::test]
    fn a_click_on_a_select_under_a_held_button_opens_it_without_a_press(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 2);
        let select = s.select;
        s.down(SelectScene::outside(), MouseButton::Right);
        s.fake.take();

        request_click(&mut s, select);

        assert!(s.is_open());
        assert_eq!(s.names(), ["click", "focus"]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::closed(false, 1, &["click", "input", "change", "focus"])]
    #[case::open(true, 1, &["input", "change"])]
    #[case::closed_and_already_selected(false, 0, &["click", "focus"])]
    fn a_click_on_an_option_of_a_select_chooses_it(
        cx: &mut TestAppContext,
        #[case] open: bool,
        #[case] index: usize,
        #[case] want: &[&str],
    ) {
        let mut s = select_scene(cx, 2);
        let option = s.options[index];
        if open {
            s.open();
        }
        s.fake.take();

        request_click(&mut s, option);

        assert_eq!(s.dispatcher.popup(), None);
        assert_eq!(s.selected(), [index]);
        assert_eq!(s.only(&["click", "input", "change", "focus"]), want);
    }

    #[gpui::test]
    fn a_canceled_click_still_chooses_the_option(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 2);
        let option = s.options[1];
        s.fake.on_walk(|walked| walked.name == "click");

        request_click(&mut s, option);

        assert_eq!(s.selected(), [1]);
    }

    #[gpui::test]
    fn an_option_that_its_click_disables_is_not_chosen(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 2);
        let option = s.options[1];
        let cells = Rc::clone(&s.cells);
        s.fake.on_walk(move |walked| {
            if walked.name == "click" {
                cells.document.with_mut(
                    |document, option| document.set_attribute(option, "disabled", "").unwrap(),
                    option,
                );
            }
            false
        });

        request_click(&mut s, option);

        assert_eq!(s.selected(), [0]);
    }
}
