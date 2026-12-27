// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The keys that step a number input and the drag of a range slider.

#![allow(clippy::unwrap_used)]

use super::common::{by_id, click, load, text_of};
use gpui::{Modifiers, MouseButton, TestAppContext, point, px};

#[gpui::test]
fn arrow_up_steps_a_number_input(cx: &mut TestAppContext) {
    let mut h = load(cx, "step");
    click(&mut h, "number");

    h.key_down("up");

    assert_eq!(text_of(&mut h, "number-value"), "2");
}

#[gpui::test]
fn a_pointer_drag_changes_the_value_of_a_range(cx: &mut TestAppContext) {
    let mut h = load(cx, "step");
    let area = by_id(&h.snapshot(), "range").bounds.unwrap();
    let at = |offset: f32| point(px(area.x + offset), px(area.y + area.height / 2.0));

    h.mouse_down(at(50.0), MouseButton::Left, Modifiers::none());
    let pressed = text_of(&mut h, "range-value");
    h.mouse_up(at(150.0), MouseButton::Left, Modifiers::none());

    assert_eq!(
        (pressed, text_of(&mut h, "range-value")),
        ("23".into(), "77".into())
    );
}
