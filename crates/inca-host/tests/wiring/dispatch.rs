// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The dispatch of an event into the engine and the jobs it leaves.

#![allow(clippy::unwrap_used, unused_imports)]

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AppContext as _, TestAppContext};
use inca_document::{EventPayload, EventTargetId};
use inca_test_macros::gpui_cases;
use rstest::rstest;

use super::support::*;
use inca_document::{EVENTS, MousePayload, PointerSource};
use inca_gpui::{EventSink, TextControlLayout};
use inca_node::NodeId;

#[gpui::test]
fn a_stale_callback_id_is_skipped_rather_than_reported(cx: &mut TestAppContext) {
    let (dispatcher, cells, reported) = dispatcher_with_engine();
    let node_id = cells.document.borrow_mut().create_node("div").unwrap();
    dispatcher
        .engine
        .eval::<()>(&format!(
            "__inca_native__.addEventListener({node_id}, 'click', () => {{}});"
        ))
        .unwrap();
    dispatcher
        .engine
        .with(|ctx| inca_jsenv::callbacks::release(&ctx, &[1]))
        .unwrap();

    // The listener has no function stored under its id.
    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        dispatcher.fire(node_id, "click", &EventPayload::None, window, cx);
    });

    assert!(
        reported.borrow().is_empty(),
        "a registration outliving its function is not a fault to report"
    );
}

#[gpui::test]
fn drain_jobs_and_refresh_runs_what_a_microtask_only_scheduled(cx: &mut TestAppContext) {
    let (dispatcher, _host, _reported) = dispatcher_with_engine();
    dispatcher
        .engine
        .eval::<()>("globalThis.ran = false; Promise.resolve().then(() => globalThis.ran = true);")
        .unwrap();
    assert!(
        !dispatcher.engine.eval::<bool>("globalThis.ran;").unwrap(),
        "the microtask must still be pending before the drain"
    );

    let cx = cx.add_empty_window();
    cx.update(|window, cx| dispatcher.drain_jobs_and_refresh(window, cx));

    assert!(dispatcher.engine.eval::<bool>("globalThis.ran;").unwrap());
}

#[gpui::test]
fn a_pending_job_waits_when_no_listener_ran(cx: &mut TestAppContext) {
    let (dispatcher, cells, _reported) = dispatcher_with_engine();
    let node_id = cells.document.borrow_mut().create_node("div").unwrap();
    dispatcher
        .engine
        .eval::<()>("globalThis.ran = false; Promise.resolve().then(() => globalThis.ran = true);")
        .unwrap();

    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        dispatcher.fire(node_id, "click", &EventPayload::None, window, cx);
    });

    assert!(
        !dispatcher.engine.eval::<bool>("globalThis.ran;").unwrap(),
        "an event nobody hears neither enters the engine nor drains it"
    );
}

#[gpui::test]
fn a_throwing_callback_is_reported(cx: &mut TestAppContext) {
    let (dispatcher, cells, reported) = dispatcher_with_engine();
    let node_id = cells.document.borrow_mut().create_node("div").unwrap();
    listen(
        &dispatcher,
        node_id,
        "click",
        "() => { throw new Error('boom'); }",
    );

    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        dispatcher.fire(node_id, "click", &EventPayload::None, window, cx);
    });

    let reported = reported.borrow();
    assert_eq!(reported.len(), 1);
    assert_eq!(reported[0].message(), "Error: boom");
    assert!(reported[0].stack().is_some());
}

#[gpui::test]
fn one_throwing_callback_does_not_stop_the_others(cx: &mut TestAppContext) {
    let (dispatcher, cells, reported) = dispatcher_with_engine();
    let node_id = cells.document.borrow_mut().create_node("div").unwrap();
    dispatcher
        .engine
        .eval::<()>("globalThis.ran = false;")
        .unwrap();
    listen(
        &dispatcher,
        node_id,
        "click",
        "() => { throw new Error('boom'); }",
    );
    listen(
        &dispatcher,
        node_id,
        "click",
        "() => { globalThis.ran = true; }",
    );

    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        dispatcher.fire(node_id, "click", &EventPayload::None, window, cx);
    });

    assert_eq!(reported.borrow().len(), 1);
    assert!(dispatcher.engine.eval::<bool>("globalThis.ran;").unwrap());
}

