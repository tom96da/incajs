// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What JS sees of the style of a node.

#![allow(clippy::unwrap_used)]

use crate::support::rig::{self as wiring, Rig};

#[test]
fn a_visibility_written_from_js_reads_back_as_the_written_text() {
    let rig = Rig::default();
    let node = rig.cells.document.borrow_mut().create_node("div").unwrap();
    let engine = wiring::engine_for(&rig);

    let read = engine
        .eval::<String>(&format!(
            r"
            const style = __inca_native__.styleOf({node});
            style.visibility = 'hidden';
            style.visibility;
            "
        ))
        .unwrap();

    assert_eq!(read, "hidden");
}
