// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Box geometry read through template refs in a real `.vue` app.

#![allow(clippy::unwrap_used)]

use super::common::{click, load, text_of};
use gpui::TestAppContext;

#[gpui::test]
fn offset_parent_is_the_containing_ref(cx: &mut TestAppContext) {
    let mut h = load(cx, "geometry");
    click(&mut h, "measure");

    assert_eq!(text_of(&mut h, "parent"), "true");
}

#[gpui::test]
fn a_read_during_mount_sees_zeros_and_a_null_offset_parent(cx: &mut TestAppContext) {
    let mut h = load(cx, "geometry");

    assert_eq!(text_of(&mut h, "mounted"), "0,0,null");
}
