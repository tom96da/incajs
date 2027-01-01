// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The click that assistive technology asks for, and what it does at a `select`.

use gpui::{App, MouseButton, MouseDownEvent, MouseUpEvent, Window};
use inca_document::{AccessibleAction, Close, EventPayload, Modifiers, MousePayload};
use inca_gpui::{click_payload, mouse_down_payload, mouse_up_payload};
use inca_node::NodeId;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Presses a `select`, chooses an option of one, and fires `click` at any other node.
    pub(super) fn a11y_click(&self, node: NodeId, window: &mut Window, cx: &mut App) {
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
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::test_support::{append, body_of, create};
    use crate::tests::keys::{act, names_at, scene, set};
    use crate::tests::select::{SelectScene, select_scene};
    use gpui::{MouseButton, TestAppContext};
    use inca_document::{EventTargetId, PointerSource};
    use inca_gpui::{A11yRequest, EventSink};
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;
    use std::rc::Rc;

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
