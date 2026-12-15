// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pointer capture, read through a real `.vue` app.

use super::common::{center, load, nudge, text_of};
use gpui::{Modifiers, MouseButton, TestAppContext};

const LEFT: Option<MouseButton> = Some(MouseButton::Left);

#[gpui::test]
fn a_capture_follows_its_node_when_vue_moves_it(cx: &mut TestAppContext) {
    let mut h = load(cx, "capture");
    let a = center(&mut h, "a");
    h.mouse_down(a, MouseButton::Left, Modifiers::none());
    h.move_to(nudge(a), LEFT, Modifiers::none());
    h.key_down("m");

    h.move_to(nudge(nudge(a)), LEFT, Modifiers::none());

    assert_eq!(text_of(&mut h, "caps"), "gotpointercapture@a");
}
