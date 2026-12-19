// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Focus and the actions of an element: the natives that read focus and the box of a node, the
//! test natives that request and release focus, and the members `focus`, `blur` and `click`.

use crate::bindings::Host;
use crate::bindings::Natives;
use crate::bindings::convert::{JsNodeId, option_of, or_null};
use crate::bindings::members::method;
use crate::node::handle::{HTML_ELEMENT, HTML_OR_SVG};
use inca_document::DocumentState;
use inca_jsenv::required_prototype;
use rquickjs::convert::Coerced;
use rquickjs::{Ctx, FromJs, Object, Result as JsResult, Value};
use std::rc::Rc;

/// Reading the active element and the box of a node, and with the `test-support` feature
/// requesting and releasing focus by id.
pub(crate) fn install_focus(n: &Natives<'_, '_>) -> JsResult<()> {
    #[cfg(any(test, feature = "test-support"))]
    {
        n.set("focusNode", focus_node)?;
        n.set("blurNode", blur_node)?;
    }
    n.set("activeElement", active_element)?;
    n.set("layoutOf", super::layout_boxes::layout_of)
}

#[cfg(any(test, feature = "test-support"))]
fn focus_node<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, crate::bindings::convert::Flag) -> JsResult<()> {
    move |ctx, JsNodeId(node_id), prevent_scroll| {
        host.require_node(&ctx, node_id)?;
        host.document.with_mut(
            |document, (node_id, scroll)| document.request_focus(node_id, scroll),
            (node_id, prevent_scroll.0.flatten() != Some(true)),
        );
        Ok(())
    }
}

#[cfg(any(test, feature = "test-support"))]
fn blur_node(host: Rc<Host>) -> impl Fn(JsNodeId) {
    move |JsNodeId(node_id)| {
        host.document.with_mut(DocumentState::request_blur, node_id);
    }
}

/// The id of the active element of the document `id`; `null` for a node that is no document or
/// a document with neither a focused node, a body element nor a document element.
fn active_element<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node_id)| {
        host.require_node(&ctx, node_id)?;
        let active = host.document.with(DocumentState::active_element, node_id);
        or_null(&ctx, active)
    }
}

/// The `focusVisible` and `preventScroll` members of the first argument of `focus`, read in that
/// order. `focusVisible` is `None` when it is `undefined`.
fn focus_options<'js>(ctx: &Ctx<'js>, args: &[Value<'js>]) -> JsResult<(Option<bool>, bool)> {
    let visible = option_of(ctx, args.first(), "focusVisible")?;
    let visible = if visible.is_undefined() {
        None
    } else {
        Some(Coerced::<bool>::from_js(ctx, visible)?.0)
    };
    let prevent = option_of(ctx, args.first(), "preventScroll")?;
    Ok((visible, Coerced::<bool>::from_js(ctx, prevent)?.0))
}

/// Defines `focus` and `blur` on `proto`.
fn define_focus<'js>(ctx: &Ctx<'js>, proto: &Object<'js>, host: &Rc<Host>) -> JsResult<()> {
    method(
        ctx,
        proto,
        host,
        "focus",
        0,
        &HTML_OR_SVG,
        |ctx, host, id, _, args| {
            let (visible, prevent) = focus_options(ctx, args)?;
            host.document.with_mut(
                |document, (id, visible, prevent): (_, Option<bool>, bool)| {
                    if document.tree().is_connected(id) {
                        match visible {
                            Some(visible) => {
                                document.request_focus_visible(id, !prevent, visible);
                            }
                            None => document.request_focus(id, !prevent),
                        }
                    }
                },
                (id, visible, prevent),
            );
            Ok(())
        },
    )?;
    method(
        ctx,
        proto,
        host,
        "blur",
        0,
        &HTML_OR_SVG,
        |_, host, id, _, _| {
            if host.exists(id) {
                host.document.with_mut(DocumentState::request_blur, id);
            }
            Ok(())
        },
    )
}

