// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Helpers shared by the tests of several modules.

#![allow(clippy::unwrap_used)]

use std::{
    env, fs,
    ops::Deref,
    path::{Path, PathBuf},
};

use std::rc::Rc;
use std::time::Instant;

use gpui::{TestAppContext, WindowHandle};
use serde_json::{Value, json};

use inca_bridge::test_support::LISTEN_JS;
use inca_jsenv::{EngineError, stderr_reporter};
use inca_jsfence::ScopedCell;

use inca_node::NodeId;

use crate::app::{HostedApp, Loading, Session};
use crate::config;
use crate::dev::{SharedWriter, Writer, reporter_for, serve_dev_protocol};
use crate::harness::Harness;
use crate::snapshot::Node;

/// A directory under the OS temp root, unique per process, test name and
/// thread, removed on drop.
pub(crate) struct ScratchDir(PathBuf);

impl ScratchDir {
    pub(crate) fn new(name: &str) -> Self {
        let path = env::temp_dir().join(format!(
            "inca-host-test-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Deref for ScratchDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The sorted names of the entries of `dir`.
pub(crate) fn names_of(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// `count` log names of the year 2000, the oldest first.
pub(crate) fn old_names(count: usize) -> Vec<String> {
    (1..=count)
        .map(|month| format!("2000{month:02}01T000000Z.log"))
        .collect()
}

/// The entry path the tests evaluate `source` under. Never read from disk in a test that imports
/// nothing else, since [`Session::load`] only reads a sibling file when a `source` actually
/// imports one.
pub(crate) const TEST_ENTRY_PATH: &str = "/test/entry.js";

pub(crate) fn load(source: &str) -> Result<Session, EngineError> {
    Session::load(
        TEST_ENTRY_PATH,
        &format!("{LISTEN_JS}\n{source}"),
        stderr_reporter(),
    )
}

/// Captures every line written to it, so a test can read back what was sent.
#[derive(Default)]
pub(crate) struct CapturingWriter(ScopedCell<Vec<String>>);

impl CapturingWriter {
    /// Every line written and not cleared.
    pub(crate) fn sent(&self) -> Vec<String> {
        self.0.with(|sent, ()| sent.clone(), ())
    }

    pub(crate) fn clear(&self) {
        self.0.with_mut(|sent, ()| sent.clear(), ());
    }
}

impl Writer for CapturingWriter {
    fn write_line(&self, line: String) {
        self.0.with_mut(Vec::push, line);
    }
}

/// Appends a `div` with a `click` listener that throws, and keeps its id in `node`.
pub(crate) const THROWING_LISTENER_BUNDLE: &str = r"
    const n = __inca_native__;
    const node = n.createNode('div')[0].__node_id;
    n.appendChild(n.bodyElement(n.documentNodeId()), node);
    globalThis.boom = () => {
        throw new Error('boom');
    };
    n.addEventListener(node, 'click', boom);
";

pub(crate) const RECEIVES_DEV_EVENTS: &str = r"
    globalThis.received = [];
    __inca_dev__.receive = (method, paramsJson) => {
        globalThis.received.push([method, paramsJson]);
    };
";

/// Writes `source` as the entry of `dir`, which then holds no config of its
/// own, and returns the entry path.
pub(crate) fn write_entry(dir: &ScratchDir, source: &str) -> String {
    let path = dir.join("bundle.js");
    std::fs::write(&path, source).unwrap();
    path.to_str().unwrap().to_owned()
}

/// The `body` of a snapshot that starts at `html`, its only drawn child.
pub(crate) fn body_of(snapshot: &Node) -> &Node {
    &snapshot.children[0]
}

/// A bundle that appends a `div` to `body` and declares the `width` and `height` of `html`.
pub(crate) fn mounts_a_div(width: u32, height: u32) -> String {
    format!(
        r"
            const n = __inca_native__;
            const html = n.linkedNode(n.documentNodeId(), 'first', true);
            n.appendChild(n.bodyElement(n.documentNodeId()), n.createNode('div')[0].__node_id);
            n.setStyle(html, 'width', {width});
            n.setStyle(html, 'height', {height});
        "
    )
}

pub(crate) fn bounds_of(cx: &mut TestAppContext, window: WindowHandle<HostedApp>) -> (f32, f32) {
    cx.update(|cx| {
        window
            .update(cx, |_, window, _| {
                let b = window.bounds();
                (f32::from(b.size.width), f32::from(b.size.height))
            })
            .unwrap()
    })
}

/// One JSON-RPC line.
pub(crate) fn line(message: &Value) -> String {
    let mut message = message.clone();
    message["jsonrpc"] = json!("2.0");
    message.to_string()
}

pub(crate) fn notify(sender: &async_channel::Sender<String>, method: &str) {
    sender
        .send_blocking(line(&json!({ "method": method })))
        .unwrap();
}

pub(crate) fn request(sender: &async_channel::Sender<String>, id: u32, method: &str) {
    sender
        .send_blocking(line(&json!({ "id": id, "method": method })))
        .unwrap();
}

/// A notification with `params`, which a null value leaves out.
pub(crate) fn notify_with(sender: &async_channel::Sender<String>, method: &str, params: &Value) {
    let mut message = json!({ "method": method });
    if !params.is_null() {
        message["params"] = params.clone();
    }
    sender.send_blocking(line(&message)).unwrap();
}

/// A request with `params`, which a null value leaves out.
pub(crate) fn request_with(
    sender: &async_channel::Sender<String>,
    id: u32,
    method: &str,
    params: &Value,
) {
    let mut message = json!({ "id": id, "method": method });
    if !params.is_null() {
        message["params"] = params.clone();
    }
    sender.send_blocking(line(&message)).unwrap();
}

/// Every line written so far, decoded.
pub(crate) fn written(capturing: &CapturingWriter) -> Vec<Value> {
    capturing
        .sent()
        .iter()
        .map(|sent| serde_json::from_str(sent).unwrap())
        .collect()
}

pub(crate) fn methods(capturing: &CapturingWriter) -> Vec<String> {
    written(capturing)
        .iter()
        .map(|sent| sent["method"].as_str().unwrap_or("").to_owned())
        .collect()
}

pub(crate) fn the_window(cx: &mut TestAppContext) -> Option<WindowHandle<HostedApp>> {
    cx.update(|cx| {
        cx.windows()
            .first()
            .and_then(gpui::AnyWindowHandle::downcast::<HostedApp>)
    })
}

/// Evaluates `script` in the session the window shows.
pub(crate) fn eval_in_window(
    cx: &mut TestAppContext,
    window: WindowHandle<HostedApp>,
    script: &str,
) -> String {
    cx.update(|cx| {
        window
            .update(cx, |app, _, _| app.session.engine.eval(script).unwrap())
            .unwrap()
    })
}

/// Starts the serve loop on a fresh channel with `first` evaluating, and
/// returns its sender. The loop owns the only receiver, so
/// `receiver_count() == 0` means it ended.
pub(crate) fn serve_started(
    cx: &mut TestAppContext,
    first: Loading,
    started: Instant,
    entry_path: &str,
    writer: &SharedWriter,
) -> async_channel::Sender<String> {
    let (sender, lines) = async_channel::unbounded();
    cx.update(|cx| {
        serve_dev_protocol(
            cx,
            lines,
            first,
            started,
            entry_path.to_owned(),
            Rc::clone(writer),
        );
    });
    sender
}

pub(crate) fn serve(
    cx: &mut TestAppContext,
    source: &str,
    entry_path: &str,
    writer: &SharedWriter,
) -> async_channel::Sender<String> {
    let started = cx.executor().now();
    let source = format!("{LISTEN_JS}\n{source}");
    let first = Session::begin(entry_path, &source, reporter_for(writer), Some(writer)).unwrap();
    serve_started(cx, first, started, entry_path, writer)
}

/// [`serve`] over the executor clock, so the timers of the first session follow
/// `advance_clock`.
pub(crate) fn serve_on_executor_clock(
    cx: &mut TestAppContext,
    source: &str,
    entry_path: &str,
    writer: &SharedWriter,
) -> async_channel::Sender<String> {
    let started = cx.executor().now();
    let clock = crate::app::clock_of(&cx.executor());
    let source = format!("{LISTEN_JS}\n{source}");
    let first = Session::begin_with(
        entry_path,
        &source,
        config::read(Path::new(entry_path)),
        reporter_for(writer),
        Some(writer),
        clock,
    )
    .unwrap();
    serve_started(cx, first, started, entry_path, writer)
}

/// [`serve_idle`] over the executor clock.
pub(crate) fn serve_idle_on_executor_clock(
    cx: &mut TestAppContext,
    source: &str,
    entry_path: &str,
    capturing: &Rc<CapturingWriter>,
) -> (WindowHandle<HostedApp>, async_channel::Sender<String>) {
    let writer: SharedWriter = Rc::clone(capturing) as SharedWriter;
    let sender = serve_on_executor_clock(cx, source, entry_path, &writer);
    cx.run_until_parked();
    assert_eq!(methods(capturing), ["ready"]);
    capturing.clear();
    (the_window(cx).unwrap(), sender)
}

/// Serves an entry that settles at once, and forgets the `ready` line.
pub(crate) fn serve_idle(
    cx: &mut TestAppContext,
    source: &str,
    entry_path: &str,
    capturing: &Rc<CapturingWriter>,
) -> (WindowHandle<HostedApp>, async_channel::Sender<String>) {
    let writer: SharedWriter = Rc::clone(capturing) as SharedWriter;
    let sender = serve(cx, source, entry_path, &writer);
    cx.run_until_parked();
    assert_eq!(methods(capturing), ["ready"]);
    capturing.clear();
    (the_window(cx).unwrap(), sender)
}

pub(crate) fn capture() -> (Rc<CapturingWriter>, SharedWriter) {
    let capturing = Rc::new(CapturingWriter::default());
    let writer: SharedWriter = Rc::clone(&capturing) as SharedWriter;
    (capturing, writer)
}

/// An entry no notification settles.
pub(crate) const NEVER_SETTLES: &str = "await new Promise(() => {});";

pub(crate) fn ready_message() -> Value {
    json!({ "jsonrpc": "2.0", "method": "ready", "params": { "protocol": 0 } })
}

pub(crate) fn eval_f64(h: &Harness, code: &str) -> f64 {
    h.window
        .read_with(&h.cx, |app, _| {
            app.session.engine.eval::<f64>(code).unwrap()
        })
        .unwrap()
}

pub(crate) fn eval_string(h: &Harness, code: &str) -> String {
    h.window
        .read_with(&h.cx, |app, _| {
            app.session.engine.eval::<String>(code).unwrap()
        })
        .unwrap()
}

pub(crate) fn id_where(h: &mut Harness, f: impl Fn(&Node) -> bool) -> NodeId {
    h.snapshot().find(&f).unwrap().id
}

/// Defines `listen(node, type, key)`, which registers the function `cb[key]`.
pub(crate) const LISTEN: &str = r"
        globalThis.cb = {};
        globalThis.listen = (node, type, key) => {
            if (typeof globalThis.cb[key] !== 'function') {
                throw new Error('cb[' + key + '] is not a function');
            }
            __inca_native__.addEventListener(node, type, globalThis.cb[key], false, false);
        };
    ";

pub(crate) fn load_listening(cx: &mut TestAppContext, source: &str) -> Harness {
    Harness::load(cx, TEST_ENTRY_PATH, &format!("{LISTEN}{source}"))
}

/// A focused 100x50 `box` whose `keydown` and `keyup` listeners log `type:key:metaKey`.
pub(crate) const KEYED: &str = r"
            const n = __inca_native__;
            const box = n.createNode('div')[0].__node_id;
            n.setStyle(box, 'width', 100);
            n.setStyle(box, 'height', 50);
            n.setAttribute(box, 'tabindex', '0');
            n.appendChild(n.bodyElement(n.documentNodeId()), box);
            globalThis.log = [];
            globalThis.cb = {
                0: (e) => {
                    globalThis.log.push(`${e.type}:${e.key}:${e.metaKey}`);
                },
            };
            listen(box, 'keydown', 0);
            listen(box, 'keyup', 0);
            n.focusNode(box);
        ";

/// `KEYED` with the listeners logging `type:key:repeat`.
pub(crate) const REPEATED: &str = r"
            const n = __inca_native__;
            const box = n.createNode('div')[0].__node_id;
            n.setStyle(box, 'width', 100);
            n.setStyle(box, 'height', 50);
            n.setAttribute(box, 'tabindex', '0');
            n.appendChild(n.bodyElement(n.documentNodeId()), box);
            globalThis.log = [];
            globalThis.cb = {
                0: (e) => {
                    globalThis.log.push(`${e.type}:${e.key}:${e.repeat}`);
                },
            };
            listen(box, 'keydown', 0);
            listen(box, 'keyup', 0);
            n.focusNode(box);
        ";

pub(crate) fn log(h: &Harness) -> String {
    h.window
        .read_with(&h.cx, |app, _| {
            app.session
                .engine
                .eval::<String>("globalThis.log.join(',')")
                .unwrap()
        })
        .unwrap()
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn node(h: &Harness, name: &str) -> NodeId {
    eval_f64(h, &format!("globalThis.{name}")) as NodeId
}

/// The scene of the tests of the `click` request.
pub(crate) mod automation {
    /// A 100 x 50 box at (40, 20) whose center is (90, 45), a `<style>` element beside it, and a
    /// log of the pointer events the box receives.
    pub(crate) const SCENE: &str = r"
        const n = __inca_native__;
        const box = n.createNode('div')[0].__node_id;
        n.setStyle(box, 'width', 100);
        n.setStyle(box, 'height', 50);
        n.setStyle(box, 'margin_left', 40);
        n.setStyle(box, 'margin_top', 20);
        n.appendChild(n.bodyElement(n.documentNodeId()), box);
        const style = n.createNode('style')[0].__node_id;
        n.appendChild(n.bodyElement(n.documentNodeId()), style);
        globalThis.box = box;
        globalThis.sty = style;
        globalThis.log = [];
        for (const type of ['mouseover', 'mousedown', 'mouseup', 'click']) {
            __inca_test_add__(box, type, (e) => {
                globalThis.log.push(e.type + '@' + e.clientX + '/' + e.clientY);
            });
        }
    ";

    pub(crate) const CLICKED_AT_THE_CENTER: &str =
        "mouseover@90/45,mousedown@90/45,mouseup@90/45,click@90/45";
}

/// The scenes and request helpers of the tests of the `type` request.
pub(crate) mod typing {
    #![allow(clippy::unwrap_used)]

    use std::rc::Rc;

    use gpui::{TestAppContext, WindowHandle};
    use serde_json::{Value, json};

    use super::{CapturingWriter, capture, eval_in_window, request_with, serve_idle};
    use crate::app::HostedApp;

    /// `make(tag)` appends a 100 x 20 element of that tag to the body and returns its id. The
    /// handle of each element stays in `globalThis.handles`, keyed by id.
    /// `watch(node, types, label, detail)` logs `label + type + ':' + detail(event)` of each event.
    pub(crate) const BASE: &str = r"
        const n = __inca_native__;
        globalThis.log = [];
        globalThis.handles = {};
        globalThis.make = (tag) => {
            const handle = n.createNode(tag)[0];
            const node = handle.__node_id;
            globalThis.handles[node] = handle;
            n.setStyle(node, 'width', 100);
            n.setStyle(node, 'height', 20);
            n.appendChild(n.bodyElement(n.documentNodeId()), node);
            return node;
        };
        globalThis.watch = (node, types, label, detail) => {
            for (const type of types) {
                __inca_test_add__(node, type, (e) => {
                    globalThis.log.push(label + e.type + (detail ? ':' + detail(e) : ''));
                });
            }
        };
    ";

    /// A focused `input` held in `globalThis.field` that logs its key and input events.
    pub(crate) const FIELD: &str = r"
        const field = make('input');
        globalThis.field = field;
        watch(field, ['keydown', 'beforeinput', 'input', 'keyup'], '');
        n.focusNode(field);
    ";

    /// A second `input`, held in `globalThis.other`, after the one of [`FIELD`].
    pub(crate) const OTHER: &str = r"
        const other = make('input');
        globalThis.other = other;
    ";

    pub(crate) const NO_TEXT_CONTROL: &str =
        "the focused node is not a text control that takes text";

    pub(crate) fn scene(
        cx: &mut TestAppContext,
        parts: &[&str],
    ) -> (
        WindowHandle<HostedApp>,
        async_channel::Sender<String>,
        Rc<CapturingWriter>,
    ) {
        let (capturing, _) = capture();
        let source = [BASE].iter().chain(parts).copied().collect::<String>();
        let (window, sender) = serve_idle(cx, &source, "/test/entry.js", &capturing);
        clear_log(cx, window);
        (window, sender, capturing)
    }

    pub(crate) fn send(
        cx: &mut TestAppContext,
        sender: &async_channel::Sender<String>,
        params: &Value,
    ) {
        request_with(sender, 1, "type", params);
        cx.run_until_parked();
    }

    pub(crate) fn steps(
        cx: &mut TestAppContext,
        sender: &async_channel::Sender<String>,
        steps: impl Into<Vec<Value>>,
    ) {
        send(cx, sender, &json!({ "steps": steps.into() }));
    }

    pub(crate) fn text(text: &str) -> Value {
        json!({ "kind": "text", "text": text })
    }

    pub(crate) fn mark(text: &str) -> Value {
        json!({ "kind": "mark", "text": text })
    }

    pub(crate) fn commit(text: &str) -> Value {
        json!({ "kind": "commit", "text": text })
    }

    pub(crate) fn unmark() -> Value {
        json!({ "kind": "unmark" })
    }

    pub(crate) fn clear_log(cx: &mut TestAppContext, window: WindowHandle<HostedApp>) {
        let script = r"
            globalThis.log.length = 0;
            '';
        ";
        eval_in_window(cx, window, script);
    }

    pub(crate) fn log_of(cx: &mut TestAppContext, window: WindowHandle<HostedApp>) -> String {
        eval_in_window(cx, window, "globalThis.log.join(',');")
    }

    pub(crate) fn value_of(
        cx: &mut TestAppContext,
        window: WindowHandle<HostedApp>,
        name: &str,
    ) -> String {
        let script = format!("globalThis.handles[globalThis.{name}].value;");
        eval_in_window(cx, window, &script)
    }

    pub(crate) fn id_of(
        cx: &mut TestAppContext,
        window: WindowHandle<HostedApp>,
        name: &str,
    ) -> Value {
        let id = eval_in_window(cx, window, &format!("String(globalThis.{name});"));
        json!(id.parse::<u64>().unwrap())
    }

    pub(crate) fn null_result(id: u32) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "result": null })
    }

    pub(crate) fn failure(id: u32, message: &str) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": message } })
    }
}
