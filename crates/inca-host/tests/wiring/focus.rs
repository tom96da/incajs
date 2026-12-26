// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What JS sees of focus. A focus request the window applies on a frame reaches the JS listeners
//! as `focus`, `blur`, `focusin` and `focusout`, a blur that no request starts (an ancestor turning
//! `display: none`) reaches them too, and a node the script destroys drops its focus handle.

#![allow(clippy::unwrap_used)]

use super::support::js_scene;
use crate::support::rig::{self as wiring, Rig};
use gpui::{TestAppContext, prelude::*};
use inca_document::DocumentState;
use inca_jsenv::Engine;
use inca_node::NodeId;
use inca_test_macros::gpui_cases;

/// Two focusable sibling nodes wrapped in a common parent, the root
/// `TestRoot` renders.
fn build_focusable_pair() -> (Rig, NodeId, NodeId) {
    let (host, parent, children) = wiring::focusable_tree(2, false);
    (host, parent, children[0])
}

fn children_of(host: &Rig, parent: NodeId) -> Vec<NodeId> {
    host.document.with(
        |document, parent| document.tree().get(parent).unwrap().children().to_vec(),
        parent,
    )
}

/// Records `type:target` of `"focus"` and `"blur"` on the children of
/// `parent`.
fn install_focus_recorder(engine: &Engine, host: &Rig, parent: NodeId) {
    engine.eval::<()>("globalThis.seen = [];").unwrap();
    let children = children_of(host, parent);
    wiring::listen_each(
        engine,
        &children,
        &["focus", "blur"],
        "(event) => { globalThis.seen.push(`${event.type}:${event.target}`); }",
        false,
    );
}

