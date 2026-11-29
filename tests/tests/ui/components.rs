// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Props, slots and emits across a parent and a child component.

#![allow(clippy::unwrap_used)]

use super::common::{by_id, child_ids, click, has_id, load, near, text, text_of};
use gpui::TestAppContext;

#[gpui::test]
fn the_child_renders_the_prop_and_the_slotted_content(cx: &mut TestAppContext) {
    let snap = load(cx, "components").snapshot();

    assert_eq!(text(by_id(&snap, "title")), "First");
    assert_eq!(text(by_id(&snap, "slotted")), "Slotted");
}

#[gpui::test]
fn the_slot_box_sits_below_the_title_and_holds_the_slotted_content(cx: &mut TestAppContext) {
    let snap = load(cx, "components").snapshot();
    let title = by_id(&snap, "title").bounds.unwrap();
    let slot = by_id(&snap, "slot").bounds.unwrap();
    let slotted = by_id(&snap, "slotted").bounds.unwrap();

    near(slot.y, title.y + 20.0);
    near(slotted.x, slot.x);
    near(slotted.y, slot.y);
    near(slotted.width, 60.0);
}

#[gpui::test]
fn a_changed_parent_value_reaches_the_child_prop(cx: &mut TestAppContext) {
    let mut h = load(cx, "components");

    click(&mut h, "rename");

    assert_eq!(text_of(&mut h, "title"), "Second");
}

#[gpui::test]
fn an_emit_after_a_click_updates_the_parent_state(cx: &mut TestAppContext) {
    let mut h = load(cx, "components");
    assert_eq!(text_of(&mut h, "total"), "0");

    click(&mut h, "bump");
    click(&mut h, "bump");

    assert_eq!(text_of(&mut h, "total"), "10");
}

#[gpui::test]
fn a_kept_alive_component_keeps_its_state_and_its_click_after_reactivation(
    cx: &mut TestAppContext,
) {
    let mut h = load(cx, "components-keepalive");
    click(&mut h, "tally");
    click(&mut h, "switch");
    assert!(!has_id(&h.snapshot(), "tally"));

    click(&mut h, "switch");

    assert_eq!(text_of(&mut h, "tally"), "Tally: 1");
    click(&mut h, "tally");
    assert_eq!(text_of(&mut h, "tally"), "Tally: 2");
}

#[gpui::test]
fn a_teleport_to_body_renders_its_content_as_the_last_child_of_body(cx: &mut TestAppContext) {
    let snap = load(cx, "teleport-target").snapshot();
    let body = snap.find(&|n| n.tag == "body").unwrap();

    assert_eq!(child_ids(body), ["app", "teleported"]);
}
