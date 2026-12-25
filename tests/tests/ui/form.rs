// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `v-model` on checkboxes and radio buttons, and the submission and reset of a `form`.

#![allow(clippy::unwrap_used)]

use super::common::{click, load, text_of};
use gpui::TestAppContext;
use inca_host::harness::Harness;
use inca_test_macros::gpui_cases;

/// The `value` of the field `name`, read by the app.
fn field_value(h: &mut Harness) -> String {
    click(h, "read");
    text_of(h, "shown")
}

#[gpui_cases]
#[gpui::test]
#[case::a_boolean_checkbox(&["on"], "on-mirror", "true")]
#[case::an_array_checkbox_with_numbers(&["two", "one"], "picks-mirror", "[2,1]")]
#[case::an_array_checkbox_clicked_twice(&["one", "two", "one"], "picks-mirror", "[2]")]
#[case::a_true_value_checkbox(&["answer"], "answer-mirror", "yes")]
#[case::a_false_value_checkbox(&["answer", "answer"], "answer-mirror", "no")]
#[case::radios_with_numbers(&["first", "second"], "choice-mirror", "2")]
#[case::a_bound_type(&["dynamic"], "dynamic-mirror", "true")]
fn a_click_on_a_v_model_control_updates_the_model(
    cx: &mut TestAppContext,
    clicks: &[&str],
    mirror: &str,
    want: &str,
) {
    let mut h = load(cx, "form");

    for id in clicks {
        click(&mut h, id);
    }

    assert_eq!(text_of(&mut h, mirror), want);
}

#[gpui::test]
fn a_click_on_the_submit_button_runs_the_submit_listener(cx: &mut TestAppContext) {
    let mut h = load(cx, "form");

    click(&mut h, "send");

    assert_eq!(text_of(&mut h, "submits"), "1");
}

#[gpui::test]
fn enter_in_a_field_runs_the_submit_listener(cx: &mut TestAppContext) {
    let mut h = load(cx, "form");
    click(&mut h, "name");

    h.key_down("enter");

    assert_eq!(text_of(&mut h, "submits"), "1");
}

#[gpui::test]
fn a_reset_returns_a_typed_field_to_its_bound_value(cx: &mut TestAppContext) {
    let mut h = load(cx, "form");
    click(&mut h, "bound");
    h.type_text("x");
    click(&mut h, "read-bound");
    assert_ne!(text_of(&mut h, "shown-bound"), "1234");

    click(&mut h, "reset");
    click(&mut h, "read-bound");

    assert_eq!(text_of(&mut h, "shown-bound"), "1234");
}

#[gpui::test]
fn a_reset_button_restores_the_bound_default_of_a_v_model_field(cx: &mut TestAppContext) {
    let mut h = load(cx, "form");
    click(&mut h, "name");
    h.type_text("x");
    assert_ne!(field_value(&mut h), "Ada");

    click(&mut h, "reset");

    assert_eq!(field_value(&mut h), "Ada");
}