#[gpui::test]
fn focus_node_dispatches_focus_next_frame(cx: &mut TestAppContext) {
    let (host, parent, a) = build_focusable_pair();
    let engine = wiring::engine_for(&host);
    install_focus_recorder(&engine, &host, parent);
    let window = wiring::mount_active(cx, &host, &engine, parent);
    assert_eq!(
        engine
            .eval::<String>("JSON.stringify(globalThis.seen)")
            .unwrap(),
        "[]",
        "mounting must never touch the JS engine"
    );

    cx.update_window(window.into(), |_root, window, cx| {
        wiring::request_focus(&host, a);
        window.draw(cx).clear(cx);
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(
        engine
            .eval::<String>("JSON.stringify(globalThis.seen)")
            .unwrap(),
        format!(r#"["focus:{a}"]"#)
    );
}

/// `blurNode` when nothing is focused must not fire a spurious `"blur"`.
#[gpui::test]
fn blur_node_with_nothing_focused_reports_nothing(cx: &mut TestAppContext) {
    let (host, parent, a) = build_focusable_pair();
    let engine = wiring::engine_for(&host);
    install_focus_recorder(&engine, &host, parent);
    let window = wiring::mount_active(cx, &host, &engine, parent);

    cx.update_window(window.into(), |_root, window, cx| {
        host.document.with_mut(DocumentState::request_blur, a);
        window.draw(cx).clear(cx);
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(
        engine
            .eval::<String>("JSON.stringify(globalThis.seen)")
            .unwrap(),
        "[]"
    );
}

/// Destroying a focused node reports no `"blur"`. Its listeners are
/// already gone by the time `destroyNode` returns, the same as any other
/// event kind's registrations on a destroyed node.
#[gpui::test]
fn destroying_a_focused_node_reports_no_blur(cx: &mut TestAppContext) {
    let (host, parent, a) = build_focusable_pair();
    let engine = wiring::engine_for(&host);
    install_focus_recorder(&engine, &host, parent);
    let window = wiring::mount_active(cx, &host, &engine, parent);

    cx.update_window(window.into(), |_root, window, cx| {
        wiring::request_focus(&host, a);
        window.draw(cx).clear(cx);
    })
    .unwrap();
    cx.run_until_parked();
    engine.eval::<()>("globalThis.seen = [];").unwrap();

    cx.update_window(window.into(), |_root, window, cx| {
        drop(host.cells.document.with_mut_both(
            &host.cells.window,
            |document, window, a| document.destroy_node(window, a),
            a,
        ));
        window.draw(cx).clear(cx);
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(
        engine
            .eval::<String>("JSON.stringify(globalThis.seen)")
            .unwrap(),
        "[]"
    );
}

/// `focusNode` queues its requests: two calls before the next frame both
/// take effect, in order.
#[gpui::test]
fn two_focus_node_calls_before_the_next_frame_both_take_effect(cx: &mut TestAppContext) {
    let (host, parent, a) = build_focusable_pair();
    let b = children_of(&host, parent)[1];
    let engine = wiring::engine_for(&host);
    install_focus_recorder(&engine, &host, parent);
    let window = wiring::mount_active(cx, &host, &engine, parent);

    cx.update_window(window.into(), |_root, window, cx| {
        wiring::request_focus(&host, a);
        wiring::request_focus(&host, b);
        window.draw(cx).clear(cx);
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(
        engine
            .eval::<String>("JSON.stringify(globalThis.seen)")
            .unwrap(),
        format!(r#"["focus:{a}","blur:{a}","focus:{b}"]"#),
        "both requests must take effect, in order"
    );
}

/// Runs `script` against the host's bindings, then draws one frame.
fn run_then_draw(
    cx: &mut TestAppContext,
    engine: &Engine,
    host: &Rig,
    parent: NodeId,
    script: &str,
) {
    let window = wiring::mount_root(cx, host, &wiring::engine_for(host), parent);
    engine.eval::<()>(script).unwrap();
    cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn focus_then_destroy_in_one_tick_leaves_no_handle(cx: &mut TestAppContext) {
    let (host, parent, a) = build_focusable_pair();
    let engine = wiring::engine_for(&host);

    let script = format!("__inca_native__.focusNode({a}); __inca_native__.destroyNode({a});");
    run_then_draw(cx, &engine, &host, parent, &script);

    assert!(host.cells.focus_handle(a).is_none());
}

/// `blurNode(id)` blurs only when `id` is the focused node: another node's
/// id, or an unknown one, leaves focus alone.
#[gpui_cases]
#[gpui::test]
#[case::another_node(Some(1))]
#[case::unknown_node(None)]
fn blur_node_of_a_node_that_is_not_focused_is_a_no_op(
    cx: &mut TestAppContext,
    other: Option<usize>,
) {
    let (host, parent, a) = build_focusable_pair();
    let other_id = other.map_or(999, |i| children_of(&host, parent)[i]);
    let engine = wiring::engine_for(&host);
    install_focus_recorder(&engine, &host, parent);
    let window = wiring::mount_active(cx, &host, &engine, parent);
    cx.update_window(window.into(), |_root, window, cx| {
        wiring::request_focus(&host, a);
        window.draw(cx).clear(cx);
    })
    .unwrap();
    cx.run_until_parked();
    engine.eval::<()>("globalThis.seen = [];").unwrap();

    cx.update_window(window.into(), |_root, window, cx| {
        host.document
            .with_mut(DocumentState::request_blur, other_id);
        window.draw(cx).clear(cx);
    })
    .unwrap();
    cx.run_until_parked();

    let seen = engine.eval::<String>("JSON.stringify(seen)").unwrap();
    assert_eq!(seen, "[]", "blur of {other_id} must not blur {a}");
    let still_focused = cx
        .update_window(window.into(), |_, window, cx| {
            host.cells.focus_handle(a).unwrap().is_focused(window) && window.focused(cx).is_some()
        })
        .unwrap();
    assert!(still_focused);
}

#[gpui::test]
fn each_focus_transition_gets_its_own_event_id(cx: &mut TestAppContext) {
    let (host, parent, a) = build_focusable_pair();
    let b = children_of(&host, parent)[1];
    let engine = wiring::engine_for(&host);
    engine.eval::<()>("globalThis.seen = [];").unwrap();
    for node in [a, b] {
        for event in ["focus", "blur"] {
            engine
                .eval::<()>(&format!(
                    r"
                    __inca_test_listen__({node}, '{event}', (event) => {{
                        globalThis.seen.push([event.type, event.eventId]);
                    }});
                    "
                ))
                .unwrap();
        }
    }
    let window = wiring::mount_active(cx, &host, &engine, parent);

    for targets in [vec![a, b], vec![a]] {
        cx.update_window(window.into(), |_root, window, cx| {
            for target in targets {
                wiring::request_focus(&host, target);
            }
            window.draw(cx).clear(cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    let seen: Vec<(String, u64)> = serde_json::from_str(
        &engine
            .eval::<String>("JSON.stringify(globalThis.seen)")
            .unwrap(),
    )
    .unwrap();
    let names: Vec<&str> = seen.iter().map(|entry| entry.0.as_str()).collect();
    assert_eq!(names, ["focus", "blur", "focus", "blur", "focus"]);
    let ids: Vec<u64> = seen.iter().map(|entry| entry.1).collect();
    assert!(
        ids[0] >= 1 && ids.windows(2).all(|pair| pair[1] > pair[0]),
        "{ids:?}"
    );
}

/// Each focus change fires `blur`, `focusout`, `focus`, `focusin` in that
/// order. `relatedTarget` is the node on the other side of the change.
/// `focusin` and `focusout` reach the parent at phase 3, `focus` and `blur`
/// stay on the node.
#[gpui::test]
fn focus_changes_fire_four_events_with_related_targets(cx: &mut TestAppContext) {
    enum Step {
        Focus(usize),
        Blur(usize),
        RemoveTabindex(usize),
    }
    let (host, parent, a) = build_focusable_pair();
    let b = children_of(&host, parent)[1];
    let engine = wiring::engine_for(&host);
    engine.eval::<()>("globalThis.seen = [];").unwrap();
    for (node, events) in [
        (a, &["focus", "blur", "focusin", "focusout"][..]),
        (b, &["focus", "blur", "focusin", "focusout"][..]),
        (parent, &["focus", "blur", "focusin", "focusout"][..]),
    ] {
        for event in events {
            engine
                .eval::<()>(&format!(
                    r"
                    __inca_test_listen__({node}, '{event}', (e) => {{
                        const {{ type, target, relatedTarget }} = e;
                        const {{ eventPhase, bubbles }} = e;
                        globalThis.seen.push(
                            `${{type}}:${{target}}:${{relatedTarget}}:${{eventPhase}}:${{bubbles}}`
                        );
                    }});
                    "
                ))
                .unwrap();
        }
    }
    let window = wiring::mount_active(cx, &host, &engine, parent);

    let nodes = [a, b];
    let steps = [
        (
            Step::Focus(0),
            format!("focus:{a}:null:2:false focusin:{a}:null:2:true focusin:{a}:null:3:true"),
        ),
        (
            Step::Focus(1),
            format!(
                concat!(
                    "blur:{a}:{b}:2:false focusout:{a}:{b}:2:true focusout:{a}:{b}:3:true ",
                    "focus:{b}:{a}:2:false focusin:{b}:{a}:2:true focusin:{b}:{a}:3:true"
                ),
                a = a,
                b = b
            ),
        ),
        (
            Step::Blur(1),
            format!("blur:{b}:null:2:false focusout:{b}:null:2:true focusout:{b}:null:3:true"),
        ),
        (
            Step::Focus(1),
            format!("focus:{b}:null:2:false focusin:{b}:null:2:true focusin:{b}:null:3:true"),
        ),
        (
            Step::RemoveTabindex(1),
            format!("blur:{b}:null:2:false focusout:{b}:null:2:true focusout:{b}:null:3:true"),
        ),
    ];
    let mut mismatches = Vec::new();
    for (step, want) in steps {
        engine.eval::<()>("globalThis.seen = [];").unwrap();
        cx.update_window(window.into(), |_root, window, cx| {
            match step {
                Step::Focus(i) => wiring::request_focus(&host, nodes[i]),
                Step::Blur(i) => host
                    .document
                    .with_mut(DocumentState::request_blur, nodes[i]),
                Step::RemoveTabindex(i) => host.document.with_mut(
                    |document, node| {
                        document.remove_attribute(node, "tabindex").unwrap();
                    },
                    nodes[i],
                ),
            }
            window.draw(cx).clear(cx);
        })
        .unwrap();
        cx.run_until_parked();
        let seen = engine.eval::<String>("seen.join(' ')").unwrap();
        if seen != want {
            mismatches.push(format!("want {want}\n got {seen}"));
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

/// `setStyle` on an ancestor re-checks the focused node.
#[gpui::test]
fn an_ancestor_becoming_display_none_blurs_the_focused_node(cx: &mut TestAppContext) {
    let (host, parent, a) = build_focusable_pair();
    let engine = wiring::engine_for(&host);
    engine.eval::<()>("globalThis.seen = [];").unwrap();
    for event in ["blur", "focusout"] {
        engine
            .eval::<()>(&format!(
                r"
                __inca_test_listen__({a}, '{event}', (e) => {{
                    globalThis.seen.push(`${{e.type}}:${{e.relatedTarget}}`);
                }});
                "
            ))
            .unwrap();
    }
    let window = wiring::mount_active(cx, &host, &engine, parent);
    cx.update_window(window.into(), |_, window, cx| {
        wiring::request_focus(&host, a);
        window.draw(cx).clear(cx);
    })
    .unwrap();

    engine
        .eval::<()>(&format!(
            "seen = []; __inca_native__.setStyle({parent}, 'display', 'none');"
        ))
        .unwrap();
    cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    cx.run_until_parked();

    assert_eq!(
        engine.eval::<String>("seen.join(' ')").unwrap(),
        "blur:null focusout:null"
    );
    assert!(host.cells.focus_handle(a).is_none());
}

#[gpui::test]
fn a_node_that_was_never_attached_cannot_take_focus(cx: &mut TestAppContext) {
    let (host, parent, _) = wiring::focusable_tree(0, false);
    let body = wiring::body_of(&host.cells);
    let engine = wiring::engine_for(&host);
    let window = wiring::mount_active(cx, &host, &engine, parent);
    engine
        .eval::<()>(
            "const n = __inca_native__; globalThis.x = n.createNode('div')[0].__node_id;\
             n.setAttribute(x, 'tabindex', '0'); n.focusNode(x);",
        )
        .unwrap();
    cx.update_window(window.into(), |_root, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    cx.run_until_parked();

    assert_eq!(
        engine
            .eval::<Option<NodeId>>(
                "__inca_native__.activeElement(__inca_native__.documentNodeId())"
            )
            .unwrap(),
        Some(body)
    );
}

#[gpui::test]
fn a_node_focused_before_its_first_insert_takes_focus_when_inserted(cx: &mut TestAppContext) {
    let (host, parent, _) = wiring::focusable_tree(0, false);
    let engine = wiring::engine_for(&host);
    let window = wiring::mount_active(cx, &host, &engine, parent);
    let node = engine
        .eval::<NodeId>(
            "const n = __inca_native__; const x = n.createNode('div')[0].__node_id;\
             n.setAttribute(x, 'tabindex', '0'); n.focusNode(x);\
             n.appendChild(n.bodyElement(n.documentNodeId()), x); x;",
        )
        .unwrap();
    cx.update_window(window.into(), |_root, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    cx.run_until_parked();

    assert_eq!(
        engine
            .eval::<Option<NodeId>>(
                "__inca_native__.activeElement(__inca_native__.documentNodeId())"
            )
            .unwrap(),
        Some(node)
    );
}

/// `focus()` on a node that takes no focus fires no `focus` and no `blur`.
#[gpui::test]
fn focusing_a_node_that_takes_no_focus_reaches_no_listener(cx: &mut TestAppContext) {
    let (host, parent, _) = build_focusable_pair();
    let plain = wiring::create(&host.cells, "div");
    wiring::append(&host.cells, parent, plain);
    let engine = wiring::engine_for(&host);
    install_focus_recorder(&engine, &host, parent);
    let window = wiring::mount_active(cx, &host, &engine, parent);

    engine
        .eval::<()>(&format!("__inca_native__.nodeHandle({plain})[0].focus();"))
        .unwrap();
    cx.update_window(window.into(), |_root, window, cx| {
        window.draw(cx).clear(cx);
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(engine.eval::<String>("JSON.stringify(seen)").unwrap(), "[]");
}

#[gpui::test]
fn a_tab_right_after_a_class_write_reaches_the_control_it_shows(cx: &mut TestAppContext) {
    let s = js_scene(cx);
    s.dispatcher
        .engine
        .eval::<()>(&format!(
            r"
            const style = __inca_native__.createNode('style')[0].__node_id;
            const css = __inca_native__.createNode('#text')[0].__node_id;
            __inca_native__.setCharacterData(css, '.h {{ display: none }}');
            __inca_native__.appendChild(style, css);
            __inca_native__.appendChild({parent}, style);
            __inca_native__.setAttribute({second}, 'class', 'h');
            ",
            parent = s.parent,
            second = s.second,
        ))
        .unwrap();
    s.in_window(cx, |_, window, cx| window.draw(cx).clear(cx));
    s.focus(cx, s.first);

    s.dispatcher
        .engine
        .eval::<()>(&format!(
            "__inca_native__.setAttribute({}, 'class', '');",
            s.second
        ))
        .unwrap();
    s.key(cx, "tab", false, false);

    assert_eq!(s.focused(cx), Some(s.second));
}

#[gpui::test]
fn a_tab_right_after_space_on_a_checkbox_reaches_the_control_it_shows(cx: &mut TestAppContext) {
    let s = js_scene(cx);
    let checkbox = s
        .dispatcher
        .engine
        .eval::<NodeId>(&format!(
            r"
            const style = __inca_native__.createNode('style')[0].__node_id;
            const css = __inca_native__.createNode('#text')[0].__node_id;
            __inca_native__.setCharacterData(
                css,
                '.h {{ display: none }} input:checked ~ .h {{ display: block }}'
            );
            __inca_native__.appendChild(style, css);
            __inca_native__.appendChild({parent}, style);
            const box = __inca_native__.createNode('input')[0].__node_id;
            __inca_native__.setAttribute(box, 'type', 'checkbox');
            __inca_native__.insertBefore({parent}, box, {second});
            __inca_native__.setAttribute({second}, 'class', 'h');
            box;
            ",
            parent = s.parent,
            second = s.second,
        ))
        .unwrap();
    s.in_window(cx, |_, window, cx| window.draw(cx).clear(cx));
    s.focus(cx, checkbox);

    s.key(cx, "space", false, false);
    s.key(cx, "space", true, false);
    s.key(cx, "tab", false, false);

    assert_eq!(s.focused(cx), Some(s.second));
}
