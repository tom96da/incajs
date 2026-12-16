// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What JS sees of constraint validation once a window draws the next frame.

#![allow(clippy::unwrap_used)]

use std::rc::Rc;

use crate::support::rig::{self as wiring, TestRoot};
use gpui::{AppContext as _, TestAppContext, WindowHandle};
use inca_jsenv::Engine;

/// An active window over a required, empty `input` and a focusable `div`, which a script reads as
/// `input` and `other`.
struct Scene {
    engine: Rc<Engine>,
    window: WindowHandle<TestRoot>,
}

impl Scene {
    fn new(cx: &mut TestAppContext) -> Self {
        let (rig, parent, others) = wiring::focusable_tree(1, false);
        let input = {
            let mut document = rig.cells.document.borrow_mut();
            let input = document.create_node("input").unwrap();
            document
                .append_child(&*rig.cells.window.borrow(), parent, input)
                .unwrap();
            document.set_attribute(input, "required", true).unwrap();
            input
        };
        let engine = wiring::engine_for(&rig);
        engine
            .eval::<()>(&format!(
                r"
                globalThis.input = __inca_native__.nodeHandle({input})[0];
                globalThis.other = __inca_native__.nodeHandle({})[0];
                ",
                others[0]
            ))
            .unwrap();
        let window = wiring::mount_active(cx, &rig, &engine, parent);
        Self { engine, window }
    }

    /// Runs `script`, then draws one frame.
    fn run(&self, cx: &mut TestAppContext, script: &str) {
        self.engine.eval::<()>(script).unwrap();
        cx.update_window(self.window.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    /// `expression` as JSON.
    fn read(&self, expression: &str) -> String {
        self.engine
            .eval(&format!("JSON.stringify({expression})"))
            .unwrap()
    }

    /// Records the type of each `invalid`, `focus` and `focusin` at the input in `seen`.
    fn record(&self) {
        self.engine
            .eval::<()>(
                r"
                globalThis.seen = [];
                for (const type of ['invalid', 'focus', 'focusin']) {
                    __inca_test_listen__(input.__node_id, type, (e) => seen.push(e.type));
                }
                ",
            )
            .unwrap();
    }
}

#[gpui::test]
fn report_validity_gives_the_invalid_control_an_indicated_focus(cx: &mut TestAppContext) {
    let scene = Scene::new(cx);
    // A text input, or a first focus, is indicated by a plain focus request too.
    scene.run(cx, "input.setAttribute('type', 'checkbox');");
    scene.run(cx, "other.focus({ focusVisible: false });");

    scene.run(cx, "input.reportValidity();");

    let focus = scene.read(
        r"
        [
            __inca_native__.activeElement(__inca_native__.documentNodeId()) === input.__node_id,
            input.matches(':focus'),
            input.matches(':focus-visible'),
        ]
        ",
    );
    assert_eq!(focus, "[true,true,true]");
}

#[gpui::test]
fn report_validity_scrolls_the_invalid_control_into_view(cx: &mut TestAppContext) {
    let scene = Scene::new(cx);
    scene.run(
        cx,
        r"
        const n = __inca_native__;
        globalThis.box = n.createNode('div')[0].__node_id;
        n.setStyle(box, 'height', 100);
        n.setStyle(box, 'overflow_y', 'scroll');
        n.appendChild(n.linkedNode(input.__node_id, 'parent'), box);
        const spacer = n.createNode('div')[0].__node_id;
        n.setStyle(spacer, 'height', 200);
        n.appendChild(box, spacer);
        n.appendChild(box, input.__node_id);
        ",
    );
    let offset = "__inca_native__.scrollOf(box)[1]";
    assert_eq!(scene.read(offset), "0");

    scene.run(cx, "input.reportValidity();");

    assert_ne!(scene.read(offset), "0");
}

#[gpui::test]
fn report_validity_fires_invalid_before_focus_and_focusin(cx: &mut TestAppContext) {
    let scene = Scene::new(cx);
    scene.record();

    scene.run(cx, "input.reportValidity();");

    assert_eq!(scene.read("seen"), r#"["invalid","focus","focusin"]"#);
}

#[gpui::test]
fn report_validity_of_a_hidden_control_fires_invalid_alone(cx: &mut TestAppContext) {
    let scene = Scene::new(cx);
    scene.record();
    scene.run(
        cx,
        "__inca_native__.setStyle(input.__node_id, 'display', 'none');",
    );

    scene.run(cx, "input.reportValidity();");

    assert_eq!(scene.read("seen"), r#"["invalid"]"#);
}

#[gpui::test]
fn a_custom_message_restyles_an_invalid_rule_until_it_is_cleared(cx: &mut TestAppContext) {
    let scene = Scene::new(cx);
    scene.run(
        cx,
        r"
        const n = __inca_native__;
        input.value = 'a';
        n.setInnerHtml(
            n.headElement(n.documentNodeId()),
            '<style>input { width: 80px; } input:invalid { width: 50px; }</style>',
        );
        ",
    );
    let width = "input.getBoundingClientRect().width";
    assert_eq!(scene.read(width), "80");

    scene.run(cx, "input.setCustomValidity('x');");
    assert_eq!(scene.read(width), "50");

    scene.run(cx, "input.setCustomValidity('');");
    assert_eq!(scene.read(width), "80");
}
