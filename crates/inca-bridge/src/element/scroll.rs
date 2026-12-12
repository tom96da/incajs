// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scroll of an element: the natives that read, move and reveal its scroll offset, and the
//! members that read and write it and its scroll methods. A member of a node that is not connected
//! reads `0` and ignores a write.

use super::layout_boxes::{client_height, client_width, rounded};
use crate::bindings::Host;
use crate::bindings::Natives;
use crate::bindings::convert::{
    JsAlign, JsNodeId, existing_node, or_null, scroll_into_view_options, scroll_to_options,
};
use crate::bindings::members::{Shared, accessor, getter, promise_method};
use crate::node::handle::ELEMENT;
use inca_document::ScrollRange;
use inca_document::geometry::Align;
use inca_node::NodeId;
use inca_style::is_scroll_container;
use rquickjs::convert::Coerced;
use rquickjs::{Ctx, FromJs, Object, Result as JsResult, Value};
use std::rc::Rc;

pub(crate) fn install_scroll(n: &Natives<'_, '_>) -> JsResult<()> {
    n.set("scrollOf", scroll_of)?;
    n.set("scrollNode", scroll_node)?;
    n.set("scrollIntoViewNode", scroll_into_view_node)
}

fn scroll_of<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node_id)| {
        existing_node(&ctx, host.document.borrow().tree(), node_id)?;
        let rect = node_scroll(&host, node_id);
        or_null(&ctx, rect.as_ref().map(<[f64; 4]>::as_slice))
    }
}

fn scroll_node<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, Option<f64>, Option<f64>) -> JsResult<()> {
    move |ctx, JsNodeId(node_id), left, top| {
        existing_node(&ctx, host.document.borrow().tree(), node_id)?;
        scroll_to(&host, node_id, left, top);
        Ok(())
    }
}

fn scroll_into_view_node<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, JsAlign, JsAlign) -> JsResult<()> {
    move |ctx, JsNodeId(node_id), JsAlign(block), JsAlign(inline)| {
        existing_node(&ctx, host.document.borrow().tree(), node_id)?;
        scroll_into_view(&host, node_id, block, inline);
        Ok(())
    }
}

/// The scroll offset of the node `id` and its maximum as of the last drawn frame: `left`, `top`,
/// `max left` and `max top`. A node that scrolls nothing has none.
fn node_scroll(host: &Host, id: NodeId) -> Option<[f64; 4]> {
    let document = host.document.borrow();
    is_scroll_container(document.tree(), document.style(), id).then(|| {
        let ScrollRange { offset, max } = host.window.borrow().scroll_range(id);
        [offset.0, offset.1, max.0, max.1].map(f64::from)
    })
}

/// Moves the scroll offset of the node `id` on the given axes. A negative value counts as `0`.
fn scroll_to(host: &Host, id: NodeId, left: Option<f64>, top: Option<f64>) {
    let document = host.document.borrow();
    if is_scroll_container(document.tree(), document.style(), id) {
        host.window
            .borrow()
            .scroll_to(document.tree(), id, left, top);
    }
}

/// Reveals the node `id` now, or at the next frame when it has no box yet.
fn scroll_into_view(host: &Host, id: NodeId, block: Align, inline: Align) {
    if !host.reveal(id, block, inline) {
        host.document.borrow_mut().queue_reveal(id, block, inline);
    }
}

/// The scroll state of the node `id`, `None` for a node that is not connected or scrolls nothing.
pub(crate) fn connected_scroll(host: &Shared, id: NodeId) -> Option<[f64; 4]> {
    let connected = host.document.borrow().tree().is_connected(id);
    connected.then(|| node_scroll(host, id)).flatten()
}

/// Moves the scroll offset of the node `id` to the converted `target`, added to the current offset
/// for a `relative` move. A node that is not connected does not move.
pub(crate) fn move_scroll(
    host: &Shared,
    id: NodeId,
    target: (Option<f64>, Option<f64>),
    relative: bool,
) {
    if !host.document.borrow().tree().is_connected(id) {
        return;
    }
    let (left, top) = if relative {
        let [left, top, ..] = connected_scroll(host, id).unwrap_or([0.0; 4]);
        (target.0.map(|x| left + x), target.1.map(|y| top + y))
    } else {
        target
    };
    scroll_to(host, id, left, top);
}

