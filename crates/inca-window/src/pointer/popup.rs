// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The presses and releases that the popup of a `select` keeps from the page: a press that closes
//! it, and a press over it.

use gpui::{App, Window};
use inca_document::{Close, buttons_mask};

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Closes the open popup for a press outside it, and returns true when there was one. Such a
    /// press reaches no node. Its release does, and completes no click.
    pub(crate) fn popup_press(&self, button: u8, window: &mut Window, cx: &mut App) -> bool {
        // The release of an earlier press may never have come.
        self.take_press_in_popup(button);
        let bit = buttons_mask(button);
        let swallowed = self.state.swallowed_buttons.get();
        if self.popup().is_none() {
            self.state.swallowed_buttons.set(swallowed & !bit);
            return false;
        }
        self.state.swallowed_buttons.set(swallowed | bit);
        self.update_held_buttons("mousedown", button);
        self.close_popup_and_fire(Close::Pending, window, cx);
        true
    }

    /// Records whether the release of `button` completes no click.
    pub(crate) fn popup_release(&self, button: u8) {
        let bit = buttons_mask(button);
        let swallowed = self.state.swallowed_buttons.get();
        self.state.swallowed_buttons.set(swallowed & !bit);
        self.state.release_swallowed.set(swallowed & bit != 0);
    }

    /// Records a press of `button` over the popup, which reaches no node.
    pub(crate) fn press_in_popup(&self, button: u8) {
        let pressed = self.state.popup_buttons.get();
        self.state.popup_buttons.set(pressed | buttons_mask(button));
    }

    /// Forgets the press of `button` over the popup, and returns true when there was one. Its
    /// release reaches no node.
    pub(crate) fn take_press_in_popup(&self, button: u8) -> bool {
        let bit = buttons_mask(button);
        let pressed = self.state.popup_buttons.get();
        self.state.popup_buttons.set(pressed & !bit);
        pressed & bit != 0
    }

    /// Forgets the press of `button` for a release over the popup, and fires nothing.
    pub(crate) fn release_in_popup(&self, button: u8, window: &mut Window) {
        self.take_press_in_popup(button);
        if self.update_held_buttons("mouseup", button) == 0 {
            self.clear_press(window);
            self.cells
                .document
                .with_mut(|document, ()| document.cancel_capture_request(), ());
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::rc::Rc;

    use gpui::{MouseButton, TestAppContext, point, px};
    use inca_document::{EventPayload, EventTargetId, MousePayload};
    use inca_gpui::EventSink;
    use inca_test_macros::gpui_cases;

    use crate::test_support::{has_state, mouse_at};
    use crate::tests::request_capture;
    use crate::tests::select::{SelectScene, select_scene};

    /// Requests the capture of the `select` at each `pointerdown` on it.
    fn capture_on_press(s: &SelectScene) {
        let (cells, select) = (Rc::clone(&s.cells), s.select);
        s.fake.on_walk(move |walked| {
            if walked.name == "pointerdown" && walked.target == EventTargetId::Node(select) {
                request_capture(&cells, select);
            }
            false
        });
    }

    /// The events of `names`, as `type@target`.
    fn events_of(s: &SelectScene, names: &[&str]) -> Vec<String> {
        let mut events = s.events();
        events.retain(|event| {
            names
                .iter()
                .any(|name| event.split('@').next() == Some(name))
        });
        events
    }

    #[gpui::test]
    fn a_second_press_on_the_select_reaches_no_listener(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();
        let row = s.row(2);
        s.move_to(row);

        s.down(SelectScene::on_select(), MouseButton::Left);
        let pressed = s.only(&["pointerdown", "mousedown", "click"]);
        s.up(SelectScene::on_select(), MouseButton::Left);

        assert!(!s.is_open());
        assert_eq!(pressed, Vec::<String>::new());
        assert_eq!(
            s.only(&["pointerup", "mouseup", "click"]),
            ["pointerup", "mouseup"]
        );
        assert_eq!(s.selected(), [0]);
    }

    #[gpui::test]
    fn a_press_on_a_scrollbar_is_swallowed_by_the_popup(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();
        let (dispatcher, other) = (s.dispatcher.clone(), s.other);

        s.cx.update(|window, cx| {
            let payload = mouse_at(1.0, 1.0);
            dispatcher.bar_pressed(other, &payload, window, cx);
            EventSink::fire(&dispatcher, other, "contextmenu", &payload, window, cx);
        });

        assert!(!s.is_open());
        assert_eq!(
            s.only(&["pointerdown", "mousedown", "contextmenu"]),
            Vec::<String>::new()
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::outside(false)]
    #[case::on_the_select(true)]
    fn a_secondary_press_that_closes_the_popup_fires_no_contextmenu(
        cx: &mut TestAppContext,
        #[case] on_select: bool,
    ) {
        let mut s = select_scene(cx, 3);
        s.open();
        let (point, target) = if on_select {
            (SelectScene::on_select(), s.select)
        } else {
            (SelectScene::outside(), s.other)
        };
        let heard = ["pointerdown", "mousedown", "contextmenu", "auxclick"];

        s.down(point, MouseButton::Right);
        let pressed = s.only(&heard);
        s.up(point, MouseButton::Right);
        let released = events_of(&s, &["pointerup", "mouseup", "auxclick"]);
        s.down(SelectScene::outside(), MouseButton::Right);

        assert!(!s.is_open());
        assert_eq!(pressed, Vec::<String>::new());
        assert_eq!(
            released,
            [format!("pointerup@{target}"), format!("mouseup@{target}")]
        );
        assert_eq!(s.only(&heard), ["pointerdown", "mousedown", "contextmenu"]);
    }

    #[gpui::test]
    fn a_press_outside_the_popup_is_swallowed(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();

        s.down(SelectScene::outside(), MouseButton::Left);
        let pressed = events_of(&s, &["pointerdown", "mousedown", "blur"]);
        s.up(SelectScene::outside(), MouseButton::Left);

        assert!(!s.is_open());
        assert_eq!(pressed, Vec::<String>::new());
        let other = s.other;
        assert_eq!(
            events_of(&s, &["pointerup", "mouseup", "click"]),
            [format!("pointerup@{other}"), format!("mouseup@{other}")]
        );
        assert!(has_state(&s.cells, s.select, ":focus"));
    }

    #[gpui::test]
    fn a_click_after_a_lost_release_of_a_swallowed_press_completes(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();
        s.down(SelectScene::outside(), MouseButton::Left);
        s.fake.take();

        s.down(SelectScene::outside(), MouseButton::Left);
        s.up(SelectScene::outside(), MouseButton::Left);

        assert_eq!(s.only(&["click"]), ["click"]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::disabled_row("row")]
    #[case::frame("frame")]
    #[case::scrollbar("bar")]
    fn a_release_that_the_popup_absorbs_ends_the_press(
        cx: &mut TestAppContext,
        #[case] over: &str,
    ) {
        let mut s = select_scene(cx, 40);
        s.set_attribute(s.options[1], "disabled", "");
        capture_on_press(&s);
        s.down(SelectScene::on_select(), MouseButton::Left);
        s.fake.take();
        let row = s.row(1);
        let popup = s.popup_bounds();
        let release = match over {
            "row" => row,
            "frame" => point(popup.left() + px(0.5), row.y),
            _ => point(popup.right() - px(5.0), row.y),
        };

        s.up(release, MouseButton::Left);
        let released = s.events();
        let active = has_state(&s.cells, s.select, ":active");
        s.key("escape");
        s.fake.take();
        s.down(SelectScene::outside(), MouseButton::Left);

        assert_eq!(released, Vec::<String>::new());
        assert!(!active);
        let other = s.other;
        assert_eq!(
            events_of(&s, &["pointerdown", "mousedown"]),
            [format!("pointerdown@{other}"), format!("mousedown@{other}")]
        );
    }

    #[gpui::test]
    fn a_select_stays_active_while_its_press_outlasts_a_choice(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.down(SelectScene::on_select(), MouseButton::Left);
        let row = s.row(2);
        s.down(row, MouseButton::Right);

        s.up(row, MouseButton::Right);
        let chosen = has_state(&s.cells, s.select, ":active");
        s.up(SelectScene::outside(), MouseButton::Left);

        assert!(chosen);
        assert!(!has_state(&s.cells, s.select, ":active"));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::row("row", MouseButton::Left, MouseButton::Right, 0)]
    #[case::disabled_row("disabled", MouseButton::Left, MouseButton::Right, 0)]
    #[case::frame("frame", MouseButton::Left, MouseButton::Right, 0)]
    #[case::opening_press("select", MouseButton::Left, MouseButton::Right, 0)]
    #[case::secondary_held("row", MouseButton::Right, MouseButton::Left, 2)]
    fn a_choice_with_another_button_held_leaves_its_release_without_a_click(
        cx: &mut TestAppContext,
        #[case] from: &str,
        #[case] held: MouseButton,
        #[case] chooser: MouseButton,
        #[case] held_code: u8,
    ) {
        let mut s = select_scene(cx, 3);
        s.set_attribute(s.options[1], "disabled", "");
        if from == "select" {
            s.down(SelectScene::on_select(), held);
        } else {
            s.open();
            let row = s.row(0);
            let press = match from {
                "row" => row,
                "disabled" => s.row(1),
                _ => point(s.popup_bounds().left() + px(0.5), row.y),
            };
            s.down(press, held);
        }
        let row = s.row(2);
        s.down(row, chooser);
        s.fake.take();

        s.up(row, chooser);
        let chosen = s.walks();
        let open = s.is_open();
        s.move_to(SelectScene::outside());
        s.fake.take();
        s.up(SelectScene::outside(), held);
        // Every target, since a click could land on an ancestor of the two nodes.
        let mut released = s.fake.take();
        released.retain(|walked| {
            ["pointerup", "mouseup", "click", "auxclick", "contextmenu"]
                .contains(&walked.name.as_str())
        });
        s.down(SelectScene::outside(), MouseButton::Left);
        s.up(SelectScene::outside(), MouseButton::Left);

        let names: Vec<_> = chosen.iter().map(|walked| walked.name.as_str()).collect();
        assert_eq!(
            names[..5],
            ["input", "change", "pointerup", "mouseup", "click"]
        );
        let buttons: Vec<_> = chosen[2..5]
            .iter()
            .map(|walked| (walked.mouse().button, walked.mouse().buttons))
            .collect();
        assert_eq!(buttons, [(0, 0); 3]);
        assert!(!open);
        assert_eq!(s.selected(), [2]);
        let other = s.other;
        let ends: Vec<_> = released
            .iter()
            .map(|walked| (walked.label(), walked.mouse().button))
            .collect();
        assert_eq!(
            ends,
            [
                (format!("pointerup@{other}"), held_code),
                (format!("mouseup@{other}"), held_code)
            ]
        );
        assert_eq!(
            s.only(&["pointerdown", "mousedown", "pointerup", "mouseup", "click"]),
            ["pointerdown", "mousedown", "pointerup", "mouseup", "click"]
        );
    }

    #[gpui::test]
    fn a_move_after_a_choice_carries_the_button_still_held(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();
        let row = s.row(2);
        s.down(row, MouseButton::Left);
        s.down(row, MouseButton::Right);
        s.up(row, MouseButton::Right);
        s.fake.take();

        s.cx.simulate_mouse_move(
            SelectScene::outside(),
            Some(MouseButton::Left),
            gpui::Modifiers::none(),
        );

        let buttons: Vec<_> = s
            .walks()
            .iter()
            .filter(|walked| walked.name == "pointermove")
            .map(|walked| walked.mouse().buttons)
            .collect();
        assert_eq!(buttons, [1]);
    }

    #[gpui::test]
    fn a_release_over_the_popup_keeps_the_press_of_a_button_still_held(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.set_attribute(s.options[1], "disabled", "");
        s.down(SelectScene::on_select(), MouseButton::Right);
        s.down(SelectScene::on_select(), MouseButton::Left);
        let row = s.row(1);

        s.up(row, MouseButton::Left);

        assert!(has_state(&s.cells, s.select, ":active"));
        let held = s.cells.window.with(|window, ()| window.held_buttons, ());
        assert_eq!(held, 0b10);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::over_a_node(false)]
    #[case::over_a_scrollbar(true)]
    fn a_popup_press_released_outside_keeps_the_press_of_a_button_still_held(
        cx: &mut TestAppContext,
        #[case] over_bar: bool,
    ) {
        let mut s = select_scene(cx, 3);
        s.down(SelectScene::on_select(), MouseButton::Left);
        let row = s.row(2);
        s.down(row, MouseButton::Right);

        if over_bar {
            let (dispatcher, other) = (s.dispatcher.clone(), s.other);
            let payload = EventPayload::Mouse(MousePayload {
                button: 2,
                ..MousePayload::at(1.0, 1.0, inca_document::Modifiers::none())
            });
            s.cx.update(|window, cx| dispatcher.bar_released(other, &payload, window, cx));
        } else {
            s.up(SelectScene::outside(), MouseButton::Right);
        }
        let held = has_state(&s.cells, s.select, ":active");
        s.up(SelectScene::outside(), MouseButton::Left);

        assert_eq!(
            (held, has_state(&s.cells, s.select, ":active")),
            (true, false)
        );
    }

    #[gpui::test]
    fn a_choice_with_the_opening_button_held_keeps_the_press(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.down(SelectScene::on_select(), MouseButton::Left);
        let row = s.row(2);
        s.down(row, MouseButton::Right);

        s.up(row, MouseButton::Right);
        let chosen = (s.selected(), s.is_open());
        let held = has_state(&s.cells, s.select, ":active");
        s.up(SelectScene::outside(), MouseButton::Left);

        assert_eq!(chosen, (vec![2], false));
        assert_eq!(
            (held, has_state(&s.cells, s.select, ":active")),
            (true, false)
        );
    }

    #[gpui::test]
    fn a_release_over_the_popup_forgets_its_press(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.set_attribute(s.options[1], "disabled", "");
        s.open();
        let row = s.row(1);
        s.down(row, MouseButton::Left);
        s.up(row, MouseButton::Left);

        // A release with no press, as for a button pressed outside the window.
        s.up(SelectScene::outside(), MouseButton::Left);

        let other = s.other;
        assert_eq!(
            events_of(&s, &["pointerup", "mouseup"]),
            [format!("pointerup@{other}"), format!("mouseup@{other}")]
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::enabled_row("row", MouseButton::Left, false)]
    #[case::disabled_row("disabled", MouseButton::Left, false)]
    #[case::frame("frame", MouseButton::Left, false)]
    #[case::scrollbar("bar", MouseButton::Left, false)]
    #[case::released_over_the_select("row", MouseButton::Left, true)]
    #[case::secondary_button("row", MouseButton::Right, false)]
    fn a_drag_out_of_the_popup_reaches_no_node(
        cx: &mut TestAppContext,
        #[case] from: &str,
        #[case] button: MouseButton,
        #[case] to_select: bool,
    ) {
        let mut s = select_scene(cx, 40);
        s.set_attribute(s.options[1], "disabled", "");
        s.open();
        let row = s.row(2);
        let disabled = s.row(1);
        let popup = s.popup_bounds();
        let press = match from {
            "row" => row,
            "disabled" => disabled,
            "frame" => point(popup.left() + px(0.5), row.y),
            _ => point(popup.right() - px(5.0), row.y),
        };
        let release = if to_select {
            SelectScene::on_select()
        } else {
            SelectScene::outside()
        };

        s.down(press, button);
        s.move_to(release);
        s.up(release, button);

        assert_eq!(s.events(), Vec::<String>::new());
        assert!(s.is_open());
        assert_eq!(s.selected(), [0]);
    }

    #[gpui::test]
    fn a_press_outside_after_a_drag_out_releases_at_its_node(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();
        let row = s.row(2);
        s.down(row, MouseButton::Left);
        s.up(SelectScene::outside(), MouseButton::Left);

        s.down(SelectScene::outside(), MouseButton::Left);
        s.up(SelectScene::outside(), MouseButton::Left);

        assert!(!s.is_open());
        assert_eq!(
            s.only(&["pointerup", "mouseup", "click"]),
            ["pointerup", "mouseup"]
        );
    }

    #[gpui::test]
    fn a_click_after_a_lost_release_in_the_popup_completes(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();
        let row = s.row(2);
        s.down(row, MouseButton::Left);

        for _ in 0..2 {
            s.down(SelectScene::outside(), MouseButton::Left);
            s.up(SelectScene::outside(), MouseButton::Left);
        }

        assert_eq!(
            s.only(&["pointerup", "mouseup", "click"]),
            ["pointerup", "mouseup", "pointerup", "mouseup", "click"]
        );
    }

    #[gpui::test]
    fn a_release_after_the_popup_closed_reaches_no_node_for_its_press(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();
        let row = s.row(2);
        s.down(row, MouseButton::Left);
        s.key("escape");
        s.fake.take();

        s.up(SelectScene::outside(), MouseButton::Left);

        assert_eq!(s.events(), Vec::<String>::new());
    }

    #[gpui::test]
    fn a_scrollbar_release_of_a_press_in_the_popup_reaches_no_node(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        let (dispatcher, other) = (s.dispatcher.clone(), s.other);

        s.cx.update(|window, cx| {
            let payload = mouse_at(1.0, 1.0);
            dispatcher.popup_pressed(&payload, window, cx);
            dispatcher.bar_released(other, &payload, window, cx);
        });
        s.draw();

        assert_eq!(s.events(), Vec::<String>::new());
    }
}
