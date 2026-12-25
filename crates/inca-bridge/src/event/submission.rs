// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The submission and the reset of a form with their events.

use std::rc::Rc;

use inca_document::{DocumentState, EventPayload};
use inca_node::NodeId;
use rquickjs::Ctx;

use super::walk::fire_trusted;
use super::walk_invalid::{Check, fire_invalid};
use crate::bindings::Host;
use crate::node::removed_lists;
use crate::script::notify_left;

/// Fires `invalid` at each of `controls`, the invalid controls of a form. With `report`, asks
/// for one focus of the first of the unhandled ones that takes it. Returns whether `controls`
/// is empty, and whether a listener ran.
pub(crate) fn report_invalid(
    ctx: &Ctx<'_>,
    host: &Rc<Host>,
    controls: &[NodeId],
    report: bool,
) -> (bool, bool) {
    let mut unhandled = Vec::new();
    let mut ran = false;
    for &control in controls {
        if let Check::Invalid { canceled, heard } = fire_invalid(ctx, host, control) {
            ran |= heard;
            if !canceled {
                unhandled.push(control);
            }
        }
    }
    if report && !unhandled.is_empty() {
        host.document.with_mut(
            |document, unhandled| document.request_focus_first(unhandled, true, true),
            unhandled,
        );
    }
    (controls.is_empty(), ran)
}

/// Submits `form` from `submitter`, or from itself. Returns whether a listener ran.
pub(crate) fn submit(
    ctx: &Ctx<'_>,
    host: &Rc<Host>,
    form: NodeId,
    submitter: Option<NodeId>,
) -> bool {
    let Some(controls) = host.document.with_mut(
        |document, (form, submitter)| document.begin_submission(form, submitter),
        (form, submitter.unwrap_or(form)),
    ) else {
        return false;
    };
    let (valid, mut ran) = report_invalid(ctx, host, &controls, true);
    if valid {
        let payload = EventPayload::Submit { submitter };
        ran |= fire_trusted(ctx, host, "submit", form, &payload).is_some();
    }
    host.document.with_mut(DocumentState::end_submission, form);
    ran
}

