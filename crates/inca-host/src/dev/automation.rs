// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The automation requests of the development protocol: `click`, `type`, `select`,
//! `snapshot` and `waitIdle`.

use gpui::{
    AnyWindowHandle, App, InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, WindowHandle,
};
use inca_node::NodeId;
#[cfg(any(test, feature = "automation"))]
use serde::Deserialize;
#[cfg(any(test, feature = "automation"))]
use serde_json::Value;

use super::ErrorCode;
#[cfg(any(test, feature = "automation"))]
use super::serve::{Serve, reply};
#[cfg(any(test, feature = "automation"))]
use super::wire::Automation;
#[cfg(any(test, feature = "automation"))]
use super::{selecting, typing};
use crate::app::{Failure, HostedApp};
#[cfg(any(test, feature = "automation"))]
use crate::snapshot::{Node, snapshot};
use crate::snapshot::{drawn_box, nearest_bounds};

const NO_WINDOW: &str = "no window is open";

#[cfg(any(test, feature = "automation"))]
impl Serve {
    /// Runs an automation request and answers it.
    pub(super) fn automate(
        &mut self,
        cx: &mut App,
        id: Option<&Value>,
        request: Automation,
        params: Option<Value>,
    ) {
        let outcome = match self.window {
            None => Err(Failure::Message(
                ErrorCode::Unavailable,
                NO_WINDOW.to_owned(),
            )),
            Some(window) => match request {
                Automation::Click => click(window, cx, params),
                Automation::Snapshot => snapshot_of(window, cx)
                    .map(|root| serde_json::to_value(root).expect("a snapshot serializes")),
                Automation::WaitIdle => settle(window, cx).map(|()| Value::Null),
                Automation::Type => typing::type_steps(window, cx, params).map(|()| Value::Null),
                Automation::Select => selecting::select(window, cx, params).map(|()| Value::Null),
            },
        };
        match outcome {
            Ok(value) => reply(id, Ok(value), &self.writer),
            Err(failure) => reply(id, Err(&failure), &self.writer),
        }
    }
}

/// The failure of a window update on a closed window. The update's error says nothing more, so
/// it is dropped.
pub(crate) fn closed(_: impl std::fmt::Display) -> Failure {
    Failure::Message(ErrorCode::Unavailable, NO_WINDOW.to_owned())
}

/// Runs the queued jobs and the frame callbacks requested so far, then draws a frame of the
/// current tree, the one hit tests and snapshots read.
pub(crate) fn settle(window: WindowHandle<HostedApp>, cx: &mut App) -> Result<(), Failure> {
    window
        .update(cx, |app, window, cx| {
            app.session.dispatcher.drain_jobs_and_refresh(window, cx);
            if app
                .session
                .host
                .js
                .with(|js, ()| js.frames.is_pending(), ())
            {
                app.session.dispatcher.run_frame_callbacks(window, cx);
            }
        })
        .map_err(closed)?;
    AnyWindowHandle::from(window)
        .update(cx, |_, window, cx| window.draw(cx).clear(cx))
        .map_err(closed)
}

/// The app's tree with the boxes of the last drawn frame. `None` when the document has no drawn
/// document element.
#[cfg(any(test, feature = "automation"))]
fn snapshot_of(window: WindowHandle<HostedApp>, cx: &mut App) -> Result<Option<Node>, Failure> {
    window
        .update(cx, |app, _, _| {
            app.session.cells.window.with_viewing(
                &app.session.cells.document,
                |window, document, ()| snapshot(document, &mut |id| drawn_box(window, id)),
                (),
            )
        })
        .map_err(closed)
}

/// The `params` of `click`.
#[cfg(any(test, feature = "automation"))]
#[derive(Deserialize)]
struct ClickParams {
    node: NodeId,
}

/// Reads the `params` of `click` and runs the click step.
#[cfg(any(test, feature = "automation"))]
fn click(
    window: WindowHandle<HostedApp>,
    cx: &mut App,
    params: Option<Value>,
) -> Result<Value, Failure> {
    let ClickParams { node } = serde_json::from_value(params.unwrap_or(Value::Null))
        .map_err(|err| invalid(format!("invalid params: {err}")))?;
    click_node(window, cx, node)?;
    Ok(Value::Null)
}

