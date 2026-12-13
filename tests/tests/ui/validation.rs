// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The constraint validation members as a real `.vue` app uses them.

#![allow(clippy::unwrap_used)]

use super::common::{by_id, click, load, near, text_of};
use gpui::TestAppContext;
use inca_host::harness::Harness;

fn field_width(h: &mut Harness) -> f32 {
    by_id(&h.snapshot(), "field").bounds.unwrap().width
}

#[gpui::test]
fn the_oninvalid_property_a_template_binds_runs_on_check_validity(cx: &mut TestAppContext) {
    let mut h = load(cx, "validation");
    assert_eq!(text_of(&mut h, "checks"), "0");

    click(&mut h, "check");

    assert_eq!(text_of(&mut h, "checks"), "1");
}

#[gpui::test]
fn a_custom_message_a_watcher_sets_makes_the_input_invalid(cx: &mut TestAppContext) {
    let mut h = load(cx, "validation");
    near(field_width(&mut h), 80.0);

    click(&mut h, "block");
    near(field_width(&mut h), 50.0);
    click(&mut h, "report");

    assert_eq!(text_of(&mut h, "reports"), "1");
}