/// Fires `reset` at `form` and resets its controls unless a listener cancels it. Returns whether
/// a listener ran or the hook of the removed nodes exists.
pub(crate) fn reset(ctx: &Ctx<'_>, host: &Rc<Host>, form: NodeId) -> bool {
    let canceled = fire_trusted(ctx, host, "reset", form, &EventPayload::None);
    let mut ran = canceled.is_some();
    if canceled != Some(true) {
        let removed = host.document.with_mut_viewing(
            &host.window,
            |document, view, form| {
                let removed = document.reset_controls(view, form);
                removed_lists(document.tree(), &removed)
            },
            form,
        );
        // Core frees a node at the next frame unless it hears that the node left.
        ran |= notify_left(ctx, host, &removed);
    }
    ran
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;
    use serde_json::json;

    use inca_node::NodeId;

    use crate::tests::{dispatcher_with_engine, eval_json, focus_of, pointer_click};

    /// A `form` under the body holding the elements `tags`, as `form` and `nodes`. `ids` maps
    /// them to node ids. `submit`, `invalid` and `reset` are recorded into `out`.
    fn mount(tags: &str) -> String {
        format!(
            r"
            const n = __inca_native__;
            const formId = n.createNode('form')[0].__node_id;
            n.appendChild(n.bodyElement(n.documentNodeId()), formId);
            const form = n.nodeHandle(formId)[0];
            const ids = {tags}.map((tag) => {{
                const id = n.createNode(tag)[0].__node_id;
                n.appendChild(formId, id);
                return id;
            }});
            const nodes = ids.map((id) => n.nodeHandle(id)[0]);
            const name = (submitter) => submitter === null ? null
                : ids.indexOf(submitter.__node_id ?? submitter);
            __inca_test_listen__(formId, 'submit', (e) => out.push(['submit', name(e.submitter)]));
            __inca_test_listen__(formId, 'reset', () => out.push('reset'));
            ids.forEach((id, index) => __inca_test_listen__(
                id, 'invalid', () => out.push(['invalid', index])
            ));
            "
        )
    }

    #[rstest]
    #[case::button("['button']", "nodes[0].click()", json!([["submit", 0]]))]
    #[case::image("['input']", "(nodes[0].type = 'image', nodes[0].click())", json!([["submit", 0]]))]
    #[case::the_form("['button']", "form.requestSubmit()", json!([["submit", null]]))]
    fn a_submission_names_its_submitter(
        #[case] tags: &str,
        #[case] call: &str,
        #[case] want: serde_json::Value,
    ) {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();

        let got = eval_json(
            &dispatcher,
            &format!("(() => {{ {} {call}; return out; }})()", mount(tags)),
        );

        assert_eq!(got, want);
    }

    #[rstest]
    #[case::none_handled("", json!([["invalid", 0], ["invalid", 1]]), Some(0))]
    #[case::the_first_handled("0", json!([["invalid", 0], ["invalid", 1]]), Some(1))]
    #[case::all_handled("0, 1", json!([["invalid", 0], ["invalid", 1]]), None)]
    fn invalid_controls_block_the_submission_and_one_takes_focus(
        #[case] handled: &str,
        #[case] want: serde_json::Value,
        #[case] focus: Option<usize>,
    ) {
        let (dispatcher, host, _reported) = dispatcher_with_engine();

        let got = eval_json(
            &dispatcher,
            &format!(
                r"
                (() => {{
                    {}
                    for (const node of nodes) node.setCustomValidity('no');
                    for (const index of [{handled}]) {{
                        __inca_test_listen__(ids[index], 'invalid', (e) => e.preventDefault());
                    }}
                    form.requestSubmit();
                    return [out, ids];
                }})()
                ",
                mount("['input', 'input']")
            ),
        );

        assert_eq!(got[0], want);
        let ids: Vec<NodeId> = serde_json::from_value(got[1].clone()).unwrap();
        let want = focus.map(|index| ids[index]);
        // A report asks for the focus with its indication.
        assert_eq!(focus_of(&host), (want, want.is_some()));
    }

    #[test]
    fn a_submission_from_a_submit_listener_does_nothing() {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();

        let got = eval_json(
            &dispatcher,
            &format!(
                r"
                (() => {{
                    {}
                    __inca_test_listen__(formId, 'submit', () => form.requestSubmit());
                    form.requestSubmit();
                    form.requestSubmit();
                    return out.length;
                }})()
                ",
                mount("[]")
            ),
        );

        assert_eq!(got, json!(2));
    }

    #[rstest]
    #[case::not_canceled("", "a")]
    #[case::canceled("e.preventDefault();", "typed")]
    fn a_reset_button_resets_the_controls_unless_reset_is_canceled(
        #[case] listener: &str,
        #[case] want: &str,
    ) {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();

        let got = eval_json(
            &dispatcher,
            &format!(
                r"
                (() => {{
                    {}
                    __inca_test_listen__(formId, 'reset', (e) => {{ {listener} }});
                    nodes[0].defaultValue = 'a';
                    nodes[0].value = 'typed';
                    nodes[1].setAttribute('type', 'reset');
                    nodes[1].click();
                    return [out, nodes[0].value];
                }})()
                ",
                mount("['input', 'button']")
            ),
        );

        assert_eq!(got, json!([["reset"], want]));
    }

    #[test]
    fn a_reset_hands_the_removed_subtrees_of_an_output_to_the_script() {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();

        let got = eval_json(
            &dispatcher,
            &format!(
                r"
                (() => {{
                    {}
                    const span = n.createNode('span')[0].__node_id;
                    n.appendChild(ids[0], span);
                    const left = [];
                    globalThis.__inca_left__ = (removed) => left.push(removed);
                    form.reset();
                    return [left, span];
                }})()
                ",
                mount("['output']")
            ),
        );

        assert_eq!(got[0], json!([[[got[1]]]]));
    }

    #[rstest]
    #[case::missing("", 0)]
    #[case::throwing("globalThis.__inca_left__ = () => { throw new Error('boom'); };", 1)]
    fn a_reset_that_removes_nodes_returns_and_files_a_throw_of_the_hook(
        #[case] hook: &str,
        #[case] failures: usize,
    ) {
        let (dispatcher, host, _reported) = dispatcher_with_engine();

        let got = eval_json(
            &dispatcher,
            &format!(
                r"
                (() => {{
                    {}
                    n.appendChild(ids[0], n.createNode('span')[0].__node_id);
                    {hook}
                    form.reset();
                    return out;
                }})()
                ",
                mount("['output']")
            ),
        );

        assert_eq!(got, json!(["reset"]));
        assert_eq!(host.js.with(|js, ()| js.failures.len(), ()), failures);
    }

    #[test]
    fn a_control_removed_by_its_invalid_listener_leaves_the_focus_to_the_next() {
        let (dispatcher, host, _reported) = dispatcher_with_engine();
        let lines = host
            .document
            .with_mut(|document, ()| document.record_warnings(), ());

        let got = eval_json(
            &dispatcher,
            &format!(
                r"
                (() => {{
                    {}
                    for (const node of nodes) node.setCustomValidity('no');
                    __inca_test_listen__(ids[0], 'invalid', () => n.removeNode(ids[0]));
                    form.requestSubmit();
                    return ids[1];
                }})()
                ",
                mount("['input', 'input']")
            ),
        );
        let _plan = host
            .document
            .with_mut(|document, ()| document.plan_focus_frame(), ());

        assert_eq!(focus_of(&host).0, serde_json::from_value(got).unwrap());
        assert_eq!(*lines.borrow(), Vec::<String>::new());
    }

    #[rstest]
    #[case::a_function("globalThis.__inca_left__ = () => queue();")]
    #[case::a_getter(
        "Object.defineProperty(globalThis, '__inca_left__', { get: queue, configurable: true });"
    )]
    #[case::a_getter_that_throws(
        r"Object.defineProperty(globalThis, '__inca_left__', {
            get() { queue(); throw new Error('boom'); },
            configurable: true,
        });"
    )]
    fn a_reset_that_nothing_hears_runs_the_jobs_its_hook_queues_before_the_event_ends(
        #[case] hook: &str,
    ) {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();
        let button = serde_json::from_value(eval_json(
            &dispatcher,
            &format!(
                r"
                (() => {{
                    const n = __inca_native__;
                    const create = (tag, parent) => {{
                        const id = n.createNode(tag)[0].__node_id;
                        n.appendChild(parent, id);
                        return id;
                    }};
                    const form = create('form', n.bodyElement(n.documentNodeId()));
                    n.appendChild(create('output', form), n.createNode('span')[0].__node_id);
                    const button = create('button', form);
                    n.nodeHandle(button)[0].setAttribute('type', 'reset');
                    const queue = () => Promise.resolve().then(() => out.push('job'));
                    {hook}
                    return button;
                }})()
                "
            ),
        ))
        .unwrap();

        dispatcher.fire(button, "click", &pointer_click());

        assert_eq!(eval_json(&dispatcher, "out"), json!(["job"]));
    }

    #[test]
    fn a_reset_from_a_reset_listener_of_the_form_does_nothing() {
        let (dispatcher, _host, _reported) = dispatcher_with_engine();

        let got = eval_json(
            &dispatcher,
            &format!(
                r"
                (() => {{
                    {}
                    __inca_test_listen__(formId, 'reset', () => form.reset());
                    form.reset();
                    form.reset();
                    return out;
                }})()
                ",
                mount("[]")
            ),
        );

        assert_eq!(got, json!(["reset", "reset"]));
    }
}