/// Moves the pointer to the center of a node's box, draws, then presses and releases the primary
/// button at that point.
pub(crate) fn click_node(
    window: WindowHandle<HostedApp>,
    cx: &mut App,
    node: NodeId,
) -> Result<(), Failure> {
    settle(window, cx)?;
    let position = window
        .update(cx, |app, _, _| {
            app.session.cells.window.with_viewing(
                &app.session.cells.document,
                |window, document, node| {
                    nearest_bounds(document, node, &mut |id| drawn_box(window, id))
                },
                node,
            )
        })
        .map_err(closed)?
        .ok_or_else(|| invalid(format!("no node {node} in the window")))?
        .center();
    let any = AnyWindowHandle::from(window);
    let moved = || {
        MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers: Modifiers::none(),
        }
        .to_platform_input()
    };
    any.update(cx, |_, window, cx| {
        window.dispatch_event(moved(), cx);
    })
    .map_err(closed)?;
    settle(window, cx)?;
    // The draw above can change which node the pointer is over. A second move reports that
    // change before the press.
    any.update(cx, |_, window, cx| {
        window.dispatch_event(moved(), cx);
        let pressed = MouseDownEvent {
            position,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        };
        window.dispatch_event(pressed.to_platform_input(), cx);
        let released = MouseUpEvent {
            position,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count: 1,
        };
        window.dispatch_event(released.to_platform_input(), cx);
    })
    .map_err(closed)
}

