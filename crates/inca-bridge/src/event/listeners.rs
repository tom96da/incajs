// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::rc::Rc;

use inca_jsenv::callbacks;
use rquickjs::function::Opt;
use rquickjs::{Ctx, Exception, Result as JsResult, Value};

use crate::bindings::convert::{Flag, JsEventTargetId, JsNodeId, or_null};
use crate::bindings::{Host, Natives};
use crate::event::HookTarget;
use inca_document::EventTargetId;

/// Registering and dropping input-event callbacks, and dispatching events
/// from script.
pub(crate) fn install_events(n: &Natives<'_, '_>) -> JsResult<()> {
    n.set("addEventListener", add_event_listener)?;
    super::listener_removal::install_removal(n)?;
    n.set("dispatchEvent", dispatch_event)?;
    n.set("windowTargetId", window_target_id)?;
    n.set("click", click)
}

/// The target that names the window in the listener and dispatch calls.
fn window_target_id(_host: Rc<Host>) -> impl Fn() -> HookTarget {
    || HookTarget::Window
}

/// The message of a `signal` option that is no `AbortSignal`.
const NOT_A_SIGNAL: &str =
    "the signal option is not an AbortSignal. pass the signal of an AbortController";

/// `addEventListener(target, event, callback, capture, passive, signal)`: registers `callback`
/// and returns its id, or `null` when `signal` is aborted already, which releases the stored id
/// and leaves no table entry. A registration with a signal is removed when the signal aborts.
fn add_event_listener<'js>(
    host: Rc<Host>,
) -> impl Fn(
    Ctx<'js>,
    JsEventTargetId,
    String,
    Value<'js>,
    Flag,
    Flag,
    Opt<Value<'js>>,
) -> JsResult<Value<'js>> {
    move |ctx, JsEventTargetId(target), event, callback, capture, passive, signal| {
        if let EventTargetId::Node(node_id) = target {
            host.require_node(&ctx, node_id)?;
        }
        let Some(callback) = callback.into_function() else {
            return Err(Exception::throw_type(
                &ctx,
                "addEventListener takes a function. pass a function as the callback",
            ));
        };
        let signal = match signal.0.filter(|value| !value.is_undefined()) {
            Some(value) => Some(
                crate::abort::signal_id(&value)
                    .ok_or_else(|| Exception::throw_type(&ctx, NOT_A_SIGNAL))?,
            ),
            None => None,
        };
        // A node entry is weak, since the node's handle holds the function and a strong entry
        // would keep a node that its own listener reaches alive for good.
        let stored = match target {
            EventTargetId::Node(_) => callbacks::store_weak(&ctx, callback.into_inner())?,
            _ => callbacks::store(&ctx, callback.into_value())?,
        };
        let id = stored.ok_or_else(|| {
            Exception::throw_range(&ctx, "callback ids are exhausted. restart the app")
        })?;
        let added = host.document.with_mut(
            |document, (target, event, capture, passive, signal, id)| {
                document.add_listener(target, event, capture, passive, signal, id)
            },
            (
                target,
                event,
                capture.0.flatten().unwrap_or(false),
                passive.0.flatten(),
                signal,
                id,
            ),
        );
        let Some(added) = added else {
            callbacks::release(&ctx, &[id])?;
            return or_null::<u32>(&ctx, None);
        };
        crate::abort::pin(&ctx, &added.pin)?;
        or_null(&ctx, Some(id))
    }
}

fn dispatch_event<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsEventTargetId, Value<'js>) -> JsResult<bool> {
    move |ctx, JsEventTargetId(target), event| {
        if let EventTargetId::Node(node_id) = target {
            host.require_node(&ctx, node_id)?;
        }
        crate::event::dispatch_event(&ctx, &host, target, &event)
    }
}

