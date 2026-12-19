// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The constraint validation members that HTML gives a form control: `willValidate`,
//! `validationMessage`, `checkValidity`, `reportValidity` and `setCustomValidity`. A freed node is
//! barred from constraint validation and suffers from nothing.

use rquickjs::{Ctx, Exception, Object, Result as JsResult};

use inca_jsenv::class::{require, text};
use inca_node::NodeId;
use inca_node::form::{validation_message, will_validate};

use crate::bindings::members::{Shared, getter, method};
use crate::event::{Check, invalid};
use crate::node::handle::HTML_ELEMENT;

/// The element that takes the validation members.
pub(crate) struct ValidationTarget {
    /// The local name of the HTML element whose receivers the members accept.
    pub(crate) tag: &'static str,
}

/// Throws a `TypeError` for a live `node` that is no HTML element named `target.tag`.
fn target_only(
    ctx: &Ctx<'_>,
    host: &Shared,
    node: NodeId,
    target: &ValidationTarget,
) -> JsResult<()> {
    let matches = host.document.with(
        |document, (node, tag): (_, &'static str)| {
            document
                .tree()
                .get(node)
                .is_none_or(|element| element.is_html(tag))
        },
        (node, target.tag),
    );
    if matches {
        return Ok(());
    }
    let tag = target.tag;
    let article = if tag.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    let message =
        format!("node {node} is not {article} {tag}. call the member on {article} {tag} element");
    Err(Exception::throw_type(ctx, &message))
}