pub(super) fn invalid(message: String) -> Failure {
    Failure::Message(ErrorCode::InvalidParams, message)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::{TestAppContext, WindowHandle};
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;
    use serde_json::{Value, json};

    use crate::app::HostedApp;
    use crate::tests::automation::{CLICKED_AT_THE_CENTER, SCENE};
    use crate::tests::{
        NEVER_SETTLES, RECEIVES_DEV_EVENTS, ScratchDir, capture, eval_in_window, mounts_a_div,
        notify_with, request_with, serve_idle, serve_on_executor_clock, write_entry, written,
    };

    fn id_of(cx: &mut TestAppContext, window: WindowHandle<HostedApp>, name: &str) -> NodeId {
        eval_in_window(cx, window, &format!("String(globalThis.{name});"))
            .parse()
            .unwrap()
    }

    fn log_of(cx: &mut TestAppContext, window: WindowHandle<HostedApp>) -> String {
        eval_in_window(cx, window, "globalThis.log.join(',');")
    }

    fn null_result(id: u32) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "result": null })
    }

    fn failure(id: u32, code: i32, message: &str) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
    }

    #[gpui::test]
    fn click_sends_a_move_a_press_and_a_release_to_the_node(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let (window, sender) = serve_idle(cx, SCENE, "/test/entry.js", &capturing);
        let node = id_of(cx, window, "box");

        request_with(&sender, 1, "click", &json!({ "node": node }));
        cx.run_until_parked();

        assert_eq!(log_of(cx, window), CLICKED_AT_THE_CENTER);
    }

    #[gpui::test]
    fn click_on_a_text_node_lands_on_its_parent(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let source = format!(
            r"
            {SCENE}
            const label = n.createNode('#text')[0].__node_id;
            n.setCharacterData(label, 'hi');
            n.appendChild(box, label);
            globalThis.label = label;
            "
        );
        let (window, sender) = serve_idle(cx, &source, "/test/entry.js", &capturing);
        let node = id_of(cx, window, "label");
        let center = eval_in_window(
            cx,
            window,
            r"
            const [x, y, width, height] = __inca_native__.layoutOf(globalThis.label);
            (x + width / 2) + '/' + (y + height / 2);
            ",
        );

        request_with(&sender, 1, "click", &json!({ "node": node }));
        cx.run_until_parked();

        assert_eq!(
            log_of(cx, window),
            ["mouseover", "mousedown", "mouseup", "click"]
                .map(|kind| format!("{kind}@{center}"))
                .join(",")
        );
    }

    #[gpui::test]
    fn click_draws_between_the_move_and_the_press(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let source = r"
            const n = __inca_native__;
            const parent = n.createNode('div')[0].__node_id;
            n.setStyle(parent, 'width', 400);
            n.setStyle(parent, 'height', 200);
            n.setStyle(parent, 'margin_top', 10);
            n.setStyle(parent, 'margin_left', 10);
            n.appendChild(n.bodyElement(n.documentNodeId()), parent);
            const box = n.createNode('div')[0].__node_id;
            n.setStyle(box, 'width', 100);
            n.setStyle(box, 'height', 50);
            n.setStyle(box, 'margin_top', 20);
            n.setStyle(box, 'margin_bottom', 20);
            n.setStyle(box, 'margin_left', 40);
            n.setStyle(box, 'margin_right', 40);
            n.appendChild(parent, box);
            const names = { [box]: 'box', [parent]: 'parent' };
            globalThis.box = box;
            globalThis.log = [];
            __inca_test_add__(box, 'mouseover', () => {
                n.setStyle(box, 'display', 'none');
            });
            for (const type of ['mouseover', 'mousedown', 'mouseup', 'click']) {
                for (const node of [box, parent]) {
                    __inca_test_add__(node, type, (e) => {
                        globalThis.log.push(
                            e.type + '@' + names[e.currentTarget] + ':' + names[e.target]
                        );
                    });
                }
            }
        ";
        let (window, sender) = serve_idle(cx, source, "/test/entry.js", &capturing);
        let node = id_of(cx, window, "box");

        request_with(&sender, 1, "click", &json!({ "node": node }));
        cx.run_until_parked();

        assert_eq!(
            log_of(cx, window),
            [
                "mouseover@box:box",
                "mouseover@parent:box",
                "mouseover@parent:parent",
                "mousedown@parent:parent",
                "mouseup@parent:parent",
                "click@parent:parent",
            ]
            .join(",")
        );
    }

    #[gpui::test]
    fn click_reaches_a_node_added_since_the_last_draw(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let (window, sender) = serve_idle(cx, "", "/test/entry.js", &capturing);
        eval_in_window(
            cx,
            window,
            r"
            const n = __inca_native__;
            const box = n.createNode('div')[0].__node_id;
            n.setStyle(box, 'width', 100);
            n.setStyle(box, 'height', 50);
            n.appendChild(n.bodyElement(n.documentNodeId()), box);
            globalThis.box = box;
            globalThis.log = [];
            __inca_test_add__(box, 'click', () => {
                globalThis.log.push('click');
            });
            '';
            ",
        );
        let node = id_of(cx, window, "box");

        request_with(&sender, 1, "click", &json!({ "node": node }));
        cx.run_until_parked();

        assert_eq!(log_of(cx, window), "click");
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::unknown_id("999")]
    #[case::style_child("globalThis.sty")]
    #[case::removed_html(
        r"
        (() => {
            const n = __inca_native__;
            const html = n.linkedNode(n.documentNodeId(), 'first', true);
            n.removeChild(n.documentNodeId(), html);
            return html;
        })()
        "
    )]
    fn click_on_a_node_outside_the_snapshot_answers_invalid_params(
        cx: &mut TestAppContext,
        #[case] node: &str,
    ) {
        let (capturing, _) = capture();
        let (window, sender) = serve_idle(cx, SCENE, "/test/entry.js", &capturing);
        let node: NodeId = eval_in_window(cx, window, &format!("String({node});"))
            .parse()
            .unwrap();

        request_with(&sender, 1, "click", &json!({ "node": node }));
        cx.run_until_parked();

        assert_eq!(
            written(&capturing),
            [failure(1, -32602, &format!("no node {node} in the window"))]
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::no_params(Value::Null)]
    #[case::empty_object(json!({}))]
    #[case::string_id(json!({ "node": "3" }))]
    fn click_with_bad_params_answers_invalid_params(
        cx: &mut TestAppContext,
        #[case] params: Value,
    ) {
        let (capturing, _) = capture();
        let (_, sender) = serve_idle(cx, SCENE, "/test/entry.js", &capturing);

        request_with(&sender, 1, "click", &params);
        cx.run_until_parked();

        let sent = written(&capturing);
        assert_eq!(sent[0]["error"]["code"], -32602);
        assert!(
            sent[0]["error"]["message"]
                .as_str()
                .unwrap()
                .starts_with("invalid params:")
        );
    }

    #[gpui::test]
    fn an_automation_request_before_the_window_opens_answers_unavailable(cx: &mut TestAppContext) {
        let (capturing, writer) = capture();
        let sender = serve_on_executor_clock(cx, NEVER_SETTLES, "/test/entry.js", &writer);
        cx.run_until_parked();

        request_with(&sender, 1, "click", &json!({}));
        cx.run_until_parked();

        assert_eq!(
            written(&capturing),
            [failure(1, -32001, "no window is open")]
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::wait_idle("waitIdle")]
    #[case::snapshot("snapshot")]
    fn an_automation_request_after_the_window_closes_answers_unavailable(
        cx: &mut TestAppContext,
        #[case] method: &str,
    ) {
        let (capturing, _) = capture();
        let (window, sender) = serve_idle(cx, "", "/test/entry.js", &capturing);
        cx.update(|cx| {
            window
                .update(cx, |_, window, _| window.remove_window())
                .unwrap();
        });

        request_with(&sender, 1, method, &Value::Null);
        cx.run_until_parked();

        assert_eq!(
            written(&capturing),
            [failure(1, -32001, "no window is open")]
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::click("click", "{ node: globalThis.box }")]
    #[case::wait_idle("waitIdle", "null")]
    fn a_void_automation_request_answers_null(
        cx: &mut TestAppContext,
        #[case] method: &str,
        #[case] params: &str,
    ) {
        let (capturing, _) = capture();
        let (window, sender) = serve_idle(cx, SCENE, "/test/entry.js", &capturing);
        let params = eval_in_window(cx, window, &format!("JSON.stringify({params});"));

        request_with(&sender, 1, method, &serde_json::from_str(&params).unwrap());
        cx.run_until_parked();

        assert_eq!(written(&capturing), [null_result(1)]);
    }

    #[gpui::test]
    fn click_ignores_unknown_fields_of_its_params(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let (window, sender) = serve_idle(cx, SCENE, "/test/entry.js", &capturing);
        let node = id_of(cx, window, "box");

        request_with(&sender, 1, "click", &json!({ "node": node, "extra": 1 }));
        cx.run_until_parked();

        assert_eq!(log_of(cx, window), CLICKED_AT_THE_CENTER);
    }

    #[gpui::test]
    fn an_automation_notification_runs_without_a_reply(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let (window, sender) = serve_idle(cx, SCENE, "/test/entry.js", &capturing);
        let node = id_of(cx, window, "box");

        notify_with(&sender, "click", &json!({ "node": node }));
        cx.run_until_parked();

        assert_eq!(log_of(cx, window), CLICKED_AT_THE_CENTER);
        assert_eq!(written(&capturing), Vec::<Value>::new());
    }

    #[gpui::test]
    fn an_automation_notification_is_not_relayed_into_the_app(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let source = format!("{RECEIVES_DEV_EVENTS}{SCENE}");
        let (window, sender) = serve_idle(cx, &source, "/test/entry.js", &capturing);
        let node = id_of(cx, window, "box");

        notify_with(&sender, "click", &json!({ "node": node }));
        cx.run_until_parked();

        assert_eq!(log_of(cx, window), CLICKED_AT_THE_CENTER);
        assert_eq!(
            eval_in_window(cx, window, "JSON.stringify(globalThis.received);"),
            "[]"
        );
    }

    #[gpui::test]
    fn snapshot_answers_the_tree_of_the_window(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let source = r"
            const n = __inca_native__;
            const html = n.linkedNode(n.documentNodeId(), 'first', true);
            const body = n.bodyElement(n.documentNodeId());
            const box = n.createNode('div')[0].__node_id;
            n.setAttribute(box, 'class', 'box');
            n.appendChild(body, box);
            const label = n.createNode('#text')[0].__node_id;
            n.setCharacterData(label, 'hi');
            n.appendChild(box, label);
            const style = n.createNode('style')[0].__node_id;
            n.appendChild(n.linkedNode(html, 'first', true), style);
            const template = n.createNode('template')[0].__node_id;
            n.appendChild(body, template);
            n.appendChild(template, n.createNode('div')[0].__node_id);
            const comment = n.createNode('#comment')[0].__node_id;
            n.setCharacterData(comment, 'note');
            n.appendChild(body, comment);
            globalThis.html = html;
            globalThis.body = body;
            globalThis.box = box;
        ";
        let (window, sender) = serve_idle(cx, source, "/test/entry.js", &capturing);
        request_with(&sender, 1, "waitIdle", &Value::Null);
        cx.run_until_parked();
        let rect: Vec<f64> = serde_json::from_str(&eval_in_window(
            cx,
            window,
            "JSON.stringify(__inca_native__.layoutOf(globalThis.box));",
        ))
        .unwrap();
        let [html, body, box_id] = ["html", "body", "box"].map(|name| id_of(cx, window, name));

        request_with(&sender, 2, "snapshot", &Value::Null);
        cx.run_until_parked();

        let tree = &written(&capturing)[1]["result"];
        assert_eq!(tree["id"], html);
        let [drawn_body] = &tree["children"].as_array().unwrap()[..] else {
            panic!("html has one child in the snapshot");
        };
        assert_eq!(drawn_body["id"], body);
        let [boxed] = &drawn_body["children"].as_array().unwrap()[..] else {
            panic!("body has one child in the snapshot");
        };
        assert_eq!(boxed["id"], box_id);
        assert_eq!(boxed["tag"], "div");
        assert_eq!(boxed["attributes"], json!({ "class": "box" }));
        assert_eq!(
            boxed["bounds"],
            json!({ "x": rect[0], "y": rect[1], "width": rect[2], "height": rect[3] })
        );
        let text = &boxed["children"][0];
        assert_eq!(
            (&text["tag"], &text["text"], &text["attributes"]),
            (&json!("#text"), &json!("hi"), &json!({}))
        );
    }

    /// Every node of `node` and its subtree, depth first.
    fn nodes_of(node: &Value) -> Vec<&Value> {
        let mut nodes = vec![node];
        for child in node["children"].as_array().unwrap() {
            nodes.extend(nodes_of(child));
        }
        nodes
    }

    #[gpui::test]
    fn every_snapshot_node_carries_a_role_and_a_name(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let source = r"
            const n = __inca_native__;
            const label = n.createNode('#text')[0].__node_id;
            n.setCharacterData(label, 'hi');
            n.appendChild(n.bodyElement(n.documentNodeId()), label);
        ";
        let (_, sender) = serve_idle(cx, source, "/test/entry.js", &capturing);

        request_with(&sender, 1, "snapshot", &Value::Null);
        cx.run_until_parked();

        let tree = &written(&capturing)[0]["result"];
        let missing: Vec<&Value> = nodes_of(tree)
            .into_iter()
            .filter(|node| !(node.get("role").is_some() && node.get("name").is_some()))
            .map(|node| &node["tag"])
            .collect();
        assert!(
            missing.is_empty(),
            "nodes without a role or a name: {missing:?}"
        );
    }

    #[gpui::test]
    fn snapshot_reads_the_name_of_now_and_the_bounds_of_the_last_frame(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let source = format!("{SCENE}n.setAttribute(box, 'role', 'button');");
        let (window, sender) = serve_idle(cx, &source, "/test/entry.js", &capturing);
        request_with(&sender, 1, "waitIdle", &Value::Null);
        cx.run_until_parked();
        eval_in_window(
            cx,
            window,
            r"
            const n = __inca_native__;
            n.setAttribute(globalThis.box, 'aria-label', 'Later');
            n.setStyle(globalThis.box, 'width', 300);
            '';
            ",
        );

        request_with(&sender, 2, "snapshot", &Value::Null);
        cx.run_until_parked();

        let boxed = &written(&capturing)[1]["result"]["children"][0]["children"][0];
        assert_eq!(
            (&boxed["name"], &boxed["bounds"]),
            (
                &json!("Later"),
                &json!({ "x": 40.0, "y": 20.0, "width": 100.0, "height": 50.0 })
            )
        );
    }

    #[gpui::test]
    fn snapshot_reports_no_box_for_an_empty_text_node(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let source = r"
            const n = __inca_native__;
            const box = n.createNode('div')[0].__node_id;
            n.appendChild(n.bodyElement(n.documentNodeId()), box);
            n.appendChild(box, n.createNode('#text')[0].__node_id);
        ";
        let (_, sender) = serve_idle(cx, source, "/test/entry.js", &capturing);
        request_with(&sender, 1, "waitIdle", &Value::Null);
        cx.run_until_parked();

        request_with(&sender, 2, "snapshot", &Value::Null);
        cx.run_until_parked();

        let text = &written(&capturing)[1]["result"]["children"][0]["children"][0]["children"][0];
        assert_eq!(
            (&text["tag"], &text["bounds"]),
            (&json!("#text"), &Value::Null)
        );
    }

    #[gpui::test]
    fn snapshot_answers_null_when_html_was_removed(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let source = r"
            const n = __inca_native__;
            n.removeChild(n.documentNodeId(), n.linkedNode(n.documentNodeId(), 'first', true));
        ";
        let (_, sender) = serve_idle(cx, source, "/test/entry.js", &capturing);

        request_with(&sender, 1, "snapshot", &Value::Null);
        cx.run_until_parked();

        assert_eq!(written(&capturing), [null_result(1)]);
    }

    #[gpui::test]
    fn snapshot_reports_no_box_for_a_node_added_since_the_last_draw(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let (window, sender) = serve_idle(cx, "", "/test/entry.js", &capturing);
        eval_in_window(
            cx,
            window,
            r"
            const n = __inca_native__;
            const box = n.createNode('div')[0].__node_id;
            n.setStyle(box, 'width', 100);
            n.setStyle(box, 'height', 50);
            n.appendChild(n.bodyElement(n.documentNodeId()), box);
            '';
            ",
        );

        request_with(&sender, 1, "snapshot", &Value::Null);
        cx.run_until_parked();

        let child = &written(&capturing)[0]["result"]["children"][0]["children"][0];
        assert_eq!(
            (&child["tag"], &child["bounds"]),
            (&json!("div"), &Value::Null)
        );
    }

    #[gpui::test]
    fn wait_idle_runs_the_queued_jobs(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let (window, sender) =
            serve_idle(cx, "globalThis.ran = false;", "/test/entry.js", &capturing);
        eval_in_window(
            cx,
            window,
            r"
            Promise.resolve().then(() => {
                globalThis.ran = true;
            });
            '';
            ",
        );

        request_with(&sender, 1, "waitIdle", &Value::Null);
        cx.run_until_parked();

        assert_eq!(
            eval_in_window(cx, window, "String(globalThis.ran);"),
            "true"
        );
    }

    #[gpui::test]
    fn wait_idle_runs_frame_callbacks_requested_before_it(cx: &mut TestAppContext) {
        let (capturing, _) = capture();
        let source = r"
            globalThis.frames = [];
            requestAnimationFrame(() => {
                globalThis.frames.push('outer');
                requestAnimationFrame(() => {
                    globalThis.frames.push('inner');
                });
            });
        ";
        let (window, sender) = serve_idle(cx, source, "/test/entry.js", &capturing);

        request_with(&sender, 1, "waitIdle", &Value::Null);
        cx.run_until_parked();
        let after_the_first = eval_in_window(cx, window, "globalThis.frames.join(',');");
        request_with(&sender, 2, "waitIdle", &Value::Null);
        cx.run_until_parked();
        let after_the_second = eval_in_window(cx, window, "globalThis.frames.join(',');");

        assert_eq!(
            (after_the_first.as_str(), after_the_second.as_str()),
            ("outer", "outer,inner")
        );
    }

    #[gpui::test]
    fn an_automation_request_during_a_pending_reload_reads_the_window(cx: &mut TestAppContext) {
        let dir = ScratchDir::new("automation-reload");
        let source = format!(
            r"
            const n = __inca_native__;
            const span = n.createNode('span')[0].__node_id;
            n.appendChild(n.bodyElement(n.documentNodeId()), span);
            {NEVER_SETTLES}
            "
        );
        let entry = write_entry(&dir, &source);
        let (capturing, _) = capture();
        let (_, sender) = serve_idle(cx, &mounts_a_div(300, 150), &entry, &capturing);
        request_with(&sender, 1, "reload", &Value::Null);
        cx.run_until_parked();

        request_with(&sender, 2, "snapshot", &Value::Null);
        cx.run_until_parked();

        let sent = written(&capturing);
        assert_eq!(sent[0]["id"], 2);
        assert_eq!(
            sent[0]["result"]["children"][0]["children"][0]["tag"],
            "div"
        );
    }
}