#[gpui::test]
fn listener_errors_of_a_dispatch_in_a_job_are_reported_when_the_jobs_drain(
    cx: &mut TestAppContext,
) {
    let (dispatcher, cells, reported) = dispatcher_with_engine();
    let node = cells.document.borrow_mut().create_node("div").unwrap();
    listen(
        &dispatcher,
        node,
        "ping",
        "() => { throw new Error('boom'); }",
    );
    dispatcher
        .engine
        .eval::<()>(&format!(
            r"
                Promise.resolve().then(() =>
                    __inca_native__.dispatchEvent({node}, new Event('ping'))
                );
                "
        ))
        .unwrap();
    let cx = cx.add_empty_window();

    cx.update(|window, cx| dispatcher.drain_jobs_and_refresh(window, cx));

    assert_eq!(reported.borrow().len(), 1);
    assert_eq!(reported.borrow()[0].message(), "Error: boom");
}

#[gpui::test]
fn drain_jobs_and_refresh_shows_js_the_focus_the_window_applied(cx: &mut TestAppContext) {
    let (dispatcher, cells, _reported) = dispatcher_with_engine();
    let node = cells.document.borrow_mut().create_node("div").unwrap();
    let root = body(&cells.document.borrow());
    cells
        .document
        .borrow_mut()
        .append_child(&*cells.window.borrow(), root, node)
        .unwrap();
    cells
        .document
        .borrow_mut()
        .set_attribute(node, "tabindex", inca_node::AttributeValue::from("0"))
        .unwrap();
    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        let _ = apply_focus(&cells, window, cx);
        cells.focus_handle(node).unwrap().focus(window, cx);
    });
    dispatcher
        .engine
        .eval::<()>(
            r"
                var seen;
                Promise.resolve().then(() => {
                    seen = __inca_native__.activeElement(__inca_native__.documentNodeId());
                });
                ",
        )
        .unwrap();

    cx.update(|window, cx| dispatcher.drain_jobs_and_refresh(window, cx));

    assert_eq!(
        dispatcher.engine.eval::<u64>("seen").unwrap(),
        u64::from(node)
    );
}

/// Starts a turn of JS from one entry of the window, with a `read` that a listener or a callback
/// of that turn calls.
type Entry = fn(&crate::support::KeyScene, &mut gpui::Window, &mut gpui::App);

#[gpui_cases]
#[gpui::test]
#[case::pointer(
    "__inca_test_listen__(s.parent, 'mousedown', read);",
    |s, window, cx| {
        use inca_gpui::EventSink as _;
        let payload = crate::support::mouse_at(1.0, 1.0);
        s.dispatcher.dispatcher().pointer_input("mousedown", s.plain, &payload, window, cx);
    }
)]
#[case::key(
    "__inca_test_listen__(s.parent, 'keydown', read);",
    |s, window, cx| {
        use inca_gpui::EventSink as _;
        let keystroke = gpui::Keystroke::parse_with_os("a", cx.platform_info().os).unwrap();
        let payload = inca_document::EventPayload::Key(inca_document::KeyPayload {
            key: "a".into(),
            printed: "a".into(),
            repeat: false,
            modifiers: inca_document::Modifiers::none(),
            is_composing: false,
        });
        s.dispatcher.dispatcher().key_input(&keystroke, false, &payload, window, cx);
    }
)]
#[case::frame(
    "requestAnimationFrame(read);",
    |s, window, cx| s.dispatcher.dispatcher().run_frame_callbacks(window, cx)
)]
#[case::activation(
    "__inca_test_listen__(s.second, 'focus', read);",
    |s, window, cx| s.dispatcher.dispatcher().window_activated(true, window, cx)
)]
fn a_turn_sees_the_focus_the_window_moved_to_since_the_last_frame(
    cx: &mut TestAppContext,
    install: &str,
    entry: Entry,
) {
    let s = crate::support::js_scene(cx);
    s.focus(cx, s.first);
    s.dispatcher
        .engine
        .eval::<()>(&format!(
            r"
            const s = {{ parent: {}, second: {} }};
            globalThis.seen = undefined;
            const read = () => {{
                globalThis.seen = __inca_native__.activeElement(__inca_native__.documentNodeId());
            }};
            {install}
            ",
            s.parent, s.second
        ))
        .unwrap();

    s.in_window(cx, |s, window, cx| {
        // Focus moved outside the document, as a click does.
        s.cells.focus_handle(s.second).unwrap().focus(window, cx);
        entry(s, window, cx);
    });

    assert_eq!(
        s.dispatcher.engine.eval::<Option<NodeId>>("seen").unwrap(),
        Some(s.second)
    );
}

