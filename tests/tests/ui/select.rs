// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `v-model` on a `select`.

#![allow(clippy::unwrap_used)]

use super::common::{load, node_id, text_of};
use gpui::TestAppContext;

#[gpui::test]
fn a_choice_in_a_v_model_select_updates_the_model(cx: &mut TestAppContext) {
    let mut h = load(cx, "select");
    let select = node_id(&mut h, "pick");
    let second = serde_json::from_str(&text_of(&mut h, "second-id")).unwrap();

    h.select(select, second);

    assert_eq!(text_of(&mut h, "mirror"), "b");
}
