// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Text in a `textarea`: typing with Enter and `v-model`.

#![allow(clippy::unwrap_used)]

use super::common::{click, load, text_of};
use gpui::TestAppContext;

#[gpui::test]
fn typing_with_enter_into_a_v_model_textarea_updates_the_model(cx: &mut TestAppContext) {
    let mut h = load(cx, "textarea");
    click(&mut h, "field");

    h.keystrokes("a enter b");

    assert_eq!(text_of(&mut h, "mirror"), "a\nb");
}

#[gpui::test]
fn a_model_change_rewrites_the_textarea(cx: &mut TestAppContext) {
    let mut h = load(cx, "textarea");
    click(&mut h, "field");
    h.keystrokes("h i");
    click(&mut h, "clear");
    click(&mut h, "field");

    h.keystrokes("z");

    assert_eq!(text_of(&mut h, "mirror"), "x\nyz");
}
