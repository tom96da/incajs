// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `click` a `label` forwards to its labeled control.

use std::rc::Rc;

use inca_document::{EventPayload, EventTargetId, View, Walk, spec_of};
use inca_node::NodeId;
use rquickjs::Ctx;

use super::activation;
use super::payload::{Payload, Pointer};
use super::walk::{listened, next_event_id, run_event};
use crate::bindings::Host;
use crate::event::POINTER;

/// Focuses `control` and runs a `click` at it that copies the `payload` of the click on `label`,
/// unless `label` is already doing so. Returns whether a listener ran.
pub(super) fn label_click(
    ctx: &Ctx<'_>,
    host: &Rc<Host>,
    label: NodeId,
    control: NodeId,
    payload: &Payload,
    trusted: bool,
) -> bool {
    if !host
        .js
        .with_mut(|js, label| js.activating_labels.insert(label), label)
    {
        return false;
    }
    host.document.with_mut(
        |document, (control, trusted)| document.request_label_focus(control, trusted),
        (control, trusted),
    );
    let walk = Walk {
        name: "click",
        flags: spec_of("click").flags,
        target: EventTargetId::Node(control),
        cut: &[],
        payload: &EventPayload::None,
        trusted,
    };
    let origin = host
        .window
        .with(View::node_box, control)
        .map_or((0.0, 0.0), |b| {
            (
                f64::from(b.rect.x + b.border),
                f64::from(b.rect.y + b.border),
            )
        });
    let forwarded = forwarded(payload, origin);
    let activation = activation::begin(host, &walk, true);
    let mut heard = listened(host, &walk);
    let canceled =
        heard && run_event(ctx, host, &walk, next_event_id(host), (POINTER, forwarded)).canceled;
    if let Some(activation) = activation {
        heard |= activation::finish(ctx, host, activation, canceled, control, payload, trusted);
    }
    host.js.with_mut(
        |js, label| {
            js.activating_labels.remove(&label);
        },
        label,
    );
    heard
}