/// `html`, `body` and the document of a rig whose `body` is `body_size` square, with `html_style`
/// run on `html`. A capture listener of the document logs `type:target` of each pointer event.
fn pointer_page(
    cx: &mut TestAppContext,
    html_style: &str,
    body_size: u32,
) -> ([NodeId; 3], Rc<inca_jsenv::Engine>, gpui::VisualTestContext) {
    let host = Rig::default();
    let engine = engine_for(&host);
    let ids: Vec<NodeId> = engine
        .eval(&format!(
            r"
            const n = __inca_native__;
            const doc = n.documentNodeId();
            const html = n.linkedNode(doc, 'first', true);
            const body = n.bodyElement(doc);
            {html_style}
            n.setStyle(body, 'width', {body_size});
            n.setStyle(body, 'height', {body_size});
            globalThis.log = [];
            const types = [
                'pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click',
                'pointerover', 'mouseover', 'pointerout', 'mouseout',
            ];
            for (const type of types) {{
                __inca_test_listen__(doc, type, (e) => {{
                    log.push(type + ':' + e.target);
                }}, true, false);
            }}
            [html, body, doc];
            "
        ))
        .unwrap();
    let cx = crate::support::pointer::mount_clickable(cx, &host, &engine, ids[0]);
    ([ids[0], ids[1], ids[2]], engine, cx)
}

/// The entries of the log of [`pointer_page`] whose type is one of `types`.
fn logged(engine: &inca_jsenv::Engine, types: &[&str]) -> Vec<String> {
    let log: Vec<String> = engine.eval("log").unwrap();
    log.into_iter()
        .filter(|entry| types.iter().any(|t| entry.starts_with(&format!("{t}:"))))
        .collect()
}

const PRESS: &[&str] = &["pointerdown", "mousedown", "pointerup", "mouseup", "click"];

