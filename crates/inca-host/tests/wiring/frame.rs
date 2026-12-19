// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the script sees of a frame: the released-node hook, the failures of a release and the
//! focus a listener applies.

#![allow(clippy::unwrap_used, unused_imports)]

use std::rc::Rc;

use crate::support::Reported;
use crate::support::Wired;
use gpui::{AppContext as _, TestAppContext};
use inca_node::NodeId;
use inca_window::Cells;

use super::support::*;

const RELEASED: &str = r"
        globalThis.released = [];
        globalThis.__inca_released__ = (nodes, callbacks) => {
            globalThis.released.push([nodes, callbacks]);
        };
        ";

struct Scene {
    dispatcher: Wired,
    cells: Rc<Cells>,
    reported: Reported,
    window: gpui::WindowHandle<Frame>,
}

/// A window over a fresh cells whose engine runs `hook_js` first.
fn scene(cx: &mut TestAppContext, hook_js: &str) -> Scene {
    let (dispatcher, cells, reported) = dispatcher_with_engine();
    dispatcher.engine.eval::<()>(hook_js).unwrap();
    let frame = Rc::new(dispatcher.dispatcher().clone());
    let window = cx.add_window(|_, _| Frame(frame));
    Scene {
        dispatcher,
        cells,
        reported,
        window,
    }
}

impl Scene {
    fn js(&self, source: &str) {
        self.dispatcher.engine.eval::<()>(source).unwrap();
    }

    fn json(&self, js: &str) -> serde_json::Value {
        eval_json(&self.dispatcher, js)
    }

    /// Frame callbacks the last draw asked for.
    fn requested_frames(&self, cx: &mut TestAppContext) -> usize {
        cx.update_window(self.window.into(), |_, window, cx| {
            window.simulate_next_frame(cx)
        })
        .unwrap()
    }
}