fn click<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<()> {
    move |ctx, JsNodeId(node_id)| {
        host.require_node(&ctx, node_id)?;
        crate::event::click(&ctx, &host, node_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::test_support::{Clocked, engine_with_bindings, error_name};
    use crate::tests::{callback_stored, clocked_with_signal_option};
    use inca_document::Listener;
    use rstest::rstest;
    use serde_json::json;

    #[test]
    fn add_event_listener_takes_optional_capture_and_passive_flags() {
        let (engine, host) = engine_with_bindings();
        engine
            .eval::<()>(
                r"
                const n = __inca_native__.createNode('div')[0].__node_id;
                __inca_test_add__(n, 'a', () => {});
                __inca_test_add__(n, 'a', () => {}, true);
                __inca_test_add__(n, 'a', () => {}, false, true);
                __inca_test_add__(n, 'a', () => {}, true, true);
                __inca_native__.removeEventListener(n, 'a', 4);
                ",
            )
            .unwrap();
        let flags: Vec<_> = host.document.with(
            |document, ()| {
                document
                    .listeners()
                    .listeners_for(EventTargetId::Node(4), "a")
                    .iter()
                    .map(|l| (l.callback, l.capture, l.passive))
                    .collect()
            },
            (),
        );
        assert_eq!(
            flags,
            [(1, false, false), (2, true, false), (3, false, true)]
        );
    }

    #[test]
    fn add_event_listener_reads_undefined_flags_as_false() {
        let (engine, host) = engine_with_bindings();
        engine
            .eval::<()>(
                r"
                const n = __inca_native__.createNode('div')[0].__node_id;
                __inca_test_add__(n, 'a', () => {}, undefined, undefined);
                ",
            )
            .unwrap();
        let flags: Vec<_> = host.document.with(
            |document, ()| {
                document
                    .listeners()
                    .listeners_for(EventTargetId::Node(4), "a")
                    .iter()
                    .map(|l| (l.capture, l.passive))
                    .collect()
            },
            (),
        );
        assert_eq!(flags, [(false, false)]);
    }

    #[test]
    fn add_event_listener_without_passive_leaves_the_default_to_the_document() {
        let (engine, host) = engine_with_bindings();
        let ids: Vec<u32> = engine
            .eval(
                r"
                const n = __inca_native__;
                const body = n.bodyElement(n.documentNodeId());
                const div = n.createNode('div')[0].__node_id;
                n.appendChild(body, div);
                __inca_test_add__(body, 'wheel', () => {});
                __inca_test_add__(div, 'wheel', () => {});
                [body, div]
                ",
            )
            .unwrap();
        let passive = |id| {
            host.document.with(
                |document, id| {
                    let listeners = document.listeners();
                    listeners.listeners_for(EventTargetId::Node(id), "wheel")[0].passive
                },
                id,
            )
        };

        assert!(passive(ids[0]));
        assert!(!passive(ids[1]));
    }

    #[test]
    fn add_event_listener_registers_each_id_under_the_target_it_names() {
        let (engine, host) = engine_with_bindings();
        engine
            .eval::<()>(
                r"
                const first = __inca_native__.createNode('div')[0].__node_id;
                const second = __inca_native__.createNode('div')[0].__node_id;
                __inca_test_add__(first, 'click', () => {});
                __inca_test_add__(second, 'click', () => {}, true);
                __inca_test_add__(first, 'focus', () => {}, false, true);
                ",
            )
            .unwrap();

        assert_eq!(host.callback_ids(EventTargetId::Node(4), "click"), &[1]);
        assert_eq!(host.callback_ids(EventTargetId::Node(5), "click"), &[2]);
        let focus = host.document.with(
            |document, ()| {
                let listeners = document.listeners();
                listeners
                    .listeners_for(EventTargetId::Node(4), "focus")
                    .to_vec()
            },
            (),
        );
        assert_eq!(
            focus,
            [Listener {
                callback: 3,
                capture: false,
                passive: true
            }]
        );
    }

    #[test]
    fn add_event_listener_returns_the_ids_in_call_order() {
        let (engine, _host) = engine_with_bindings();

        let ids: Vec<u32> = engine
            .eval(
                r"
                const n = __inca_native__.createNode('div')[0].__node_id;
                [__inca_test_add__(n, 'a', () => {}),
                 __inca_test_add__(n, 'b', () => {}, true),
                 __inca_test_add__(n, 'a', () => {})]
                ",
            )
            .unwrap();

        assert_eq!(ids, [1, 2, 3]);
    }

    #[test]
    fn add_event_listener_on_an_unknown_node_throws_type_error() {
        let (engine, _host) = engine_with_bindings();

        engine
            .eval::<()>(
                r"
                globalThis.typeError = false;
                try { __inca_native__.addEventListener(9999, 'click', () => {}); }
                catch (e) { globalThis.typeError = e instanceof TypeError; }
                ",
            )
            .unwrap();

        assert!(engine.eval::<bool>("typeError").unwrap());
    }

    /// Makes an `addEventListener` on an unknown node fail, and leaves a node `n`.
    fn failed_add(engine: &inca_jsenv::Engine) {
        engine
            .eval::<()>(
                r"
                globalThis.n = __inca_native__.createNode('div')[0].__node_id;
                try { __inca_native__.addEventListener(9999, 'click', () => {}); }
                catch (e) {}
                ",
            )
            .unwrap();
    }

    #[test]
    fn a_failed_add_event_listener_stores_nothing() {
        let (engine, _host) = engine_with_bindings();
        failed_add(&engine);

        assert!(!callback_stored(&engine, 1));
    }

    #[test]
    fn a_failed_add_event_listener_takes_no_callback_id() {
        let (engine, _host) = engine_with_bindings();
        failed_add(&engine);

        assert_eq!(
            engine
                .eval::<u32>("__inca_test_add__(n, 'click', () => {})")
                .unwrap(),
            1
        );
    }

    #[test]
    fn add_event_listener_throws_type_error_for_a_callback_that_is_not_a_function() {
        let (engine, host) = engine_with_bindings();

        let type_error: bool = engine
            .eval(
                r"
                (() => {
                    const n = __inca_native__.createNode('div')[0].__node_id;
                    try {
                        __inca_native__.addEventListener(n, 'click', true);
                        return false;
                    } catch (e) {
                        return e instanceof TypeError;
                    }
                })()
                ",
            )
            .unwrap();

        assert!(type_error);
        assert!(host.has_no_listeners());
        assert!(!callback_stored(&engine, 1));
    }

    #[test]
    fn add_event_listener_throws_range_error_once_the_ids_run_out() {
        let (engine, host) = engine_with_bindings();
        engine.with(|ctx| {
            callbacks::exhaust_ids(&ctx).unwrap();
        });

        let thrown: String = engine
            .eval(
                r"
                (() => {
                    const n = __inca_native__.createNode('div')[0].__node_id;
                    try {
                        __inca_native__.addEventListener(n, 'click', () => {});
                        return 'none';
                    }
                    catch (e) {
                        return e.name + ': ' + e.message;
                    }
                })()
                ",
            )
            .unwrap();

        assert_eq!(
            thrown,
            "RangeError: callback ids are exhausted. restart the app"
        );
        assert!(host.has_no_listeners());
    }

    #[test]
    fn add_event_listener_on_the_window_throws_range_error_once_the_ids_run_out() {
        let (engine, host) = engine_with_bindings();
        engine.with(|ctx| {
            callbacks::exhaust_ids(&ctx).unwrap();
        });

        let range_error: bool = engine
            .eval(
                r"
                (() => {
                    try {
                        __inca_native__.addEventListener('$window', 'click', () => {});
                        return false;
                    }
                    catch (e) {
                        return e instanceof RangeError;
                    }
                })()
                ",
            )
            .unwrap();

        assert!(range_error);
        assert!(host.has_no_listeners());
    }

    #[test]
    fn a_node_listener_whose_function_the_script_drops_is_gone_after_a_collection() {
        let (engine, _host) = engine_with_bindings();
        engine
            .eval::<()>(
                r"
                const node = __inca_native__.createNode('div')[0].__node_id;
                __inca_native__.addEventListener(node, 'click', () => {});
                ",
            )
            .unwrap();

        for _ in 0..2 {
            engine.with(|ctx| ctx.run_gc());
            drop(engine.run_jobs());
        }

        assert!(!callback_stored(&engine, 1));
    }

    #[rstest]
    #[case::window("'$window'", "click")]
    #[case::signal("s", "abort")]
    fn a_listener_runs_after_a_collection_without_a_script_reference(
        #[case] target: &str,
        #[case] event: &str,
    ) {
        let (engine, _host) = engine_with_bindings();
        engine
            .eval::<()>(&format!(
                r"
                globalThis.log = [];
                globalThis.s = new AbortController().signal;
                __inca_native__.addEventListener({target}, '{event}', () => log.push('ran'));
                "
            ))
            .unwrap();

        for _ in 0..2 {
            engine.with(|ctx| ctx.run_gc());
            drop(engine.run_jobs());
        }
        engine
            .eval::<()>(&format!(
                r"
                __inca_native__.dispatchEvent({target}, new Event('{event}'));
                "
            ))
            .unwrap();

        assert_eq!(crate::test_support::json_of(&engine, "log"), json!(["ran"]));
    }

    #[test]
    fn a_listener_on_the_window_target_registers_on_the_window() {
        let (engine, host) = engine_with_bindings();
        engine
            .eval::<u32>(
                r"
                const n = __inca_native__;
                n.addEventListener(n.windowTargetId(), 'click', () => {})
                ",
            )
            .unwrap();

        assert_eq!(host.callback_ids(EventTargetId::Window, "click"), [1]);
    }

    #[test]
    fn destroying_a_node_leaves_the_window_registration() {
        let (engine, host) = engine_with_bindings();
        let node_callbacks: Vec<u32> = engine
            .eval(
                r"
                const n = __inca_native__.createNode('div')[0].__node_id;
                __inca_native__.addEventListener('$window', 'click', () => {});
                __inca_test_add__(n, 'click', () => {});
                __inca_native__.destroyNode(n)
                ",
            )
            .unwrap();

        assert_eq!(
            node_callbacks,
            [2],
            "freeing a node frees only its own callbacks"
        );
        assert_eq!(host.callback_ids(EventTargetId::Window, "click"), [1]);
    }

    #[test]
    fn dispatching_at_a_signal_needs_no_node() {
        let (engine, _host) = engine_with_bindings();

        let dispatched: bool = engine
            .eval(
                r"
                const s = new AbortController().signal;
                __inca_native__.dispatchEvent(s, new Event('abort'));
                ",
            )
            .unwrap();

        assert!(dispatched);
    }

    fn node(f: &Clocked) -> u32 {
        f.engine.eval("node").unwrap()
    }

    fn clicks(f: &Clocked) -> Vec<u32> {
        f.host.callback_ids(EventTargetId::Node(node(f)), "click")
    }

    #[test]
    fn a_registration_with_an_aborted_signal_registers_nothing() {
        let f = clocked_with_signal_option();

        let got = f.json("(c.abort(), [add(node, () => {}, s), add(node, () => {})])");

        assert_eq!(got, json!([null, 2]));
        assert!(!callback_stored(&f.engine, 1));
    }

    #[rstest]
    #[case::plain_object("{}")]
    #[case::null("null")]
    #[case::number("5")]
    #[case::forged("Object.create(AbortSignal.prototype)")]
    #[case::controller("new AbortController()")]
    fn a_signal_argument_that_is_no_signal_throws_a_type_error(#[case] value: &str) {
        let f = clocked_with_signal_option();

        let got = f.json(&format!(
            r"(() => {{
                try {{
                    add(node, () => {{}}, {value});
                }} catch (e) {{
                    return [e.name, e.message];
                }}
            }})()"
        ));

        assert_eq!(
            got,
            json!([
                "TypeError",
                "the signal option is not an AbortSignal. pass the signal of an AbortController"
            ])
        );
    }

    #[test]
    fn an_undefined_signal_argument_registers() {
        let f = clocked_with_signal_option();

        assert_eq!(f.json("add(node, () => {}, undefined)"), json!(1));
    }

    #[test]
    fn a_registration_removed_in_another_way_leaves_no_link() {
        let f = clocked_with_signal_option();
        f.engine
            .eval::<()>(
                r"
                for (let i = 0; i < 1000; i++) {
                    n.removeEventListener(node, 'click', add(node, () => {}, s));
                }
                ",
            )
            .unwrap();

        assert_eq!(f.host.link_count(), 0);
    }

    #[test]
    fn a_listener_whose_signal_option_is_a_dependent_is_removed_after_collection() {
        let f = clocked_with_signal_option();
        f.engine
            .eval::<()>("add(node, () => {}, AbortSignal.any([s, new AbortController().signal]));")
            .unwrap();

        for _ in 0..2 {
            f.engine.with(|ctx| ctx.run_gc());
            drop(f.engine.run_jobs());
        }
        f.engine.eval::<()>("c.abort();").unwrap();

        assert_eq!(clicks(&f), Vec::<u32>::new());
    }

    #[test]
    fn a_listener_that_removes_itself_leaves_no_link_after_it_runs() {
        let f = clocked_with_signal_option();
        f.engine
            .eval::<()>(
                r"
                const id = add(node, () => {
                    n.removeEventListener(node, 'click', id);
                    log.push('ran');
                }, s);
                n.dispatchEvent(node, new Event('click'));
                ",
            )
            .unwrap();

        assert_eq!(f.json("log"), json!(["ran"]));
        assert_eq!(f.host.link_count(), 0);
    }

    /// A dependent signal with two linked listeners, the first removed.
    fn dependent_with_one_link_left(f: &Clocked) {
        f.engine
            .eval::<()>(
                r"
                (() => {
                    const dependent = AbortSignal.any([s]);
                    globalThis.first = add(node, () => {}, dependent);
                    globalThis.second = add(node, () => {}, dependent);
                    globalThis.w = new WeakRef(dependent);
                })();
                n.removeEventListener(node, 'click', first);
                ",
            )
            .unwrap();
    }

    fn collect(f: &Clocked) {
        for _ in 0..2 {
            f.engine.with(|ctx| ctx.run_gc());
            drop(f.engine.run_jobs());
        }
    }

    #[test]
    fn the_pin_stays_while_a_link_is_left() {
        let f = clocked_with_signal_option();
        dependent_with_one_link_left(&f);

        collect(&f);

        assert_eq!(f.json("w.deref() !== undefined"), json!(true));
    }

    #[test]
    fn the_pin_ends_with_the_last_link() {
        let f = clocked_with_signal_option();
        dependent_with_one_link_left(&f);
        f.engine
            .eval::<()>("n.removeEventListener(node, 'click', second);")
            .unwrap();

        collect(&f);

        assert_eq!(f.json("w.deref() === undefined"), json!(true));
    }

    #[test]
    fn an_aborted_signal_with_a_freed_node_target_still_throws_the_node_error() {
        let f = clocked_with_signal_option();
        f.engine
            .eval::<()>("c.abort(); n.destroyNode(node);")
            .unwrap();

        assert_eq!(error_name(&f.engine, "add(node, () => {}, s)"), "TypeError");
    }
}
