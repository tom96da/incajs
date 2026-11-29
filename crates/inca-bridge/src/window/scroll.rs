// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The viewport scroll members of `Window`: `scrollX`, `scrollY`, `pageXOffset`, `pageYOffset`,
//! `scroll`, `scrollTo` and `scrollBy`. The viewport is the scroll state of the document element,
//! so each member reads or moves that element. Without a document element a read gives `0` and a
//! move does nothing.

use std::rc::Rc;

use rquickjs::object::Property;
use rquickjs::{Ctx, Object, Result as JsResult, Value};

use inca_jsenv::class::{define_this_accessor, define_this_method, receiver};
use inca_jsenv::{required_prototype, settle};
use inca_node::NodeId;

use super::handle::WindowInstance;
use crate::bindings::Host;
use crate::bindings::convert::scroll_to_options;
use crate::bindings::members::Shared;
use crate::element::{connected_scroll, move_scroll};

/// The document element, read in a borrow that ends before the caller borrows the document again.
fn document_element(host: &Host) -> Option<NodeId> {
    host.document.borrow().tree().document_element()
}

/// Defines the scroll offset accessor `key`, which reads the axis `axis` of the viewport. A write
/// defines an own data property on the window and scrolls nothing.
fn offset<'js>(
    ctx: &Ctx<'js>,
    proto: &Object<'js>,
    host: &Shared,
    key: &'static str,
    axis: usize,
) -> JsResult<()> {
    let host = Rc::clone(host);
    define_this_accessor(
        ctx,
        proto,
        key,
        move |ctx, this: Value<'js>| {
            receiver::<WindowInstance>(ctx, &this)?;
            let scroll = document_element(&host).and_then(|html| connected_scroll(&host, html));
            Ok(scroll.map_or(0.0, |s| s[axis]))
        },
        move |ctx, this: Value<'js>, value: Value<'js>| {
            receiver::<WindowInstance>(ctx, &this)?.into_inner().prop(
                key,
                Property::from(value).writable().enumerable().configurable(),
            )
        },
    )
}

/// Defines the scroll method `name`, which moves the viewport to the converted arguments, added
/// to the current offset for a `relative` move. It returns a promise that a bad receiver or
/// argument rejects.
fn move_method<'js>(
    ctx: &Ctx<'js>,
    proto: &Object<'js>,
    host: &Shared,
    name: &str,
    relative: bool,
) -> JsResult<()> {
    let host = Rc::clone(host);
    define_this_method(ctx, proto, name, 0, move |ctx, this, args| {
        settle(ctx, || {
            receiver::<WindowInstance>(ctx, &this)?;
            let target = scroll_to_options(ctx, args)?;
            if let Some(html) = document_element(&host) {
                move_scroll(&host, html, target, relative);
            }
            Ok(())
        })
    })
    .map(drop)
}

