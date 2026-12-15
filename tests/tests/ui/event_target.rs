// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `target`, `currentTarget` and `composedPath()` as a script of a real `.vue` app reads them.

use super::common::{click, load, text_of};
use gpui::TestAppContext;

const CLICK: &str = concat!(
    "click:inner>outer[inner,outer,app,app,body,html,document,window] ",
    "this:true ref:true reactive:true"
);

// The path holds the fixture's own `app`, the container `app` under `body`, `body` and `html`.
#[gpui::test]
fn a_script_click_carries_the_ref_objects_and_this(cx: &mut TestAppContext) {
    let mut h = load(cx, "event-target");
    click(&mut h, "fire");
    assert_eq!(text_of(&mut h, "log"), CLICK);
}