/// Defines `click` on the prototype of `HTMLElement`, and `focus` and `blur` on it and on the
/// foreign element.
pub(crate) fn install(ctx: &Ctx<'_>, host: &Rc<Host>) -> JsResult<()> {
    let proto = &required_prototype(ctx, "HTMLElement")?;
    method(
        ctx,
        proto,
        host,
        "click",
        0,
        &HTML_ELEMENT,
        |ctx, host, id, _, _| {
            if host.exists(id) {
                crate::event::click(ctx, host, id);
            }
            Ok(())
        },
    )?;
    define_focus(ctx, proto, host)?;
    define_focus(ctx, &required_prototype(ctx, "ForeignElement")?, host)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::bindings::Host;
    use crate::test_support::{engine_with_bindings, error_name};
    use inca_jsenv::Engine;
    use inca_node::AttributeValue;
    use inca_style::MatchFocus;
    use rstest::rstest;
    use std::rc::Rc;

    #[test]
    fn only_focus_attributes_and_display_mark_a_node_for_a_focus_check() {
        let (engine, host) = engine_with_bindings();
        let node: u32 = engine
            .eval("globalThis.n = __inca_native__.createNode('div')[0].__node_id")
            .unwrap();
        assert!(host.take_tab_dirty().is_empty());

        engine
            .eval::<()>(
                r"
                __inca_native__.setAttribute(n, 'label', 'x');
                __inca_native__.removeAttribute(n, 'label');
                __inca_native__.setStyle(n, 'width', 5);
                __inca_native__.removeStyle(n, 'width');
                ",
            )
            .unwrap();
        assert!(host.take_tab_dirty().is_empty());

        // A subtree check queues only nodes that have a tabindex.
        for call in [
            "setAttribute(n, 'tabindex', '0')",
            "setAttribute(n, 'tabIndex', 0)",
            "setAttribute(n, 'disabled', true)",
            "removeAttribute(n, 'disabled')",
            "setStyle(n, 'display', 'none')",
            "removeStyle(n, 'display')",
            "setAttribute(n, 'hidden', true)",
            "removeAttribute(n, 'hidden')",
            "setAttribute(n, 'inert', true)",
            "removeAttribute(n, 'inert')",
            "removeAttribute(n, 'TABINDEX')",
        ] {
            engine
                .eval::<()>(&format!("__inca_native__.{call}"))
                .unwrap();
            assert!(host.take_tab_dirty().contains(&node), "{call}");
        }
        engine
            .eval::<()>("__inca_native__.setAttribute(n, 'tabIndex', 1)")
            .unwrap();
        host.document.with(
            |document, node| {
                let attrs = document.tree().get(node).unwrap().attributes();
                assert_eq!(attrs.get("tabindex"), Some(&AttributeValue::Number(1.0)));
                assert!(!attrs.contains_key("tabIndex"));
            },
            node,
        );
    }

    #[test]
    fn active_element_follows_focus_node_and_blur_node() {
        let (engine, _host) = engine_with_bindings();

        let flags: Vec<bool> = engine
            .eval(
                r"
                const n = __inca_native__;
                const doc = n.documentNodeId();
                const body = n.bodyElement(doc);
                const node = n.createNode('div')[0].__node_id;
                const other = n.createNode('div')[0].__node_id;
                const plain = n.createNode('div')[0].__node_id;
                for (const id of [node, other, plain]) {
                    n.appendChild(body, id);
                }
                n.setAttribute(node, 'tabindex', 0);
                n.setAttribute(other, 'tabindex', 0);
                const before = n.activeElement(doc) === body;
                n.focusNode(plain);
                const plainSkipped = n.activeElement(doc) === body;
                n.focusNode(node);
                const focused = n.activeElement(doc) === node;
                n.blurNode(other);
                const kept = n.activeElement(doc) === node;
                n.blurNode(node);
                [before, plainSkipped, focused, kept, n.activeElement(doc) === body];
                ",
            )
            .unwrap();

        assert_eq!(flags, [true; 5]);
    }

    #[test]
    fn active_element_of_an_unknown_id_throws_type_error() {
        let (engine, _host) = engine_with_bindings();

        assert_eq!(
            error_name(&engine, "__inca_native__.activeElement(999)"),
            "TypeError"
        );
    }

    #[test]
    fn active_element_of_an_element_id_is_null() {
        let (engine, _host) = engine_with_bindings();

        let is_null: bool = engine
            .eval(
                r"
                const n = __inca_native__;
                n.activeElement(n.bodyElement(n.documentNodeId())) === null;
                ",
            )
            .unwrap();

        assert!(is_null);
    }

    #[test]
    fn active_element_falls_back_to_body_then_html_then_null() {
        let (engine, _host) = engine_with_bindings();

        let flags: Vec<bool> = engine
            .eval(
                r"
                const n = __inca_native__;
                const doc = n.documentNodeId();
                const html = n.linkedNode(doc, 'first', true);
                const body = n.bodyElement(doc);
                const withBody = n.activeElement(doc) === body;
                n.removeChild(html, body);
                const withHtml = n.activeElement(doc) === html;
                n.removeChild(doc, html);
                [withBody, withHtml, n.activeElement(doc) === null];
                ",
            )
            .unwrap();

        assert_eq!(flags, [true; 3]);
    }

    #[test]
    fn active_element_of_a_copied_document_is_its_body_while_a_node_has_focus() {
        let (engine, _host) = engine_with_bindings();

        let flags: Vec<bool> = engine
            .eval(
                r"
                const n = __inca_native__;
                const doc = n.documentNodeId();
                const button = n.createNode('button')[0].__node_id;
                n.appendChild(n.bodyElement(doc), button);
                n.focusNode(button);
                const copy = n.cloneNode(doc, true)[0].__node_id;
                const copiedBody = n.bodyElement(copy);
                [
                    n.activeElement(doc) === button,
                    copiedBody !== n.bodyElement(doc),
                    n.activeElement(copy) === copiedBody,
                ];
                ",
            )
            .unwrap();

        assert_eq!(flags, [true; 3]);
    }

    #[test]
    fn focus_node_on_an_unknown_node_throws_type_error() {
        let (engine, _host) = engine_with_bindings();

        let caught: bool = engine
            .eval(
                r"
                let caught = false;
                try {
                    __inca_native__.focusNode(999);
                } catch (e) {
                    caught = e instanceof TypeError;
                }
                caught;
                ",
            )
            .unwrap();

        assert!(caught);
    }

    #[test]
    fn blur_node_ignores_an_unknown_node() {
        let (engine, _host) = engine_with_bindings();

        engine.eval::<()>("__inca_native__.blurNode(999);").unwrap();
    }

    /// An engine with the global `el`, a `div` the tree has and that has no parent.
    fn with_loose_node() -> (Engine, Rc<Host>) {
        let (engine, host) = engine_with_bindings();
        engine
            .eval::<()>(
                r"
                globalThis.id = __inca_native__.createNode('div')[0].__node_id;
                globalThis.el = __inca_native__.nodeHandle(id)[0];
                ",
            )
            .unwrap();
        (engine, host)
    }

    #[test]
    fn blur_of_a_node_the_tree_has_queues_a_request() {
        let (engine, host) = with_loose_node();
        assert!(!host.has_queued_focus_work());

        engine.eval::<()>("el.blur()").unwrap();

        assert!(host.has_queued_focus_work());
    }

    #[test]
    fn blur_of_a_freed_node_queues_nothing() {
        let (engine, host) = with_loose_node();
        engine
            .eval::<()>("__inca_native__.destroyNode(id)")
            .unwrap();

        engine.eval::<()>("el.blur()").unwrap();

        assert!(!host.has_queued_focus_work());
    }

    #[rstest]
    #[case::detached("undefined")]
    #[case::freed("__inca_native__.destroyNode(id)")]
    fn focus_of_a_node_that_is_not_connected_queues_nothing(#[case] setup: &str) {
        let (engine, host) = with_loose_node();
        engine.eval::<()>(setup).unwrap();

        engine.eval::<()>("el.focus()").unwrap();

        assert!(!host.has_queued_focus_work());
    }

    /// An engine with the global `el`, a connected `button` that has a `tabindex`.
    fn with_connected_button() -> (Engine, Rc<Host>) {
        let (engine, host) = engine_with_bindings();
        engine
            .eval::<()>(
                r"
                const n = __inca_native__;
                const id = n.createNode('button')[0].__node_id;
                n.setAttribute(id, 'tabindex', 0);
                n.appendChild(n.bodyElement(n.documentNodeId()), id);
                globalThis.el = n.nodeHandle(id)[0];
                ",
            )
            .unwrap();
        (engine, host)
    }

    fn queried_indication(host: &Rc<Host>) -> Option<bool> {
        match host
            .document
            .with(|document, ()| document.query_focus(), ())
        {
            MatchFocus::Given(Some(_), indicated) => Some(indicated),
            _ => None,
        }
    }

    #[rstest]
    #[case::omitted("el.focus()")]
    #[case::undefined("el.focus({ focusVisible: undefined })")]
    fn focus_without_focus_visible_indicates_with_no_input_yet(#[case] call: &str) {
        let (engine, host) = with_connected_button();

        engine.eval::<()>(call).unwrap();

        assert_eq!(queried_indication(&host), Some(true));
    }

    #[test]
    fn focus_reads_focus_visible_before_prevent_scroll() {
        let (engine, _host) = with_connected_button();

        let order: Vec<String> = engine
            .eval(
                r"
                const read = [];
                el.focus({
                    get focusVisible() {
                        read.push('focusVisible');
                    },
                    get preventScroll() {
                        read.push('preventScroll');
                    },
                });
                read;
                ",
            )
            .unwrap();

        assert_eq!(order, ["focusVisible", "preventScroll"]);
    }

    #[test]
    fn focus_throws_from_focus_visible_before_reading_prevent_scroll() {
        let (engine, _host) = with_connected_button();

        let read: Vec<String> = engine
            .eval(
                r"
                const read = [];
                try {
                    el.focus({
                        get focusVisible() {
                            throw new Error('x');
                        },
                        get preventScroll() {
                            read.push('preventScroll');
                        },
                    });
                } catch (e) {
                    read.push(e.message);
                }
                read;
                ",
            )
            .unwrap();

        assert_eq!(read, ["x"]);
    }

    #[rstest]
    #[case::omitted("el.focus()", 1)]
    #[case::false_("el.focus({ preventScroll: false })", 1)]
    #[case::true_("el.focus({ preventScroll: true })", 0)]
    fn focus_reveals_the_node_unless_it_prevents_scroll(#[case] call: &str, #[case] fresh: usize) {
        let (engine, host) = with_connected_button();

        let id: u32 = engine.eval("el.__node_id").unwrap();
        engine.eval::<()>(call).unwrap();
        let nodes: Vec<u32> = host.document.with_mut(
            |document, ()| {
                let _plan = document.plan_focus_frame();
                document
                    .take_reveals()
                    .fresh
                    .iter()
                    .map(|reveal| reveal.node)
                    .collect()
            },
            (),
        );
        assert_eq!(nodes, vec![id; fresh]);
    }

    #[test]
    fn click_of_a_never_inserted_element_runs_its_listener() {
        let (engine, _host) = engine_with_bindings();

        engine
            .eval::<()>(
                r"
                const n = __inca_native__;
                const id = n.createNode('div')[0].__node_id;
                globalThis.clicks = 0;
                __inca_test_add__(
                    id,
                    'click',
                    () => {
                        clicks++;
                    },
                    false,
                    false,
                );
                n.nodeHandle(id)[0].click();
                ",
            )
            .unwrap();

        assert_eq!(engine.eval::<u32>("clicks").unwrap(), 1);
    }
}