/// Defines the viewport scroll members on the stored prototype of `Window`.
pub(crate) fn install(ctx: &Ctx<'_>, host: &Rc<Host>) -> JsResult<()> {
    let proto = required_prototype(ctx, "Window")?;
    for (key, axis) in [
        ("scrollX", 0),
        ("scrollY", 1),
        ("pageXOffset", 0),
        ("pageYOffset", 1),
    ] {
        offset(ctx, &proto, host, key, axis)?;
    }
    move_method(ctx, &proto, host, "scroll", false)?;
    move_method(ctx, &proto, host, "scrollTo", false)?;
    move_method(ctx, &proto, host, "scrollBy", true)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::cell::RefCell;
    use std::rc::Rc;

    use rstest::rstest;
    use serde_json::json;

    use inca_jsenv::Engine;
    use inca_node::NodeId;

    use crate::test_support::{TestView, engine_with_view};
    use crate::tests::{read, settled};

    /// An engine with the globals `w`, the window handle, and `html`, the document element, whose
    /// viewport is at `at` with a largest offset of `100` on each axis.
    fn viewport_at(at: (f32, f32)) -> (Engine, Rc<RefCell<TestView>>, NodeId) {
        let (engine, host, view) = engine_with_view();
        let html = host.document.borrow().tree().document_element().unwrap();
        engine
            .eval::<()>(&format!(
                r"
                const n = __inca_native__;
                globalThis.w = n.windowHandle();
                globalThis.html = n.nodeHandle({html})[0];
                "
            ))
            .unwrap();
        view.borrow_mut().max.insert(html, (100.0, 100.0));
        view.borrow().offsets.borrow_mut().insert(html, at);
        (engine, view, html)
    }

    /// [`viewport_at`] after the document element was removed from the document, with its offset
    /// still at `at`.
    fn without_document_element(at: (f32, f32)) -> (Engine, Rc<RefCell<TestView>>, NodeId) {
        let (engine, view, html) = viewport_at(at);
        engine
            .eval::<()>(&format!(
                "__inca_native__.removeChild(__inca_native__.documentNodeId(), {html})"
            ))
            .unwrap();
        view.borrow().offsets.borrow_mut().insert(html, at);
        (engine, view, html)
    }

    /// The offset the last scroll write left on the node `id`.
    fn offset(view: &Rc<RefCell<TestView>>, id: NodeId) -> (f32, f32) {
        view.borrow()
            .offsets
            .borrow()
            .get(&id)
            .copied()
            .unwrap_or_default()
    }

    #[rstest]
    #[case::html_scroll_top("html.scrollTop = 7", json!([3, 7, 3, 7]))]
    #[case::window_scroll_to("w.scrollTo(5, 7)", json!([5, 7, 5, 7]))]
    fn window_scroll_x_and_y_read_the_offset_of_the_document_element(
        #[case] write: &str,
        #[case] want: serde_json::Value,
    ) {
        let (engine, _view, _html) = viewport_at((3.0, 4.0));

        engine.eval::<()>(write).unwrap();

        assert_eq!(
            read(
                &engine,
                "[w.scrollX, w.scrollY, html.scrollLeft, html.scrollTop]"
            ),
            want
        );
    }

    #[test]
    fn page_offsets_read_what_scroll_x_and_y_read() {
        let (engine, _view, _html) = viewport_at((3.0, 7.0));

        assert_eq!(
            read(&engine, "[w.pageXOffset, w.pageYOffset]"),
            json!([3, 7])
        );
    }

    #[test]
    fn window_offsets_read_zero_without_a_document_element() {
        let (engine, _view, _html) = without_document_element((3.0, 7.0));

        assert_eq!(
            read(
                &engine,
                "[w.scrollX, w.scrollY, w.pageXOffset, w.pageYOffset]"
            ),
            json!([0, 0, 0, 0])
        );
    }

    #[rstest]
    #[case::scroll_y("scrollY")]
    #[case::page_y_offset("pageYOffset")]
    fn an_offset_write_on_the_window_shadows_the_getter(#[case] key: &str) {
        let (engine, view, html) = viewport_at((0.0, 0.0));

        let got = read(
            &engine,
            &format!(
                r"
                (() => {{
                    w.{key} = 5;
                    const d = Object.getOwnPropertyDescriptor(w, '{key}');
                    return [d.value, d.writable, d.enumerable, d.configurable, w.{key}];
                }})()
                "
            ),
        );

        assert_eq!(got, json!([5, true, true, true, 5]));
        assert_eq!(offset(&view, html), (0.0, 0.0));
    }

    #[rstest]
    #[case::numbers("w.scrollTo(5, 7)", (5.0, 7.0))]
    #[case::scroll_numbers("w.scroll(5, 7)", (5.0, 7.0))]
    #[case::top_only("w.scrollTo({ top: 9 })", (3.0, 9.0))]
    #[case::no_argument("w.scrollTo()", (3.0, 4.0))]
    #[case::undefined("w.scrollTo(undefined)", (3.0, 4.0))]
    #[case::null("w.scrollTo(null)", (3.0, 4.0))]
    #[case::function("w.scrollTo(() => {})", (3.0, 4.0))]
    #[case::three_numbers("w.scrollTo(1, 2, 3)", (1.0, 2.0))]
    #[case::object_and_number("w.scrollTo({ left: 1 }, 5)", (0.0, 5.0))]
    #[case::smooth("w.scrollTo({ top: 9, behavior: 'smooth' })", (3.0, 9.0))]
    #[case::non_finite("w.scrollTo(NaN, Infinity)", (0.0, 0.0))]
    #[case::negative("w.scrollTo(0, -5)", (0.0, 0.0))]
    fn window_scroll_to_moves_the_viewport_to_its_converted_arguments(
        #[case] call: &str,
        #[case] want: (f32, f32),
    ) {
        let (engine, view, html) = viewport_at((3.0, 4.0));

        engine.eval::<()>(call).unwrap();

        assert_eq!(offset(&view, html), want);
    }

    #[rstest]
    #[case::numbers("w.scrollBy(2, 3)", (5.0, 13.0))]
    #[case::left_only("w.scrollBy({ left: 1 })", (4.0, 10.0))]
    #[case::negative_amount("w.scrollBy(0, -5)", (3.0, 5.0))]
    #[case::negative_sum("w.scrollBy({ top: -50 })", (3.0, 0.0))]
    fn window_scroll_by_moves_to_the_clamped_sum(#[case] call: &str, #[case] want: (f32, f32)) {
        let (engine, view, html) = viewport_at((3.0, 10.0));

        engine.eval::<()>(call).unwrap();

        assert_eq!(offset(&view, html), want);
    }

    #[rstest]
    #[case::one_number("w.scrollTo(5)")]
    #[case::string("w.scrollTo('a')")]
    #[case::boolean("w.scrollTo(true)")]
    #[case::scroll_by_one_number("w.scrollBy(5)")]
    #[case::bad_behavior_of_scroll("w.scroll({ top: 9, behavior: 'bogus' })")]
    #[case::bad_behavior_of_scroll_to("w.scrollTo({ top: 9, behavior: 'bogus' })")]
    #[case::bad_behavior_of_scroll_by("w.scrollBy({ top: 9, behavior: 'bogus' })")]
    #[case::other_receiver("Window.prototype.scrollTo.call({}, 5, 7)")]
    fn a_window_scroll_call_with_a_bad_argument_or_receiver_rejects(#[case] call: &str) {
        let (engine, view, html) = viewport_at((3.0, 4.0));

        assert_eq!(settled(&engine, call), "rejected: TypeError");
        assert_eq!(offset(&view, html), (3.0, 4.0));
    }

    #[rstest]
    #[case::scroll("w.scroll(1, 1)")]
    #[case::scroll_to("w.scrollTo(1, 1)")]
    #[case::scroll_by("w.scrollBy(1, 1)")]
    fn a_window_scroll_method_returns_a_promise_resolved_with_undefined(#[case] call: &str) {
        let (engine, _view, _html) = viewport_at((0.0, 0.0));

        assert_eq!(settled(&engine, call), "resolved: undefined");
    }

    #[test]
    fn window_scroll_to_reads_behavior_before_left_and_top() {
        let (engine, _view, _html) = viewport_at((0.0, 0.0));

        let got = read(
            &engine,
            r"
            (() => {
                const order = [];
                const member = (name, value) => ({
                    get() {
                        order.push(name);
                        return value;
                    },
                    enumerable: true,
                });
                w.scrollTo(Object.defineProperties({}, {
                    top: member('top', 1),
                    left: member('left', 1),
                    behavior: member('behavior', 'auto'),
                }));
                return order;
            })()
            ",
        );

        assert_eq!(got, json!(["behavior", "left", "top"]));
    }

    #[rstest]
    #[case::good("w.scrollTo(5, 7)", "resolved: undefined")]
    #[case::bad("w.scrollTo(5)", "rejected: TypeError")]
    fn a_window_scroll_call_without_a_document_element_moves_nothing(
        #[case] call: &str,
        #[case] outcome: &str,
    ) {
        let (engine, view, html) = without_document_element((3.0, 4.0));

        assert_eq!(settled(&engine, call), outcome);
        assert_eq!(offset(&view, html), (3.0, 4.0));
    }

    #[rstest]
    #[case::scroll_x_get("get", "scrollX")]
    #[case::scroll_y_get("get", "scrollY")]
    #[case::page_x_offset_get("get", "pageXOffset")]
    #[case::page_y_offset_get("get", "pageYOffset")]
    #[case::scroll_x_set("set", "scrollX")]
    #[case::scroll_y_set("set", "scrollY")]
    #[case::page_x_offset_set("set", "pageXOffset")]
    #[case::page_y_offset_set("set", "pageYOffset")]
    fn a_window_offset_on_another_receiver_throws(#[case] half: &str, #[case] key: &str) {
        let (engine, _view, _html) = viewport_at((0.0, 0.0));

        let got = read(
            &engine,
            &format!(
                r"
                (() => {{
                    const o = {{}};
                    const f = Object.getOwnPropertyDescriptor(Window.prototype, '{key}').{half};
                    try {{
                        f.call(o, 5);
                    }} catch (e) {{
                        return [e.name, e.message, Reflect.ownKeys(o).length];
                    }}
                    return ['none'];
                }})()
                "
            ),
        );

        assert_eq!(
            got,
            json!([
                "TypeError",
                "the receiver is not a Window. call the method on an instance",
                0
            ])
        );
    }
}
