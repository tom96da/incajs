// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The activation of a `click` around its listeners.

use std::rc::Rc;

use inca_document::{Activation, Behavior, EventPayload, EventTargetId, Walk};
use inca_node::NodeId;
use rquickjs::Ctx;

use super::label_click::label_click;
use super::payload::Payload;
use super::submission::{reset, submit};
use super::walk::fire_trusted;
use crate::bindings::Host;

/// Starts the activation of `walk` when it is a `click` of a `mouse` event at a node. The
/// listeners run between this and [`finish`].
pub(super) fn begin(host: &Host, walk: &Walk<'_>, mouse: bool) -> Option<Activation> {
    let EventTargetId::Node(target) = walk.target else {
        return None;
    };
    if walk.name != "click" || !mouse {
        return None;
    }
    host.document.with_mut(
        |document, (target, bubbles, cut, user): (_, _, Vec<NodeId>, _)| {
            document.begin_activation(target, bubbles, &cut, user)
        },
        (target, walk.flags.bubbles, walk.cut.to_vec(), walk.trusted),
    )
}

/// Ends `activation` after the listeners of the `click` at `event_target`, whose event holds
/// `payload`, and runs what follows it. Returns whether script ran, a listener or a hook.
pub(super) fn finish(
    ctx: &Ctx<'_>,
    host: &Rc<Host>,
    activation: Activation,
    canceled: bool,
    event_target: NodeId,
    payload: &Payload,
    trusted: bool,
) -> bool {
    let behavior = host.document.with_mut(
        |document, (activation, canceled, target)| {
            document.end_activation(activation, canceled, target)
        },
        (activation, canceled, event_target),
    );
    match behavior {
        None => false,
        Some(Behavior::InputAndChange(node)) => {
            let input = fire_trusted(ctx, host, "input", node, &EventPayload::None).is_some();
            let change = fire_trusted(ctx, host, "change", node, &EventPayload::None).is_some();
            input || change
        }
        Some(Behavior::Submit { form, submitter }) => submit(ctx, host, form, Some(submitter)),
        Some(Behavior::Reset(form)) => reset(ctx, host, form),
        Some(Behavior::Label { label, control }) => {
            label_click(ctx, host, label, control, payload, trusted)
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;
    use serde_json::json;

    use inca_node::NodeId;

    use crate::Host;
    use crate::tests::{dispatcher_with_engine, eval_json, pointer_click};

    fn node(value: serde_json::Value) -> NodeId {
        serde_json::from_value(value).unwrap()
    }

    fn checkedness(host: &Host, node: NodeId) -> bool {
        host.document
            .with(|document, node| document.tree().checkedness(node), node)
    }

    /// An `input` of `kind` under the body, whose `click`, `input` and `change` are recorded into
    /// `out`. `click` runs first in the `click` listener.
    fn mount(kind: &str, click: &str) -> String {
        format!(
            r"
            const n = __inca_native__;
            const id = n.createNode('input')[0].__node_id;
            n.appendChild(n.bodyElement(n.documentNodeId()), id);
            const input = n.nodeHandle(id)[0];
            input.type = '{kind}';
            const record = (e) => out.push([
                e.type, e.isTrusted, e.bubbles, e.cancelable, e.composed,
                Object.prototype.toString.call(e), input.checked
            ]);
            __inca_test_listen__(id, 'click', (e) => {{
                {click}
                out.push(['click', input.checked, input.indeterminate]);
            }});
            __inca_test_listen__(id, 'input', record);
            __inca_test_listen__(id, 'change', record);
            "
        )
    }

    #[test]
    fn a_trusted_click_toggles_a_checkbox_and_fires_input_then_change() {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();
        let id = node(eval_json(
            &dispatcher,
            &format!("(() => {{ {} return id; }})()", mount("checkbox", "")),
        ));

        dispatcher.fire(id, "click", &pointer_click());

        assert_eq!(
            eval_json(&dispatcher, "out"),
            json!([
                ["click", true, false],
                ["input", true, true, false, true, "[object Event]", true],
                ["change", true, true, false, false, "[object Event]", true]
            ])
        );
    }

    #[test]
    fn a_click_that_nothing_hears_toggles_a_checkbox() {
        let (dispatcher, host, _reported) = dispatcher_with_engine();
        let id = node(eval_json(
            &dispatcher,
            r"
            (() => {
                const n = __inca_native__;
                const id = n.createNode('input')[0].__node_id;
                n.appendChild(n.bodyElement(n.documentNodeId()), id);
                n.nodeHandle(id)[0].type = 'checkbox';
                return id;
            })()
            ",
        ));

        dispatcher.fire(id, "click", &pointer_click());

        assert!(checkedness(&host, id));
    }

    #[rstest]
    #[case::click("input.click();", true)]
    #[case::mouse_event("input.dispatch(new MouseEvent('click'));", true)]
    #[case::pointer_event("input.dispatch(new PointerEvent('click'));", true)]
    #[case::wheel_event("input.dispatch(new WheelEvent('click'));", true)]
    #[case::plain_event("input.dispatch(new Event('click'));", false)]
    fn a_script_click_toggles_only_when_it_is_a_mouse_event(
        #[case] call: &str,
        #[case] want: bool,
    ) {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();

        let got = eval_json(
            &dispatcher,
            &format!(
                r"
                (() => {{
                    const n = __inca_native__;
                    const id = n.createNode('input')[0].__node_id;
                    n.appendChild(n.bodyElement(n.documentNodeId()), id);
                    const input = n.nodeHandle(id)[0];
                    input.type = 'checkbox';
                    input.dispatch = (event) => n.dispatchEvent(id, event);
                    {call}
                    return input.checked;
                }})()
                "
            ),
        );

        assert_eq!(got, json!(want));
    }

    #[rstest]
    #[case::unchecked("input.click();", json!([false, false]))]
    #[case::indeterminate("input.indeterminate = true; input.click();", json!([false, true]))]
    fn a_canceled_click_gives_back_the_state_it_changed(
        #[case] call: &str,
        #[case] want: serde_json::Value,
    ) {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();

        let got = eval_json(
            &dispatcher,
            &format!(
                r"
                (() => {{
                    {}
                    {call}
                    return [out, [input.checked, input.indeterminate]];
                }})()
                ",
                mount("checkbox", "e.preventDefault();")
            ),
        );

        assert_eq!(got, json!([[["click", true, false]], want]));
    }

    #[test]
    fn a_click_on_a_checked_radio_fires_input_and_change_again() {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();

        let got = eval_json(
            &dispatcher,
            &format!(
                r"
                (() => {{
                    {}
                    input.checked = true;
                    input.click();
                    return out.map((row) => row[0]);
                }})()
                ",
                mount("radio", "")
            ),
        );

        assert_eq!(got, json!(["click", "input", "change"]));
    }

    #[test]
    fn a_canceled_trusted_click_leaves_the_checkedness_dirty() {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();
        let id = node(eval_json(
            &dispatcher,
            &format!(
                "(() => {{ {} globalThis.box = input; return id; }})()",
                mount("checkbox", "e.preventDefault();")
            ),
        ));

        dispatcher.fire(id, "click", &pointer_click());

        assert_eq!(
            eval_json(
                &dispatcher,
                "(box.setAttribute('checked', ''), box.checked)"
            ),
            json!(false)
        );
    }

    #[rstest]
    #[case::checkbox_dispatched("checkbox", "n.dispatchEvent(id, new MouseEvent('click'))", json!([true, ["click", "input", "change"]]))]
    #[case::radio_dispatched("radio", "n.dispatchEvent(id, new MouseEvent('click'))", json!([true, ["click", "input", "change"]]))]
    #[case::checkbox_clicked("checkbox", "input.click()", json!([false, []]))]
    #[case::radio_clicked("radio", "input.click()", json!([false, []]))]
    fn only_dispatch_event_activates_a_disabled_control(
        #[case] kind: &str,
        #[case] call: &str,
        #[case] want: serde_json::Value,
    ) {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();

        let got = eval_json(
            &dispatcher,
            &format!(
                r"
                (() => {{
                    {}
                    input.setAttribute('disabled', '');
                    {call};
                    return [input.checked, out.map((row) => row[0])];
                }})()
                ",
                mount(kind, "")
            ),
        );

        assert_eq!(got, want);
    }
}