/// The payload of the forwarded `click`: the mouse fields of `payload` with its pointer fields,
/// or those of a click of no pointer. `offsetX`/`offsetY` are measured from `origin`, the padding
/// edge of the control.
fn forwarded(payload: &Payload, (left, top): (f64, f64)) -> Payload {
    let (mouse, pointer) = match payload {
        Payload::Pointer(mouse, pointer) => (mouse, pointer.clone()),
        Payload::Mouse(mouse) | Payload::Wheel(mouse, _) => (
            mouse,
            Pointer {
                id: -1,
                width: 1.0,
                height: 1.0,
                pressure: 0.0,
                kind: String::new(),
                is_primary: false,
            },
        ),
        _ => unreachable!("only the click of a mouse activates"),
    };
    let mut mouse = *mouse;
    mouse.offset_x = mouse.client_x - left;
    mouse.offset_y = mouse.client_y - top;
    Payload::Pointer(mouse, pointer)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::rc::Rc;

    use inca_document::{EventPayload, Modifiers, MousePayload, PointerSource};
    use rstest::rstest;
    use serde_json::json;

    use inca_node::NodeId;

    use crate::test_support::engine_with_view;
    use crate::tests::{EventDispatcher, dispatcher_with_engine, eval_json, focus_of, record};

    /// A `label` around a `span` and a checkbox `box` under the body. The `click` of the
    /// checkbox runs `on_box` and records its fields into `out`.
    fn mount(dispatcher: &EventDispatcher, on_box: &str) -> [NodeId; 3] {
        let ids = eval_json(
            dispatcher,
            &format!(
                r"
                (() => {{
                    const n = __inca_native__;
                    const [label, span, box] = ['label', 'span', 'input']
                        .map((tag) => n.createNode(tag)[0].__node_id);
                    n.appendChild(n.bodyElement(n.documentNodeId()), label);
                    n.appendChild(label, span);
                    n.appendChild(label, box);
                    globalThis.label = n.nodeHandle(label)[0];
                    globalThis.box = n.nodeHandle(box)[0];
                    globalThis.ids = [label, span, box];
                    globalThis.box.type = 'checkbox';
                    __inca_test_listen__(box, 'click', (e) => {{
                        out.push([
                            e.clientX, e.clientY, e.detail, e.shiftKey, e.pointerId,
                            e.pointerType, e.isTrusted
                        ]);
                        {on_box}
                    }});
                    __inca_test_listen__(box, 'dblclick', () => out.push('dblclick'));
                    return globalThis.ids;
                }})()
                "
            ),
        );
        serde_json::from_value(ids).unwrap()
    }

    fn label_payload(detail: u32) -> EventPayload {
        EventPayload::Mouse(MousePayload {
            pointer: Some(PointerSource::Mouse),
            detail,
            ..MousePayload::at(3.0, 4.0, Modifiers::SHIFT)
        })
    }

    #[test]
    fn a_click_on_a_label_forwards_a_copy_of_the_click_to_its_control() {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();
        let [label, _, _] = mount(&dispatcher, "");

        dispatcher.fire(label, "click", &label_payload(1));

        assert_eq!(
            eval_json(&dispatcher, "[out, box.checked]"),
            json!([[[3, 4, 1, true, 1, "mouse", true]], true])
        );
    }

    #[rstest]
    #[case::box_recorded(Some([1.0, 1.0, 20.0, 20.0, 1.0, 0.0, 0.0, 0.0, 0.0]), json!([1, 2]))]
    #[case::no_box(None, json!([3, 4]))]
    fn the_forwarded_click_measures_its_offsets_from_the_control(
        #[case] b: Option<[f32; 9]>,
        #[case] want: serde_json::Value,
    ) {
        let (engine, host, view) = engine_with_view();
        engine.eval::<()>("globalThis.out = [];").unwrap();
        let dispatcher = EventDispatcher::new(Rc::new(engine), host);
        let [label, _, _] = mount(&dispatcher, "globalThis.offsets = [e.offsetX, e.offsetY];");
        if let Some(b) = b {
            let id = eval_json(&dispatcher, "ids[2]").as_u64().unwrap();
            record(&view, u32::try_from(id).unwrap(), b);
        }

        dispatcher.fire(label, "click", &label_payload(1));

        assert_eq!(eval_json(&dispatcher, "offsets"), want);
    }

    #[test]
    fn the_control_is_asked_to_take_focus_before_its_click() {
        let (dispatcher, host, _reported) = dispatcher_with_engine();
        let [label, _, _] = mount(&dispatcher, "globalThis.box.blur();");

        dispatcher.fire(label, "click", &label_payload(1));

        // A blur takes back only a focus that was asked for before it.
        assert_eq!(focus_of(&host).0, None);
    }

    #[test]
    fn a_control_that_clicks_its_label_again_is_clicked_once() {
        let (dispatcher, host, _reported) = dispatcher_with_engine();
        let [label, _, _] = mount(&dispatcher, "label.click();");

        dispatcher.fire(label, "click", &label_payload(1));

        assert_eq!(
            eval_json(&dispatcher, "[out.length, box.checked]"),
            json!([1, true])
        );
        assert!(host.js.with(|js, ()| js.activating_labels.is_empty(), ()));
    }

    #[rstest]
    #[case::click("label.click()", -1)]
    #[case::mouse_event(
        "__inca_native__.dispatchEvent(ids[0], new MouseEvent('click', { bubbles: true }))",
        -1
    )]
    #[case::pointer_event_at_a_child(
        "__inca_native__.dispatchEvent(ids[1], new PointerEvent('click', { bubbles: true }))",
        0
    )]
    #[case::wheel_event(
        "__inca_native__.dispatchEvent(ids[0], new WheelEvent('click', { bubbles: true }))",
        -1
    )]
    fn a_script_click_on_a_label_forwards_an_untrusted_click(
        #[case] call: &str,
        #[case] pointer_id: i32,
    ) {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();
        mount(&dispatcher, "");

        let got = eval_json(&dispatcher, &format!("({call}, [out, box.checked])"));

        assert_eq!(
            got,
            json!([[[0, 0, 0, false, pointer_id, "", false]], true])
        );
    }

    #[test]
    fn a_canceled_click_on_a_label_forwards_nothing() {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();
        mount(&dispatcher, "");

        let got = eval_json(
            &dispatcher,
            r"
            (__inca_test_listen__(ids[0], 'click', (e) => e.preventDefault()),
                label.click(), [out, box.checked])
            ",
        );

        assert_eq!(got, json!([[], false]));
    }

    #[test]
    fn a_double_click_on_a_label_clicks_its_control_twice_with_no_dblclick() {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();
        let [_, span, _] = mount(&dispatcher, "");

        for detail in [1, 2] {
            dispatcher.fire(span, "click", &label_payload(detail));
        }
        dispatcher.fire(span, "dblclick", &label_payload(2));

        assert_eq!(
            eval_json(
                &dispatcher,
                "[out.map((row) => row === 'dblclick' ? row : row[2]), box.checked]"
            ),
            json!([[1, 2], false])
        );
    }
}