/// A scene with an orphan that has a listener, whose callback table is frozen.
fn scene_with_frozen_callbacks(cx: &mut TestAppContext) -> Scene {
    let scene = scene(cx, RELEASED);
    scene.js(r"
            const n = __inca_native__;
            __inca_test_add__(n.createNode('div')[0].__node_id, 'click', () => {}, false, false);
            ");
    scene.dispatcher.engine.with(|ctx| {
        let object: rquickjs::Object = ctx.globals().get("Object").unwrap();
        let freeze: rquickjs::Function = object.get("freeze").unwrap();
        for key in ["callbacks", "weakCallbacks"] {
            let table: rquickjs::Object = inca_jsenv::vault(&ctx).unwrap().get(key).unwrap();
            freeze.call::<_, ()>((table,)).unwrap();
        }
    });
    scene
}

/// A scene with an orphan whose listener names a signal, and a signal table that is gone.
fn scene_with_broken_signal_table(cx: &mut TestAppContext) -> Scene {
    let scene = scene(cx, RELEASED);
    scene.js(r"
            const n = __inca_native__;
            globalThis.signal = new AbortController().signal;
            __inca_test_add__(n.createNode('div')[0].__node_id, 'click', () => {}, false, false, signal);
            ");
    scene.dispatcher.engine.with(|ctx| {
        inca_jsenv::vault(&ctx).unwrap().set("abort", 0).unwrap();
    });
    scene
}

#[gpui::test]
fn the_hook_receives_the_freed_ids_once(cx: &mut TestAppContext) {
    let scene = scene(cx, RELEASED);
    scene.js(r"
            const n = __inca_native__;
            globalThis.top = n.createNode('div')[0].__node_id;
            globalThis.leaf = n.createNode('div')[0].__node_id;
            n.appendChild(top, leaf);
            globalThis.cb = __inca_test_add__(leaf, 'click', () => {}, false, false);
            ");

    draw(cx, scene.window);
    draw(cx, scene.window);

    assert_eq!(
        scene.json("[globalThis.released, [top, leaf, cb]]"),
        serde_json::json!([[[[4, 5], [1]]], [4, 5, 1]])
    );
    assert!(
        scene
            .cells
            .document
            .with(|d, ()| d.tree().get(4).is_none(), ())
    );
}

#[gpui::test]
fn a_swept_node_unpins_the_dependent_its_listener_names(cx: &mut TestAppContext) {
    let scene = scene(cx, RELEASED);
    scene.js(r"
            const n = __inca_native__;
            globalThis.keep = new AbortController();
            (() => {
                const dependent = AbortSignal.any([keep.signal]);
                const orphan = n.createNode('div')[0].__node_id;
                __inca_test_add__(orphan, 'click', () => {}, false, false, dependent);
                globalThis.w = new WeakRef(dependent);
            })();
            ");

    draw(cx, scene.window);
    for _ in 0..2 {
        scene.dispatcher.engine.with(|ctx| ctx.run_gc());
        drop(scene.dispatcher.engine.run_jobs());
    }

    assert_eq!(
        scene.json("w.deref() === undefined"),
        serde_json::json!(true)
    );
}

#[gpui::test]
fn the_hook_receives_the_content_ids_of_a_swept_template(cx: &mut TestAppContext) {
    let scene = scene(cx, RELEASED);
    scene.js(r"
            const n = __inca_native__;
            globalThis.template = n.createNode('template')[0].__node_id;
            globalThis.content = n.templateContent(template);
            ");

    draw(cx, scene.window);

    assert_eq!(
        scene.json("[globalThis.released.map(([n]) => n), [template, content]]"),
        serde_json::json!([[[4, 5]], [4, 5]])
    );
}

#[gpui::test]
fn the_released_hook_receives_its_ids_past_an_inherited_index_setter(cx: &mut TestAppContext) {
    let scene = scene(
        cx,
        "globalThis.__inca_released__ = (nodes, callbacks) => (globalThis.last = [nodes, callbacks]);",
    );
    scene.js(r"
            const n = __inca_native__;
            globalThis.top = n.createNode('div')[0].__node_id;
            globalThis.cb = __inca_test_add__(top, 'click', () => {}, false, false);
            Object.defineProperty(Array.prototype, 0, {
                set(value) {
                    globalThis.caught = value;
                },
                configurable: true,
            });
            ");

    draw(cx, scene.window);

    assert_eq!(
        scene.json("[globalThis.last, [top, cb], globalThis.caught === undefined]"),
        serde_json::json!([[[4], [1]], [4, 1], true])
    );
}

#[gpui::test]
fn a_hook_that_throws_is_reported(cx: &mut TestAppContext) {
    let scene = scene(
        cx,
        "globalThis.__inca_released__ = () => { throw new Error('boom'); };",
    );
    scene.js("__inca_native__.createNode('div')[0].__node_id;");
    let node = focusable_node(&scene.dispatcher, &scene.cells);
    scene
        .cells
        .document
        .with_mut(|document, node| document.request_focus(node, true), node);

    draw(cx, scene.window);

    let reported = errors(&scene.reported);
    assert_eq!(reported.len(), 1);
    assert!(reported[0].message().contains("boom"));
}

#[gpui::test]
fn a_failed_release_of_callback_entries_is_reported(cx: &mut TestAppContext) {
    let scene = scene_with_frozen_callbacks(cx);

    draw(cx, scene.window);

    assert_eq!(errors(&scene.reported).len(), 1);
}

#[gpui::test]
fn a_failed_release_of_callback_entries_still_calls_the_hook(cx: &mut TestAppContext) {
    let scene = scene_with_frozen_callbacks(cx);

    draw(cx, scene.window);

    assert_eq!(
        scene.json("globalThis.released.length"),
        serde_json::json!(1)
    );
}

#[gpui::test]
fn a_failed_settle_of_the_signal_links_is_reported(cx: &mut TestAppContext) {
    let scene = scene_with_broken_signal_table(cx);

    draw(cx, scene.window);

    let reported = errors(&scene.reported);
    assert_eq!(reported.len(), 1);
    assert!(reported[0].message().contains("Error converting"));
}

#[gpui::test]
fn a_failed_settle_of_the_signal_links_still_calls_the_hook(cx: &mut TestAppContext) {
    let scene = scene_with_broken_signal_table(cx);

    draw(cx, scene.window);

    assert_eq!(
        scene.json("globalThis.released.length"),
        serde_json::json!(1)
    );
}

#[gpui::test]
fn a_hook_that_throws_lets_the_frame_finish(cx: &mut TestAppContext) {
    let scene = scene(
        cx,
        "globalThis.__inca_released__ = () => { throw new Error('boom'); };",
    );
    scene.js("__inca_native__.createNode('div')[0].__node_id;");
    let node = focusable_node(&scene.dispatcher, &scene.cells);
    scene
        .cells
        .document
        .with_mut(|document, node| document.request_focus(node, true), node);

    draw(cx, scene.window);

    assert_eq!(
        scene.json("globalThis.seen"),
        serde_json::json!([format!("focus:{node}")])
    );
    assert!(
        !scene
            .cells
            .document
            .with(|d, ()| d.tree().has_orphans(), ())
    );
}

#[gpui::test]
fn a_hook_that_creates_nodes_and_fires_events_leaves_the_next_frame_to_free_them(
    cx: &mut TestAppContext,
) {
    let scene = scene(
        cx,
        r"
            globalThis.released = [];
            globalThis.__inca_released__ = (nodes) => {
                globalThis.released.push(nodes);
                if (globalThis.released.length > 1) return;
                __inca_native__.createNode('div')[0].__node_id;
                __inca_native__.click(__inca_native__.bodyElement(__inca_native__.documentNodeId()));
            };
            ",
    );
    scene.js("__inca_native__.createNode('div')[0].__node_id;");

    draw(cx, scene.window);
    assert_eq!(scene.json("globalThis.released"), serde_json::json!([[4]]));
    assert!(scene.requested_frames(cx) > 0);
    assert_eq!(errors(&scene.reported).len(), 0);

    draw(cx, scene.window);
    assert_eq!(
        scene.json("globalThis.released"),
        serde_json::json!([[4], [5]])
    );
    assert_eq!(scene.requested_frames(cx), 0);
}

#[gpui::test]
fn without_a_hook_a_frame_still_frees_the_orphans(cx: &mut TestAppContext) {
    let scene = scene(cx, "");
    scene.js(r"
            globalThis.node = __inca_native__.createNode('div')[0].__node_id;
            __inca_test_add__(node, 'click', () => {}, false, false);
            ");

    draw(cx, scene.window);

    assert!(
        scene
            .cells
            .document
            .with(|d, ()| d.tree().get(4).is_none(), ())
    );
    assert!(
        scene
            .cells
            .document
            .with(|d, ()| d.listeners().is_empty(), ())
    );
}

#[gpui::test]
fn a_swept_node_releases_the_table_entries_of_its_listeners(cx: &mut TestAppContext) {
    let scene = scene(cx, "");
    scene.js(r"
            globalThis.node = __inca_native__.createNode('div')[0].__node_id;
            __inca_test_add__(node, 'click', () => {}, false, false);
            ");

    draw(cx, scene.window);

    assert!(!callback_stored(&scene.dispatcher.engine, 1));
}

#[gpui::test]
fn without_a_hook_a_frame_reports_nothing(cx: &mut TestAppContext) {
    let scene = scene(cx, "");
    scene.js(r"
            globalThis.node = __inca_native__.createNode('div')[0].__node_id;
            __inca_test_add__(node, 'click', () => {}, false, false);
            ");

    draw(cx, scene.window);

    assert_eq!(errors(&scene.reported).len(), 0);
}

#[gpui::test]
fn a_removed_focused_node_is_swept_without_a_blur(cx: &mut TestAppContext) {
    let scene = scene(cx, RELEASED);
    let node = focusable_node(&scene.dispatcher, &scene.cells);
    scene
        .cells
        .document
        .with_mut(|document, node| document.request_focus(node, true), node);
    draw(cx, scene.window);
    scene.js("globalThis.seen = [];");

    scene.js(&format!(
        "__inca_native__.removeChild(__inca_native__.bodyElement(__inca_native__.documentNodeId()), {node});"
    ));
    draw(cx, scene.window);

    assert_eq!(scene.json("globalThis.seen"), serde_json::json!([]));
    assert_eq!(
        scene.json("globalThis.released.map(([n]) => n)"),
        serde_json::json!([[node]])
    );
    assert!(
        scene
            .cells
            .document
            .with(|d, node| d.tree().get(node).is_none(), node)
    );
}

#[gpui::test]
fn a_frame_without_orphans_does_not_call_the_hook(cx: &mut TestAppContext) {
    let scene = scene(cx, RELEASED);
    scene.js(
            "__inca_native__.appendChild(__inca_native__.bodyElement(__inca_native__.documentNodeId()), __inca_native__.createNode('div')[0].__node_id);",
        );

    draw(cx, scene.window);

    assert_eq!(scene.json("globalThis.released"), serde_json::json!([]));
}

/// Two focusable nodes, drawn once, whose first node's `focus` listener focuses the second and
/// stores in `out` what `matches(':focus')`, `querySelector` and `closest` answer then.
fn focus_and_query_in_a_focus_listener(cx: &mut TestAppContext) -> (Scene, NodeId, NodeId) {
    let scene = scene(cx, "");
    let first = focusable_node(&scene.dispatcher, &scene.cells);
    let second = focusable_node(&scene.dispatcher, &scene.cells);
    draw(cx, scene.window);
    listen(
        &scene.dispatcher,
        first,
        "focus",
        &format!(
            r"() => {{
                const n = __inca_native__;
                n.focusNode({second});
                globalThis.out = [
                    n.nodeHandle({first})[0].matches(':focus'),
                    n.nodeHandle({second})[0].matches(':focus'),
                    n.querySelector(n.bodyElement(n.documentNodeId()), ':focus') === {second},
                    n.closest({second}, ':focus') === {second},
                ];
            }}"
        ),
    );
    scene.cells.document.with_mut(
        |document, first| document.request_focus(first, false),
        first,
    );
    draw(cx, scene.window);
    (scene, first, second)
}

#[gpui::test]
fn a_focus_query_in_a_focus_listener_keeps_the_drawn_focus_of_the_frame(cx: &mut TestAppContext) {
    let (scene, first, second) = focus_and_query_in_a_focus_listener(cx);

    let focused = scene.cells.document.with(
        |document, (first, second)| {
            let tree = document.tree();
            (tree.is_focused(first), tree.is_focused(second))
        },
        (first, second),
    );
    assert_eq!(focused, (true, false));
}

#[gpui::test]
fn a_focus_query_in_a_focus_listener_sees_the_focus_it_queued(cx: &mut TestAppContext) {
    let (scene, _first, _second) = focus_and_query_in_a_focus_listener(cx);

    assert_eq!(
        read_out(&scene.dispatcher),
        serde_json::json!([false, true, true, true])
    );
}