/// Moves one axis of the node `id` to `value`, converted to a number with a non-finite one as `0`.
fn move_axis<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    id: NodeId,
    value: Value<'js>,
    vertical: bool,
) -> JsResult<()> {
    let Coerced(amount) = Coerced::<f64>::from_js(ctx, value)?;
    let amount = Some(if amount.is_finite() { amount } else { 0.0 });
    move_scroll(
        host,
        id,
        if vertical {
            (None, amount)
        } else {
            (amount, None)
        },
        false,
    );
    Ok(())
}

/// Defines the scroll members on `proto`, the prototype of `Element`.
pub(super) fn install<'js>(ctx: &Ctx<'js>, proto: &Object<'js>, host: &Rc<Host>) -> JsResult<()> {
    accessor(
        ctx,
        proto,
        host,
        "scrollLeft",
        &ELEMENT,
        |_, host, id, _| Ok(connected_scroll(host, id).map_or(0.0, |s| s[0])),
        |ctx, host, id, _, value| move_axis(ctx, host, id, value, false),
    )?;
    accessor(
        ctx,
        proto,
        host,
        "scrollTop",
        &ELEMENT,
        |_, host, id, _| Ok(connected_scroll(host, id).map_or(0.0, |s| s[1])),
        |ctx, host, id, _, value| move_axis(ctx, host, id, value, true),
    )?;
    getter(
        ctx,
        proto,
        host,
        "scrollWidth",
        &ELEMENT,
        |_, host, id, _| {
            Ok(client_width(host, id) + connected_scroll(host, id).map_or(0.0, |s| rounded(s[2])))
        },
    )?;
    getter(
        ctx,
        proto,
        host,
        "scrollHeight",
        &ELEMENT,
        |_, host, id, _| {
            Ok(client_height(host, id) + connected_scroll(host, id).map_or(0.0, |s| rounded(s[3])))
        },
    )?;
    for (name, relative) in [("scroll", false), ("scrollTo", false), ("scrollBy", true)] {
        promise_method(
            ctx,
            proto,
            host,
            name,
            0,
            &ELEMENT,
            move |ctx, host, id, _, args| {
                move_scroll(host, id, scroll_to_options(ctx, args)?, relative);
                Ok(())
            },
        )?;
    }
    promise_method(
        ctx,
        proto,
        host,
        "scrollIntoView",
        0,
        &ELEMENT,
        |ctx, host, id, _, args| {
            let (block, inline) = scroll_into_view_options(ctx, args.first())?;
            if host.document.borrow().tree().is_connected(id) {
                scroll_into_view(host, id, block, inline);
            }
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::bindings::Host;
    use crate::test_support::TestView;
    use crate::test_support::{engine_with_bindings, engine_with_view, error_name};
    use crate::tests::{settled, with_box_view};
    use inca_document::geometry::Align;
    use rstest::rstest;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn scroll_of_and_scroll_node_raise_type_error_for_an_unknown_node() {
        let (engine, _host) = engine_with_bindings();

        let caught: Vec<bool> = engine
            .eval(
                r"
                const caught = (f) => { try { f(); } catch (e) { return e instanceof TypeError; } return false; };
                [caught(() => __inca_native__.scrollOf(999)), caught(() => __inca_native__.scrollNode(999, 1, 1))];
                ",
            )
            .unwrap();

        assert_eq!(caught, [true, true]);
    }

    #[test]
    fn scroll_into_view_node_throws_for_an_unknown_node_and_an_unknown_alignment() {
        let (engine, _host) = engine_with_bindings();

        let caught: Vec<bool> = engine
            .eval(
                r"
                const caught = (f) => { try { f(); } catch (e) { return e instanceof TypeError; } return false; };
                const n = __inca_native__;
                const node = n.createNode('div')[0].__node_id;
                [
                    caught(() => n.scrollIntoViewNode(999, 'start', 'start')),
                    caught(() => n.scrollIntoViewNode(node, 'middle', 'start')),
                    caught(() => n.scrollIntoViewNode(node, 'start', 'middle')),
                    caught(() => n.scrollIntoViewNode(node, 'start', 'nearest')),
                ];
                ",
            )
            .unwrap();

        assert_eq!(caught, [true, true, true, false]);
    }

    /// The `scrollIntoView` calls the document queued for the next frame.
    fn queued(host: &Host) -> Vec<(u32, Align, Align)> {
        host.document
            .borrow_mut()
            .take_reveals()
            .fresh
            .iter()
            .map(|reveal| (reveal.node, reveal.block, reveal.inline))
            .collect()
    }

    /// The offset the last scroll write left on the node `id`.
    fn offset(view: &Rc<RefCell<TestView>>, id: u32) -> (f32, f32) {
        view.borrow()
            .offsets
            .borrow()
            .get(&id)
            .copied()
            .unwrap_or_default()
    }

    #[rstest]
    #[case::freed("__inca_native__.destroyNode(id)")]
    #[case::detached(DETACH)]
    fn a_scroll_write_to_a_node_without_a_box_changes_nothing(#[case] remove: &str) {
        let (engine, _host, view, id) = with_box_view([0.0; 9]);
        engine.eval::<()>(remove).unwrap();

        engine
            .eval::<()>(
                r"
                el.scrollTop = 5;
                el.scrollLeft = 5;
                el.scrollTo(1, 1);
                el.scrollBy(1, 1);
                ",
            )
            .unwrap();

        assert_eq!(offset(&view, id), (0.0, 0.0));
    }

    #[rstest]
    #[case::freed("__inca_native__.destroyNode(id)")]
    #[case::detached(DETACH)]
    fn a_scroll_into_view_of_a_node_without_a_box_waits_for_nothing(#[case] remove: &str) {
        let (engine, host, view, id) = with_box_view([0.0; 9]);
        engine.eval::<()>(remove).unwrap();
        view.borrow_mut().boxes.remove(&id);

        engine.eval::<()>("el.scrollIntoView()").unwrap();

        assert_eq!(queued(&host), []);
    }

    #[test]
    fn scroll_to_moves_the_offset_with_numbers_and_with_options() {
        let (engine, _host, view, id) = with_box_view([0.0; 9]);
        let offset = || offset(&view, id);

        engine.eval::<()>("el.scrollTo(5, 7)").unwrap();
        assert_eq!(offset(), (5.0, 7.0));
        engine.eval::<()>("el.scrollTo({ top: 9 })").unwrap();
        assert_eq!(offset(), (5.0, 9.0));
        engine
            .eval::<()>(
                r"
                el.scrollTop = 2;
                el.scrollLeft = 3;
                ",
            )
            .unwrap();
        assert_eq!(offset(), (3.0, 2.0));
        engine.eval::<()>("el.scrollTo(NaN, Infinity)").unwrap();
        assert_eq!(offset(), (0.0, 0.0));
    }

    #[rstest]
    #[case::left("el.scrollLeft", 3.0)]
    #[case::top("el.scrollTop", 4.0)]
    fn a_scroll_offset_getter_reads_the_offset_of_the_drawn_frame(
        #[case] read: &str,
        #[case] want: f64,
    ) {
        let (engine, _host, view, id) = with_box_view([0.0; 9]);
        view.borrow_mut().max.insert(id, (50.0, 50.0));
        view.borrow().offsets.borrow_mut().insert(id, (3.0, 4.0));

        assert_eq!(engine.eval::<f64>(read).unwrap(), want);
    }

    // The client size is the box minus the border and the gutter: 100 - 2 * 2 - 5 and
    // 80 - 2 * 2 - 3.
    #[rstest]
    #[case::width("el.scrollWidth", 91.0 + 40.0)]
    #[case::height("el.scrollHeight", 73.0 + 21.0)]
    fn a_scroll_size_getter_adds_the_rounded_maximum_offset_to_the_client_size(
        #[case] read: &str,
        #[case] want: f64,
    ) {
        let (engine, _host, view, id) =
            with_box_view([0.0, 0.0, 100.0, 80.0, 2.0, 0.0, 0.0, 5.0, 3.0]);
        view.borrow_mut().max.insert(id, (40.4, 20.5));

        assert_eq!(engine.eval::<f64>(read).unwrap(), want);
    }

    #[test]
    fn scroll_by_adds_to_the_current_offset() {
        let (engine, _host, view, id) = with_box_view([0.0; 9]);
        engine.eval::<()>("el.scrollBy(2, 3)").unwrap();
        let first = offset(&view, id);
        engine.eval::<()>("el.scrollBy({ left: 1 })").unwrap();
        let second = offset(&view, id);

        // The maximum offset is zero here, so the base is the clamped offset 0.
        assert_eq!((first.0, first.1, second.0), (2.0, 3.0, 1.0));
    }

    #[rstest]
    #[case::default("el.scrollIntoView()", Align::Start, Align::Nearest)]
    #[case::true_value("el.scrollIntoView(true)", Align::Start, Align::Nearest)]
    #[case::false_value("el.scrollIntoView(false)", Align::End, Align::Nearest)]
    #[case::zero("el.scrollIntoView(0)", Align::End, Align::Nearest)]
    #[case::null("el.scrollIntoView(null)", Align::Start, Align::Nearest)]
    #[case::empty_options("el.scrollIntoView({})", Align::Start, Align::Nearest)]
    #[case::start_and_end(
        "el.scrollIntoView({ block: 'start', inline: 'end' })",
        Align::Start,
        Align::End
    )]
    #[case::center(
        "el.scrollIntoView({ block: 'center' })",
        Align::Center,
        Align::Nearest
    )]
    #[case::nearest_and_center(
        "el.scrollIntoView({ block: 'nearest', inline: 'center' })",
        Align::Nearest,
        Align::Center
    )]
    fn scroll_into_view_waits_for_a_box_with_the_alignments_asked(
        #[case] call: &str,
        #[case] block: Align,
        #[case] inline: Align,
    ) {
        let (engine, host, view, id) = with_box_view([0.0; 9]);
        view.borrow_mut().boxes.remove(&id);

        engine.eval::<()>(call).unwrap();

        assert_eq!(queued(&host), [(id, block, inline)]);
    }

    #[test]
    fn scroll_into_view_of_a_node_with_a_box_leaves_nothing_waiting() {
        let (engine, host, _view, _id) = with_box_view([0.0; 9]);

        engine.eval::<()>("el.scrollIntoView()").unwrap();

        assert_eq!(queued(&host), []);
    }

    #[test]
    fn a_body_whose_overflow_goes_to_the_viewport_has_no_offset_of_its_own() {
        let (engine, _host, view) = engine_with_view();
        let body: u32 = engine
            .eval(
                r"
                const n = __inca_native__;
                const body = n.bodyElement(n.documentNodeId());
                n.setStyle(body, 'overflow', 'scroll');
                globalThis.el = n.nodeHandle(body)[0];
                body;
                ",
            )
            .unwrap();
        view.borrow_mut().max.insert(body, (50.0, 50.0));
        view.borrow().offsets.borrow_mut().insert(body, (5.0, 5.0));

        let read: Vec<f64> = engine
            .eval(
                r"
                el.scrollTop = 9;
                [el.scrollTop, el.scrollLeft];
                ",
            )
            .unwrap();

        assert_eq!(read, [0.0, 0.0]);
        assert_eq!(offset(&view, body), (5.0, 5.0));
    }

    /// Detaches the node `id` of `with_box_view` from `body`.
    const DETACH: &str = concat!(
        "__inca_native__.removeChild(",
        "__inca_native__.bodyElement(__inca_native__.documentNodeId()), id)"
    );

    #[rstest]
    #[case::scroll("el.scroll(1, 1)")]
    #[case::scroll_to("el.scrollTo(1, 1)")]
    #[case::scroll_by("el.scrollBy(1, 1)")]
    #[case::scroll_into_view("el.scrollIntoView()")]
    fn a_scroll_method_returns_a_promise_resolved_with_undefined(#[case] call: &str) {
        let (engine, _host, _view, _id) = with_box_view([0.0; 9]);

        assert_eq!(settled(&engine, call), "resolved: undefined");
    }

    #[test]
    fn scroll_moves_the_offset_as_scroll_to_does() {
        let (engine, _host, view, id) = with_box_view([0.0; 9]);

        engine.eval::<()>("el.scroll(5, 7)").unwrap();

        assert_eq!(offset(&view, id), (5.0, 7.0));
    }

    #[test]
    fn scroll_to_with_two_arguments_reads_numbers_from_both() {
        let (engine, _host, view, id) = with_box_view([0.0; 9]);

        engine.eval::<()>("el.scrollTo({ left: 1 }, 5)").unwrap();

        assert_eq!(offset(&view, id), (0.0, 5.0));
    }

    #[rstest]
    #[case::one_number("el.scrollTo(5)")]
    #[case::bad_behavior("el.scrollTo({ behavior: 'bogus' })")]
    #[case::other_receiver("__inca_native__.interfacePrototypes().Element.scrollTo.call({})")]
    #[case::other_receiver_of_scroll_into_view(
        "__inca_native__.interfacePrototypes().Element.scrollIntoView.call({})"
    )]
    fn a_scroll_call_with_a_bad_argument_or_receiver_rejects(#[case] call: &str) {
        let (engine, _host, view, id) = with_box_view([0.0; 9]);

        assert_eq!(settled(&engine, call), "rejected: TypeError");
        assert_eq!(offset(&view, id), (0.0, 0.0));
    }

    #[rstest]
    #[case::from_numbers("el.scrollBy(0, -5)", 5.0)]
    #[case::from_options("el.scrollBy({ top: -50 })", 0.0)]
    fn scroll_by_clamps_the_sum_and_not_the_amount(#[case] call: &str, #[case] top: f32) {
        let (engine, _host, view, id) = with_box_view([0.0; 9]);
        view.borrow_mut().max.insert(id, (50.0, 50.0));
        view.borrow().offsets.borrow_mut().insert(id, (0.0, 10.0));

        engine.eval::<()>(call).unwrap();

        assert_eq!(offset(&view, id), (0.0, top));
    }

    #[rstest]
    #[case::one_number("el.scrollTo(5)", "rejected: TypeError")]
    #[case::bad_behavior("el.scrollBy({ behavior: 'bogus' })", "rejected: TypeError")]
    #[case::two_numbers("el.scrollTo(5, 7)", "resolved: undefined")]
    fn a_scroll_call_on_a_node_that_is_not_connected_converts_first(
        #[case] call: &str,
        #[case] outcome: &str,
    ) {
        let (engine, ..) = with_box_view([0.0; 9]);
        engine.eval::<()>(DETACH).unwrap();

        assert_eq!(settled(&engine, call), outcome);
    }

    #[rstest]
    #[case::top_string("el.scrollTop = '7'", (3.0, 7.0))]
    #[case::left_nan("el.scrollLeft = NaN", (0.0, 4.0))]
    fn a_scroll_setter_moves_its_axis_to_the_converted_value(
        #[case] write: &str,
        #[case] want: (f32, f32),
    ) {
        let (engine, _host, view, id) = with_box_view([0.0; 9]);
        view.borrow_mut().max.insert(id, (50.0, 50.0));
        view.borrow().offsets.borrow_mut().insert(id, (3.0, 4.0));

        engine.eval::<()>(write).unwrap();

        assert_eq!(offset(&view, id), want);
    }

    #[test]
    fn a_scroll_setter_on_a_node_that_is_not_connected_throws_for_a_symbol() {
        let (engine, _host, _view, _id) = with_box_view([0.0; 9]);
        engine.eval::<()>(DETACH).unwrap();

        assert_eq!(error_name(&engine, "el.scrollTop = Symbol()"), "TypeError");
    }

    #[rstest]
    #[case::block(
        "el.scrollIntoView({ block: 'middle' })",
        "unknown scroll alignment: middle. use start, center, end or nearest"
    )]
    #[case::inline(
        "el.scrollIntoView({ inline: 'bogus' })",
        "unknown scroll alignment: bogus. use start, center, end or nearest"
    )]
    #[case::behavior(
        "el.scrollIntoView({ behavior: 'bogus' })",
        "unknown scroll behavior: bogus. use auto, instant or smooth"
    )]
    fn scroll_into_view_with_a_bad_option_rejects_before_queuing_a_reveal(
        #[case] call: &str,
        #[case] message: &str,
    ) {
        let (engine, host, view, id) = with_box_view([0.0; 9]);
        view.borrow_mut().boxes.remove(&id);

        assert_eq!(settled(&engine, call), "rejected: TypeError");
        assert_eq!(queued(&host), []);
        engine
            .eval::<()>(&format!(
                r"
                {call}.catch((e) => {{
                    globalThis.message = e.message;
                }});
                "
            ))
            .unwrap();
        assert_eq!(engine.run_jobs(), []);
        let thrown: String = engine.eval("message").unwrap();
        assert_eq!(thrown, message);
    }

    #[rstest]
    #[case::good("el.scrollIntoView()", "resolved: undefined")]
    #[case::bad("el.scrollIntoView({ block: 'middle' })", "rejected: TypeError")]
    fn scroll_into_view_of_a_node_that_is_not_connected_converts_first(
        #[case] call: &str,
        #[case] outcome: &str,
    ) {
        let (engine, _host, _view, _id) = with_box_view([0.0; 9]);
        engine.eval::<()>(DETACH).unwrap();

        assert_eq!(settled(&engine, call), outcome);
    }
}
