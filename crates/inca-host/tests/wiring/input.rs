// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What JS sees of the editing of an input.

#![allow(clippy::unwrap_used, unused_imports)]

use std::rc::Rc;

use gpui::{AppContext as _, TestAppContext};
use inca_document::{EventPayload, EventTargetId};
use inca_test_macros::gpui_cases;
use rstest::rstest;

use super::support::*;
use crate::support::Rig;
use inca_document::{EVENTS, MousePayload, PointerSource};
use inca_gpui::{EventSink, TextControlLayout};
use inca_node::NodeId;

#[test]
fn a_freed_input_drops_its_state() {
    let rig = Rig::default();
    let engine = rig.engine();
    let cells = Rc::clone(&rig.cells);
    let dispatcher = rig.dispatcher(&engine, inca_jsenv::stderr_reporter());
    engine
        .eval::<()>(
            r"
                const n = __inca_native__;
                const node = n.createNode('input')[0].__node_id;
                n.appendChild(n.bodyElement(n.documentNodeId()), node);
                n.nodeHandle(node)[0].value = 'a';
                globalThis.node = node;
                ",
        )
        .unwrap();
    let node: inca_node::NodeId = engine.eval("globalThis.node").unwrap();
    let drawn = TextControlLayout {
        line_height: 12.0,
        ..TextControlLayout::default()
    };
    dispatcher
        .dispatcher()
        .record_text_control(node, drawn.clone());
    assert_eq!(dispatcher.dispatcher().text_control_layout(node), drawn);
    engine
        .eval::<()>("__inca_native__.destroyNode(globalThis.node)")
        .unwrap();
    assert!(
        cells
            .document
            .with(|d, node| d.text_control(node).is_none(), node)
    );
    assert_eq!(
        dispatcher.dispatcher().text_control_layout(node),
        TextControlLayout::default()
    );
}

#[test]
fn click_on_a_disabled_input_runs_nothing() {
    let (dispatcher, cells, _reported) = dispatcher_with_engine();
    let input = create(&cells, "input");
    cells.document.with_mut(
        |document, input| document.set_attribute(input, "disabled", true).unwrap(),
        input,
    );
    listen(&dispatcher, input, "click", "() => out.push('click')");
    let got = eval_json(
        &dispatcher,
        &format!("(__inca_native__.click({input}), out)"),
    );
    assert_eq!(got, serde_json::json!([]));
}

#[gpui::test]
fn typing_fires_beforeinput_then_input(cx: &mut TestAppContext) {
    let s = js_input_scene(cx, "");
    record(&s, s.input, &["keydown", "beforeinput", "input"]);
    s.focus(cx, s.input);
    s.key(cx, "x");
    assert_eq!(
        log(&s),
        [
            keydown(false, ""),
            row(
                "beforeinput",
                Some("insertText"),
                Some("x"),
                Some(false),
                true,
                ""
            ),
            row(
                "input",
                Some("insertText"),
                Some("x"),
                Some(false),
                false,
                "x"
            ),
        ]
    );
}

#[gpui::test]
fn enter_after_a_beforeinput_that_destroys_the_input_leaves_no_state(cx: &mut TestAppContext) {
    let s = js_input_scene(cx, "ab");
    record(&s, s.input, &["change"]);
    s.focus(cx, s.input);
    s.key(cx, "x");
    listen(
        &s.dispatcher,
        s.input,
        "beforeinput",
        &format!("() => __inca_native__.destroyNode({})", s.input),
    );
    s.key(cx, "enter");
    assert_eq!(types(&s), Vec::<String>::new());
    assert!(
        s.cells
            .document
            .with(|d, input| d.text_control(input).is_none(), s.input)
    );
}

#[gpui::test]
fn a_composition_fires_start_update_and_input_pairs(cx: &mut TestAppContext) {
    let s = js_input_scene(cx, "ab");
    record(
        &s,
        s.input,
        &[
            "compositionstart",
            "compositionupdate",
            "beforeinput",
            "input",
        ],
    );
    s.request(cx, mark("k"));
    s.request(cx, mark("か"));
    let composition =
        |kind, data, cancelable, value| row(kind, None, Some(data), None, cancelable, value);
    let edit = |kind, data, cancelable, value| {
        row(
            kind,
            Some("insertCompositionText"),
            Some(data),
            Some(true),
            cancelable,
            value,
        )
    };
    assert_eq!(
        log(&s),
        [
            composition("compositionstart", "", true, "ab"),
            composition("compositionupdate", "k", false, "ab"),
            edit("beforeinput", "k", false, "ab"),
            edit("input", "k", false, "abk"),
            composition("compositionupdate", "か", false, "abk"),
            edit("beforeinput", "か", false, "abk"),
            edit("input", "か", false, "abか"),
        ]
    );
}

#[gpui::test]
fn a_composition_beforeinput_cannot_be_canceled(cx: &mut TestAppContext) {
    let s = js_input_scene(cx, "ab");
    cancel_beforeinput(&s);
    s.request(cx, mark("k"));
    assert_eq!(s.state().value(), "abk");
}