#[gpui_cases]
#[gpui::test]
#[case::outside_body(150.0, 0)]
#[case::inside_body_off_its_child(50.0, 1)]
fn a_click_where_no_child_is_hit_targets_the_box_around_it(
    cx: &mut TestAppContext,
    at: f32,
    target: usize,
) {
    let (ids, engine, mut cx) = pointer_page(cx, "", 100);
    engine
        .eval::<()>(
            r"
            const child = __inca_native__.createNode('div')[0].__node_id;
            __inca_native__.setStyle(child, 'width', 10);
            __inca_native__.setStyle(child, 'height', 10);
            __inca_native__.appendChild(__inca_native__.bodyElement(doc), child);
            ",
        )
        .unwrap();
    cx.run_until_parked();

    cx.simulate_click(
        gpui::point(gpui::px(at), gpui::px(at)),
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();

    let want: Vec<String> = PRESS
        .iter()
        .map(|t| format!("{t}:{}", ids[target]))
        .collect();
    assert_eq!(logged(&engine, PRESS), want);
}

#[gpui::test]
fn a_press_below_an_auto_height_html_targets_html(cx: &mut TestAppContext) {
    let (ids, engine, mut cx) = pointer_page(cx, "n.setStyle(html, 'height', 'auto');", 100);

    cx.simulate_click(
        gpui::point(gpui::px(50.0), gpui::px(300.0)),
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();

    let want: Vec<String> = PRESS.iter().map(|t| format!("{t}:{}", ids[0])).collect();
    assert_eq!(logged(&engine, PRESS), want);
}

#[gpui::test]
fn a_press_with_an_empty_body_reaches_only_html(cx: &mut TestAppContext) {
    let (ids, engine, mut cx) = pointer_page(cx, "n.setStyle(html, 'height', 'auto');", 0);

    cx.simulate_click(
        gpui::point(gpui::px(50.0), gpui::px(50.0)),
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();

    let html = ids[0];
    assert_eq!(
        logged(&engine, &["pointerdown", "pointerover", "pointerout"]),
        [format!("pointerover:{html}"), format!("pointerdown:{html}")]
    );
}

#[gpui::test]
fn a_listener_with_a_signal_stops_hearing_events_after_the_abort(cx: &mut TestAppContext) {
    let (dispatcher, cells, _reported) = dispatcher_with_engine();
    let node = cells.document.borrow_mut().create_node("div").unwrap();
    dispatcher
        .engine
        .eval::<()>(&format!(
            r"
            globalThis.count = 0;
            globalThis.controller = new AbortController();
            const listener = () => {{
                count += 1;
            }};
            __inca_native__.addEventListener(
                {node}, 'click', listener, false, false, controller.signal
            );
            "
        ))
        .unwrap();
    let cx = cx.add_empty_window();
    let fire = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            dispatcher.fire(node, "click", &EventPayload::None, window, cx);
        });
    };

    fire(cx);
    dispatcher.engine.eval::<()>("controller.abort();").unwrap();
    fire(cx);

    assert_eq!(dispatcher.engine.eval::<u32>("count;").unwrap(), 1);
}

#[gpui::test]
fn target_and_current_target_read_the_id_attributes_of_their_nodes(cx: &mut TestAppContext) {
    let (dispatcher, cells, _reported) = dispatcher_with_engine();
    let [_, parent, child] = tree_of_three(&cells);
    dispatcher
        .engine
        .eval::<()>(&format!(
            r"
            const n = __inca_native__;
            globalThis.__inca_targets__ = (ids) => ids.map((id) => n.nodeHandle(id)[0]);
            n.setAttribute({child}, 'id', 'leaf');
            n.setAttribute({parent}, 'id', 'branch');
            globalThis.read = [];
            "
        ))
        .unwrap();
    listen(
        &dispatcher,
        parent,
        "click",
        "(e) => read.push(e.target.id + '>' + e.currentTarget.id)",
    );
    let cx = cx.add_empty_window();

    cx.update(|window, cx| {
        dispatcher.fire(child, "click", &EventPayload::None, window, cx);
    });

    assert_eq!(
        dispatcher.engine.eval::<String>("read.join();").unwrap(),
        "leaf>branch"
    );
}

#[gpui::test]
fn the_focus_events_of_an_activation_carry_no_related_target(cx: &mut TestAppContext) {
    let s = crate::support::js_scene(cx);
    s.focus(cx, s.first);
    s.dispatcher
        .engine
        .eval::<()>("globalThis.seen = [];")
        .unwrap();
    for event in ["focusout", "focusin"] {
        listen(
            &s.dispatcher,
            s.first,
            event,
            "(e) => seen.push(e.type + ':' + e.relatedTarget)",
        );
    }

    s.in_window(cx, |s, window, cx| {
        s.dispatcher
            .dispatcher()
            .window_activated(false, window, cx);
        s.dispatcher.dispatcher().window_activated(true, window, cx);
    });

    assert_eq!(
        s.dispatcher
            .engine
            .eval::<String>("seen.join(' ');")
            .unwrap(),
        "focusout:null focusin:null"
    );
}
