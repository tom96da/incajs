// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `tabindex` in a real `.vue` app.

use super::common::{click, load, text_of};
use gpui::TestAppContext;

#[gpui::test]
fn a_template_tabindex_reads_back_through_the_ref(cx: &mut TestAppContext) {
    let mut h = load(cx, "tabindex");

    click(&mut h, "read-tabindex");

    assert_eq!(text_of(&mut h, "readback"), "3");
}
