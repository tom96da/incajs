// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A node focused as the app mounts.

use super::common::{load, text_of};
use gpui::TestAppContext;

#[gpui::test]
fn a_node_focused_in_on_mounted_fires_focus(cx: &mut TestAppContext) {
    let mut h = load(cx, "keyboard");

    assert_eq!(text_of(&mut h, "log"), "a:focus");
}