/// Defines the validation members of `target` on `proto`.
pub(crate) fn install_validation_members<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    proto: &Object<'js>,
    target: &'static ValidationTarget,
) -> JsResult<()> {
    getter(
        ctx,
        proto,
        host,
        "willValidate",
        &HTML_ELEMENT,
        move |ctx, host, node, _| {
            target_only(ctx, host, node, target)?;
            Ok(host
                .document
                .with(|document, node| will_validate(document.tree(), node), node))
        },
    )?;
    getter(
        ctx,
        proto,
        host,
        "validationMessage",
        &HTML_ELEMENT,
        move |ctx, host, node, _| {
            target_only(ctx, host, node, target)?;
            Ok(host.document.with(
                |document, node| validation_message(document.tree(), node),
                node,
            ))
        },
    )?;
    method(
        ctx,
        proto,
        host,
        "checkValidity",
        0,
        &HTML_ELEMENT,
        move |ctx, host, node, _, _| {
            target_only(ctx, host, node, target)?;
            Ok(matches!(invalid(ctx, host, node), Check::Valid))
        },
    )?;
    method(
        ctx,
        proto,
        host,
        "reportValidity",
        0,
        &HTML_ELEMENT,
        move |ctx, host, node, _, _| {
            target_only(ctx, host, node, target)?;
            let canceled = match invalid(ctx, host, node) {
                Check::Valid => return Ok(true),
                Check::Skipped => return Ok(false),
                Check::Invalid { canceled } => canceled,
            };
            if !canceled && host.is_connected(node) {
                host.document.with_mut(
                    |document, node| {
                        document.request_focus_visible(node, true, true);
                    },
                    node,
                );
            }
            Ok(false)
        },
    )?;
    method(
        ctx,
        proto,
        host,
        "setCustomValidity",
        1,
        &HTML_ELEMENT,
        move |ctx, host, node, _, args| {
            target_only(ctx, host, node, target)?;
            require(ctx, "setCustomValidity", args, 1)?;
            let message = text(ctx, &args[0])?;
            host.document.with_mut(
                |document, (node, message): (_, String)| {
                    document.set_custom_validity(node, &message);
                },
                (node, message),
            );
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;
    use serde_json::json;

    use inca_node::NodeId;
    use inca_style::MatchFocus;

    use crate::Host;
    use crate::test_support::{
        engine_with_bindings, json_of, member_error, member_json, member_json_with_the_host_stack,
    };

    /// The focused node and whether its focus is indicated, with the queued requests applied.
    fn focus_of(host: &Host) -> (Option<NodeId>, bool) {
        let focus = host
            .document
            .with(|document, ()| document.query_focus(), ());
        let MatchFocus::Given(node, indicated) = focus else {
            unreachable!("the document always gives the focus")
        };
        (node, indicated)
    }

    #[rstest]
    #[case::null("null", "null")]
    #[case::undefined("undefined", "undefined")]
    #[case::number("5", "5")]
    #[case::object("{ toString: () => 'own text' }", "own text")]
    fn set_custom_validity_takes_the_text_of_its_argument(
        #[case] argument: &str,
        #[case] message: &str,
    ) {
        let (got, _host) = member_json(&format!(
            r"
            const input = mk('input');
            input.setCustomValidity({argument});
            return input.validationMessage;
            "
        ));

        assert_eq!(got, json!(message));
    }

    #[rstest]
    #[case::no_argument("")]
    #[case::symbol("Symbol()")]
    fn set_custom_validity_throws_a_type_error(#[case] argument: &str) {
        let got = member_error(&format!("mk('input').setCustomValidity({argument});"));

        assert_eq!(got, "TypeError");
    }

    #[rstest]
    #[case::report_validity("input", "reportValidity", "mk('div')")]
    #[case::set_custom_validity("input", "setCustomValidity", "mk('textarea')")]
    #[case::will_validate("input", "willValidate", "mk('div')")]
    #[case::validation_message("textarea", "validationMessage", "mk('input')")]
    fn a_validation_member_throws_for_a_receiver_of_another_kind(
        #[case] tag: &str,
        #[case] member: &str,
        #[case] receiver: &str,
    ) {
        let got = member_error(&format!(
            r"
            const proto = Object.getPrototypeOf(mk('{tag}'));
            const {{ get, value }} = Object.getOwnPropertyDescriptor(proto, '{member}');
            (get ?? value).call({receiver}, 'x');
            "
        ));

        assert_eq!(got, "TypeError");
    }

    #[rstest]
    #[case::input("input", "textarea", "an input")]
    #[case::textarea("textarea", "input", "a textarea")]
    fn a_receiver_of_another_tag_is_named_in_the_message(
        #[case] tag: &str,
        #[case] other: &str,
        #[case] wanted: &str,
    ) {
        let (got, _host) = member_json(&format!(
            r"
            const receiver = mk('{other}');
            try {{
                Object.getPrototypeOf(mk('{tag}')).checkValidity.call(receiver);
            }} catch (e) {{
                return e.message === `node ${{receiver.__node_id}} is not {wanted}. `
                    + 'call the member on {wanted} element';
            }}
            "
        ));

        assert_eq!(got, json!(true));
    }

    #[rstest]
    #[case::input("input")]
    #[case::textarea("textarea")]
    fn the_read_members_are_getter_only_accessors(#[case] tag: &str) {
        let (got, _host) = member_json(&format!(
            r"
            const proto = Object.getPrototypeOf(mk('{tag}'));
            return ['willValidate', 'validationMessage'].map((key) => {{
                const d = Object.getOwnPropertyDescriptor(proto, key);
                return [typeof d.get, typeof d.set, d.enumerable, d.configurable];
            }});
            "
        ));

        let row = json!(["function", "undefined", true, true]);
        assert_eq!(got, json!([row, row]));
    }

    #[test]
    fn a_freed_node_reads_as_a_barred_control_and_fires_nothing() {
        let (got, _host) = member_json(
            r"
            const out = [];
            __inca_test_add__(n.documentNodeId(), 'invalid', () => out.push('invalid'), true);
            const input = mk('input');
            input.setAttribute('required', '');
            const id = input.__node_id;
            free(input);
            input.setCustomValidity('x');
            const state = n.validityState(id);
            return [
                input.willValidate,
                input.validationMessage,
                input.checkValidity(),
                input.reportValidity(),
                state.valueMissing || state.customError,
                state.valid,
                out,
            ];
            ",
        );

        assert_eq!(got, json!([false, "", true, true, false, true, []]));
    }

    #[test]
    fn check_validity_fires_one_trusted_invalid_at_an_invalid_control() {
        let (got, _host) = member_json(
            r"
            const out = [];
            const input = mk('input');
            input.setAttribute('required', '');
            __inca_test_add__(input.__node_id, 'invalid', (e) => {
                out.push([
                    e.type,
                    e.bubbles,
                    e.cancelable,
                    e.composed,
                    e.isTrusted,
                    e.target === input.__node_id,
                ]);
            });
            return [input.checkValidity(), out];
            ",
        );

        assert_eq!(
            got,
            json!([false, [["invalid", false, true, false, true, true]]])
        );
    }

    #[rstest]
    #[case::valid("input.value = 'a';")]
    #[case::barred(
        r"
        input.setAttribute('disabled', '');
        input.setCustomValidity('x');
        "
    )]
    fn a_validity_call_fires_nothing_for_a_control_it_passes(#[case] change: &str) {
        let (got, _host) = member_json(&format!(
            r"
            const out = [];
            const input = mk('input');
            input.setAttribute('required', '');
            {change}
            __inca_test_add__(input.__node_id, 'invalid', () => out.push('invalid'));
            return [input.checkValidity(), input.reportValidity(), out];
            "
        ));

        assert_eq!(got, json!([true, true, []]));
    }

    #[test]
    fn invalid_reaches_the_capture_listeners_above_the_control_alone() {
        let (got, _host) = member_json(
            r"
            const out = [];
            const parent = mk('div');
            const input = loose('input');
            n.appendChild(parent.__node_id, input.__node_id);
            input.setAttribute('required', '');
            const add = (target, name, capture) =>
                __inca_test_add__(target, 'invalid', () => out.push(name), capture);
            add('$window', 'window', true);
            add(n.documentNodeId(), 'document', true);
            add(parent.__node_id, 'parent', true);
            add(parent.__node_id, 'bubble', false);
            input.checkValidity();
            return out;
            ",
        );

        assert_eq!(got, json!(["window", "document", "parent"]));
    }

    #[test]
    fn a_canceled_invalid_leaves_the_answer_of_check_validity() {
        let (got, _host) = member_json(
            r"
            let canceled;
            const input = mk('input');
            input.setAttribute('required', '');
            __inca_test_add__(input.__node_id, 'invalid', (e) => {
                e.preventDefault();
                canceled = e.defaultPrevented;
            });
            return [input.checkValidity(), canceled];
            ",
        );

        assert_eq!(got, json!([false, true]));
    }

    #[test]
    fn a_throwing_invalid_listener_is_reported_once() {
        let (got, host) = member_json(
            r"
            const input = mk('input');
            input.setAttribute('required', '');
            __inca_test_add__(input.__node_id, 'invalid', () => {
                throw new Error('boom');
            });
            return input.checkValidity();
            ",
        );

        assert_eq!(got, json!(false));
        assert_eq!(host.js.with(|js, ()| js.failures.len(), ()), 1);
    }

    #[test]
    fn invalid_with_no_listener_takes_no_event_id() {
        let (_, host) = member_json(
            r"
            const input = mk('input');
            input.setAttribute('required', '');
            return input.checkValidity();
            ",
        );

        let next = host
            .document
            .with_mut(|document, ()| document.next_event_id(), ());
        assert_eq!(next, 1);
    }

    #[rstest]
    #[case::no_listener("")]
    #[case::listener("__inca_test_add__(input.__node_id, 'invalid', () => {});")]
    fn report_validity_focuses_an_invalid_control(#[case] listen: &str) {
        let (got, host) = member_json(&format!(
            r"
            const input = mk('input');
            input.setAttribute('required', '');
            {listen}
            input.reportValidity();
            return input.__node_id;
            "
        ));

        let input = NodeId::try_from(got.as_u64().unwrap()).unwrap();
        assert_eq!(focus_of(&host), (Some(input), true));
    }

    #[rstest]
    #[case::canceled("__inca_test_add__(input.__node_id, 'invalid', (e) => e.preventDefault());")]
    #[case::valid("input.value = 'a';")]
    fn report_validity_leaves_the_focus_alone(#[case] change: &str) {
        let (_, host) = member_json(&format!(
            r"
            const input = mk('input');
            input.setAttribute('required', '');
            {change}
            return input.reportValidity();
            "
        ));

        assert_eq!(focus_of(&host), (None, false));
    }

    #[test]
    fn report_validity_of_a_detached_control_asks_for_no_focus() {
        let (engine, host) = engine_with_bindings();
        engine
            .eval::<()>(
                r"
                globalThis.out = [];
                globalThis.input = __inca_native__.createNode('input')[0];
                input.setAttribute('required', '');
                __inca_test_add__(input.__node_id, 'invalid', () => out.push('invalid'));
                ",
            )
            .unwrap();
        let revision = || host.document.with(|document, ()| document.revision(), ());
        let before = revision();

        let got = json_of(&engine, "[input.reportValidity(), out]");

        assert_eq!(got, json!([false, ["invalid"]]));
        assert_eq!(revision(), before);
    }

    #[test]
    fn an_invalid_listener_may_change_the_document() {
        let (got, _host) = member_json(
            r"
            const out = [];
            const input = mk('input');
            input.setAttribute('required', '');
            __inca_test_add__(input.__node_id, 'invalid', () => {
                input.setCustomValidity('x');
                mk('div');
                out.push(n.validityState(input.__node_id).customError);
            });
            input.reportValidity();
            return out;
            ",
        );

        assert_eq!(got, json!([true]));
    }

    #[test]
    fn reading_the_validity_fires_and_queues_no_event() {
        let (got, host) = member_json(
            r"
            const out = [];
            const input = mk('input');
            input.setAttribute('required', '');
            __inca_test_add__(input.__node_id, 'invalid', () => out.push('invalid'));
            input.willValidate;
            input.validationMessage;
            n.validityState(input.__node_id).valid;
            return out;
            ",
        );

        assert_eq!(got, json!([]));
        let next = host
            .document
            .with_mut(|document, ()| document.next_event_id(), ());
        assert_eq!(next, 1);
    }

    #[rstest]
    #[case::removes_the_control("n.removeChild(body, input.__node_id);")]
    #[case::fixes_the_value("input.value = 'a';")]
    fn a_listener_leaves_the_answer_decided_before_the_event(#[case] change: &str) {
        let (got, _host) = member_json(&format!(
            r"
            return ['checkValidity', 'reportValidity'].map((method) => {{
                const input = mk('input');
                input.setAttribute('required', '');
                __inca_test_add__(input.__node_id, 'invalid', () => {{
                    {change}
                }});
                return input[method]();
            }});
            "
        ));

        assert_eq!(got, json!([false, false]));
    }

    #[rstest]
    #[case::check_validity("checkValidity")]
    #[case::report_validity("reportValidity")]
    fn invalid_nests_43_times_and_then_fires_no_more(#[case] method: &str) {
        let (got, depth) = member_json_with_the_host_stack(
            &format!(
                r"
                const input = mk('input');
                input.setAttribute('required', '');
                let runs = 0;
                const nested = [];
                __inca_test_add__(input.__node_id, 'invalid', () => {{
                    runs += 1;
                    nested.push(input.{method}());
                }});
                const first = [input.{method}(), runs, nested.length, nested.some(Boolean)];
                runs = 0;
                input.{method}();
                return [first, runs];
                "
            ),
            |host| host.js.with(|js, ()| js.invalid_depth, ()),
        );

        assert_eq!(got[0], json!([false, 43, 43, false]));
        assert_eq!(got[1], json!(43));
        assert_eq!(depth, 0);
    }

    #[test]
    fn report_validity_does_not_focus_a_control_whose_event_the_depth_limit_left_out() {
        let (got, focus) = member_json_with_the_host_stack(
            r"
            const chain = Array.from({ length: 44 }, () => {
                const input = mk('input');
                input.setAttribute('required', '');
                return input;
            });
            chain.forEach((input, at) => {
                __inca_test_add__(input.__node_id, 'invalid', (e) => {
                    e.preventDefault();
                    chain[at + 1]?.reportValidity();
                });
            });
            chain[0].reportValidity();
            return chain[43].__node_id;
            ",
            |host| focus_of(host).0,
        );

        let last = NodeId::try_from(got.as_u64().unwrap()).unwrap();
        assert_ne!(focus, Some(last));
    }

    #[test]
    fn report_validity_focuses_the_control_after_nested_invalid_events() {
        let (got, host) = member_json(
            r"
            const other = mk('input');
            other.focus();
            const input = mk('input');
            input.setAttribute('required', '');
            __inca_test_add__(input.__node_id, 'invalid', () => {
                input.reportValidity();
            });
            input.reportValidity();
            return input.__node_id;
            ",
        );

        let input = NodeId::try_from(got.as_u64().unwrap()).unwrap();
        assert_eq!(focus_of(&host), (Some(input), true));
    }

    #[rstest]
    #[case::check_validity("checkValidity")]
    #[case::report_validity("reportValidity")]
    fn a_validity_call_leaves_a_pristine_control_without_user_validity(#[case] method: &str) {
        let (got, _host) = member_json(&format!(
            r"
            const form = mk('form');
            const fieldset = loose('fieldset');
            const input = loose('input');
            n.appendChild(form.__node_id, fieldset.__node_id);
            n.appendChild(fieldset.__node_id, input.__node_id);
            input.setAttribute('required', '');
            input.{method}();
            return [input, fieldset, form]
                .map((el) => [el.matches(':invalid'), el.matches(':user-invalid')]);
            "
        ));

        let row = json!([true, false]);
        assert_eq!(got, json!([row, row, row]));
    }
}
