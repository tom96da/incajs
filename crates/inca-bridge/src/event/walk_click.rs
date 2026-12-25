// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `click` native that runs an untrusted click from a script.

use std::rc::Rc;

use inca_document::{EventPayload, MousePayload};
use inca_node::NodeId;
use rquickjs::Ctx;

use super::activation;
use super::payload::Payload;
use super::walk::{listened, next_event_id, run, script_walk};
use crate::bindings::Host;
use inca_document::EventTargetId;

/// Runs an untrusted `click` at `target`. A disabled form control, a node that left
/// the tree and a node whose own click is still running ignore the call.
pub(crate) fn click(ctx: &Ctx<'_>, host: &Rc<Host>, target: NodeId) {
    if !host.exists(target) {
        return;
    }
    let disabled = host.document.with(
        |document, target| inca_node::form::is_disabled(document.tree(), target),
        target,
    );
    if disabled
        || !host
            .js
            .with_mut(|js, target| js.clicking.insert(target), target)
    {
        return;
    }
    let payload = EventPayload::Mouse(MousePayload::keyboard_click(
        inca_document::Modifiers::none(),
    ));
    let walk = script_walk(
        "click",
        inca_document::spec_of("click").flags,
        EventTargetId::Node(target),
        &payload,
    );
    let activation = activation::begin(host, &walk, true);
    let canceled = listened(host, &walk) && run(ctx, host, &walk, next_event_id(host)).canceled;
    if let Some(activation) = activation {
        let payload = Payload::from_host(walk.name, walk.payload);
        activation::finish(ctx, host, activation, canceled, target, &payload, false);
    }
    host.js.with_mut(
        |js, target| {
            js.clicking.remove(&target);
        },
        target,
    );
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::tests::{dispatcher_with_engine, eval_json, listen, tree_of_three};

    #[test]
    fn click_runs_an_untrusted_bubbling_click_with_the_pointer_fields_of_a_key_click() {
        let (dispatcher, host, _reported) = dispatcher_with_engine();
        let [_, parent, child] = tree_of_three(&host);
        listen(
            &dispatcher,
            child,
            "click",
            r"
            (e) => out.push([
                e.type, e.isTrusted, e.bubbles, e.cancelable, e.target,
                e.currentTarget, e.pointerId, e.pointerType, e.button, e.buttons, e.detail,
                e.ctrlKey, e.eventId
            ])
            ",
        );
        listen(
            &dispatcher,
            parent,
            "click",
            "(e) => out.push(['parent', e.currentTarget, e.eventPhase])",
        );
        let got = eval_json(
            &dispatcher,
            &format!("(__inca_native__.click({child}), out)"),
        );
        assert_eq!(
            got,
            serde_json::json!([
                [
                    "click", false, true, true, child, child, -1, "", 0, 0, 0, false, 1
                ],
                ["parent", parent, 3]
            ])
        );
    }

    #[test]
    fn click_on_a_disabled_button_does_nothing_and_on_an_enabled_one_runs() {
        let (dispatcher, host, _reported) = dispatcher_with_engine();
        let button = host.create("button");
        listen(&dispatcher, button, "click", "() => out.push('click')");
        host.document.with_mut(
            |document, button| {
                document.set_attribute(button, "disabled", true).unwrap();
            },
            button,
        );
        let disabled = eval_json(
            &dispatcher,
            &format!("(__inca_native__.click({button}), out.length)"),
        );
        host.document.with_mut(
            |document, button| {
                document.remove_attribute(button, "disabled").unwrap();
            },
            button,
        );
        let enabled = eval_json(
            &dispatcher,
            &format!("(__inca_native__.click({button}), out.length)"),
        );
        assert_eq!(
            (disabled, enabled),
            (serde_json::json!(0), serde_json::json!(1))
        );
    }

    #[test]
    fn click_on_a_button_in_a_disabled_fieldset_does_nothing() {
        let (dispatcher, host, _reported) = dispatcher_with_engine();
        let [fieldset, button] = ["fieldset", "button"].map(|tag| host.create(tag));
        host.document.with_mut(
            |document, fieldset| {
                document.set_attribute(fieldset, "disabled", true).unwrap();
            },
            fieldset,
        );
        host.append(fieldset, button);
        listen(&dispatcher, button, "click", "() => out.push('click')");
        let clicked = eval_json(
            &dispatcher,
            &format!("(__inca_native__.click({button}), out.length)"),
        );
        assert_eq!(clicked, serde_json::json!(0));
    }

    #[test]
    fn click_inside_the_nodes_own_click_does_nothing_and_a_later_click_runs() {
        let (dispatcher, host, _reported) = dispatcher_with_engine();
        let node = host.create("div");
        listen(
            &dispatcher,
            node,
            "click",
            &format!("() => {{ out.push('click'); __inca_native__.click({node}); }}"),
        );
        let got = eval_json(
            &dispatcher,
            &format!("(__inca_native__.click({node}), __inca_native__.click({node}), out)"),
        );
        assert_eq!(got, serde_json::json!(["click", "click"]));
        assert!(host.js.with(|js, ()| js.clicking.is_empty(), ()));
    }

    #[test]
    fn click_on_one_node_inside_the_click_of_another_runs() {
        let (dispatcher, host, _reported) = dispatcher_with_engine();
        let [_, parent, child] = tree_of_three(&host);
        listen(
            &dispatcher,
            parent,
            "click",
            &format!(
                r"
                (e) => {{
                    out.push(e.target);
                    if (e.target === {parent}) __inca_native__.click({child});
                }}
                "
            ),
        );
        listen(&dispatcher, child, "click", "() => {}");
        let got = eval_json(
            &dispatcher,
            &format!("(__inca_native__.click({parent}), out)"),
        );
        assert_eq!(got, serde_json::json!([parent, child]));
    }

    #[test]
    fn click_on_an_unheard_node_takes_no_event_id() {
        let (dispatcher, host, _reported) = dispatcher_with_engine();
        let node = host.create("div");
        dispatcher
            .engine
            .eval::<()>(&format!("__inca_native__.click({node});"))
            .unwrap();
        assert_eq!(
            host.document
                .with_mut(|document, ()| document.next_event_id(), ()),
            1
        );
    }

    #[test]
    fn click_on_an_unknown_node_throws_a_type_error() {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();
        let caught: bool = dispatcher
            .engine
            .eval(
                r"
                let caught = false;
                try {
                    __inca_native__.click(99);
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
    fn click_reports_a_throwing_listener_through_the_pending_failures() {
        let (dispatcher, host, reported) = dispatcher_with_engine();
        let node = host.create("div");
        listen(
            &dispatcher,
            node,
            "click",
            "() => { throw new Error('boom'); }",
        );
        dispatcher
            .engine
            .eval::<()>(&format!("__inca_native__.click({node});"))
            .unwrap();
        dispatcher.report_pending();
        assert_eq!(
            reported.with(|all, ()| all[0].message().to_owned(), ()),
            "Error: boom"
        );
    }
}