#[gpui::test]
fn a_script_that_disables_a_composing_input_ends_the_composition(cx: &mut TestAppContext) {
    let s = js_input_scene(cx, "ab");
    record(&s, s.input, &["compositionend", "blur"]);
    s.focus(cx, s.input);
    s.request(cx, mark("k"));
    eval_input(&s, "__inca_native__.setAttribute(INPUT, 'disabled', true);");
    s.draw(cx);
    cx.run_until_parked();
    assert_eq!(types(&s), ["compositionend", "blur"]);
    assert_eq!(edited_text(&s), ("abk".to_owned(), None));
}

#[gpui_cases]
#[gpui::test]
#[case::focus_in_a_frame("focus", None, None)]
#[case::key_edit("beforeinput", Some("x"), None)]
#[case::composition("beforeinput", None, Some("k"))]
fn a_listener_writes_the_value_during_a_focus_or_an_edit(
    cx: &mut TestAppContext,
    event: &str,
    key: Option<&str>,
    composed: Option<&str>,
) {
    let s = js_input_scene(cx, "ab");
    if key.is_some() {
        s.focus(cx, s.input);
    }
    let write = format!(
        "() => __inca_native__.nodeHandle({})[0].value = 's'",
        s.input
    );
    listen(&s.dispatcher, s.input, event, &write);
    match (key, composed) {
        (Some(key), _) => _ = s.key(cx, key),
        (_, Some(text)) => s.request(cx, mark(text)),
        _ => s.focus(cx, s.input),
    }
    assert_eq!(s.state().value(), "s");
}

#[gpui::test]
fn set_selection_range_fires_selectionchange_then_select(cx: &mut TestAppContext) {
    let s = js_input_scene(cx, "abc");
    record(&s, s.input, &["selectionchange", "select"]);
    eval_input(
        &s,
        "__inca_native__.nodeHandle(INPUT)[0].setSelectionRange(1, 2);",
    );
    s.draw(cx);
    cx.run_until_parked();
    assert_eq!(types(&s), ["selectionchange", "select"]);
}

#[gpui::test]
fn set_selection_range_to_the_same_range_fires_nothing(cx: &mut TestAppContext) {
    let s = js_input_scene(cx, "abc");
    eval_input(
        &s,
        "__inca_native__.nodeHandle(INPUT)[0].setSelectionRange(1, 2);",
    );
    s.draw(cx);
    cx.run_until_parked();
    record(&s, s.input, &["selectionchange", "select"]);
    eval_input(
        &s,
        "__inca_native__.nodeHandle(INPUT)[0].setSelectionRange(1, 2);",
    );
    s.draw(cx);
    cx.run_until_parked();
    assert_eq!(types(&s), Vec::<String>::new());
}

#[gpui::test]
fn set_selection_range_in_a_timer_fires_with_no_other_input(cx: &mut TestAppContext) {
    let s = js_timed_input_scene(cx, "abc");
    record(&s, s.input, &["selectionchange", "select"]);
    eval_input(
        &s,
        "setTimeout(() => __inca_native__.nodeHandle(INPUT)[0].setSelectionRange(1, 2), 10);",
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(10));
    cx.run_until_parked();
    assert_eq!(types(&s), ["selectionchange", "select"]);
}

#[gpui::test]
fn set_range_text_fires_no_beforeinput_and_no_input(cx: &mut TestAppContext) {
    let s = js_input_scene(cx, "abc");
    record(&s, s.input, &["beforeinput", "input"]);
    eval_input(
        &s,
        "__inca_native__.nodeHandle(INPUT)[0].setRangeText('x');",
    );
    s.draw(cx);
    assert_eq!(
        (types(&s), s.state().value().to_owned()),
        (Vec::<String>::new(), "abcx".to_owned())
    );
}

#[gpui::test]
fn an_undo_that_a_listener_voids_leaves_the_steps_of_other_inputs(cx: &mut TestAppContext) {
    let s = js_input_scene(cx, "");
    let other = create(&s.cells, "input");
    append(&s.cells, s.parent, other);
    s.cells.document.with_mut(
        |h, other| {
            h.set_style_prop(other, "width", 100.0).unwrap();
            h.set_style_prop(other, "text_size", 10.0).unwrap();
        },
        other,
    );
    s.focus(cx, other);
    s.key(cx, "o");
    s.focus(cx, s.input);
    s.key(cx, "a");
    record(&s, s.input, &["beforeinput", "input"]);
    let rewrite = format!(
        r"
        (e) => {{
            if (e.inputType === 'historyUndo') {{
                const input = __inca_native__.nodeHandle({})[0];
                input.setRangeText(input.value, 0, input.value.length);
            }}
        }}
        ",
        s.input
    );
    listen(&s.dispatcher, s.input, "beforeinput", &rewrite);
    s.key(cx, "secondary-z");
    assert_eq!(
        (types(&s), s.state().value().to_owned()),
        (vec!["beforeinput".to_owned()], "a".to_owned())
    );
    s.key(cx, "secondary-z");
    let other_value = s.cells.document.with(
        |document, other| document.text_control(other).unwrap().value().to_owned(),
        other,
    );
    assert_eq!(other_value, "");
}
