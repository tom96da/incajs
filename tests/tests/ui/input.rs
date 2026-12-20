// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `v-model` on an `input`.

#![allow(clippy::unwrap_used)]

use super::common::{by_id, click, load, near, text_of};
use gpui::TestAppContext;
use inca_host::harness::Harness;

fn box_width(h: &mut Harness) -> f32 {
    by_id(&h.snapshot(), "box").bounds.unwrap().width
}

#[gpui::test]
fn a_checkbox_follows_its_bound_checked_after_a_user_toggle(cx: &mut TestAppContext) {
    let mut h = load(cx, "input");
    click(&mut h, "box");
    near(box_width(&mut h), 80.0);

    click(&mut h, "flip");
    near(box_width(&mut h), 80.0);
    click(&mut h, "flip");

    near(box_width(&mut h), 40.0);
}

#[gpui::test]
fn typing_into_a_v_model_input_updates_the_model(cx: &mut TestAppContext) {
    let mut h = load(cx, "input");
    click(&mut h, "field");

    h.type_text("hi");

    assert_eq!(text_of(&mut h, "mirror"), "hi");
}

#[gpui::test]
fn a_model_change_rewrites_the_input(cx: &mut TestAppContext) {
    let mut h = load(cx, "input");
    click(&mut h, "field");
    h.type_text("hi");
    click(&mut h, "clear");
    click(&mut h, "field");

    h.key_down("x");

    assert_eq!(text_of(&mut h, "mirror"), "x");
}
