// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The members of `HTMLFormElement`: `requestSubmit`, `submit`, `reset`, `checkValidity` and
//! `reportValidity`. A freed form does nothing and has no invalid control.

use std::rc::Rc;

use rquickjs::{Ctx, Exception, Result as JsResult, Value};

use inca_document::DocumentState;
use inca_jsenv::required_prototype;
use inca_node::NodeId;
use inca_node::form::{form_owner, is_submit_button};

use super::validation::{ValidationTarget, target_only};
use crate::bindings::Host;
use crate::bindings::members::{Shared, method};
use crate::event::{not_an_element, report_invalid, reset, submit};
use crate::node::handle::{HTML_ELEMENT, receiver_of};

static FORM: ValidationTarget = ValidationTarget { tag: "form" };

/// Defines the members of `HTMLFormElement` on its prototype.
pub(crate) fn install_form_members(ctx: &Ctx<'_>, host: &Rc<Host>) -> JsResult<()> {
    let proto = required_prototype(ctx, "HTMLFormElement")?;
    method(
        ctx,
        &proto,
        host,
        "requestSubmit",
        0,
        &HTML_ELEMENT,
        |ctx, host, form, _, args| {
            target_only(ctx, host, form, &FORM)?;
            if !host.exists(form) {
                return Ok(());
            }
            let submitter = match args.first() {
                Some(value) if !value.is_undefined() && !value.is_null() => {
                    Some(submit_button_of(ctx, host, form, value)?)
                }
                _ => None,
            };
            submit(ctx, host, form, submitter);
            Ok(())
        },
    )?;
    method(
        ctx,
        &proto,
        host,
        "submit",
        0,
        &HTML_ELEMENT,
        // A submission from `submit()` fires nothing, and the host navigates nowhere.
        |ctx, host, form, _, _| target_only(ctx, host, form, &FORM),
    )?;
    method(
        ctx,
        &proto,
        host,
        "reset",
        0,
        &HTML_ELEMENT,
        |ctx, host, form, _, _| {
            target_only(ctx, host, form, &FORM)?;
            let locked = host.document.with_mut(DocumentState::lock_reset, form);
            if locked {
                reset(ctx, host, form);
                host.document.with_mut(DocumentState::unlock_reset, form);
            }
            Ok(())
        },
    )?;
    for (name, report) in [("checkValidity", false), ("reportValidity", true)] {
        method(
            ctx,
            &proto,
            host,
            name,
            0,
            &HTML_ELEMENT,
            move |ctx, host, form, _, _| {
                target_only(ctx, host, form, &FORM)?;
                let controls = host.document.with(DocumentState::invalid_controls, form);
                Ok(report_invalid(ctx, host, &controls, report).0)
            },
        )?;
    }
    Ok(())
}

/// The node of `value`, a submit button of `form`.
///
/// # Errors
///
/// Throws a `TypeError` for a value that is no HTML element or no submit button, and a
/// `NotFoundError` for a submit button of another form.
fn submit_button_of<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    form: NodeId,
    value: &Value<'js>,
) -> JsResult<NodeId> {
    let (node, ..) = receiver_of(ctx, value, &HTML_ELEMENT).map_err(|_| not_an_element(ctx))?;
    let (button, owner) = host.document.with(
        |document, node| {
            let tree = document.tree();
            (is_submit_button(tree, node), form_owner(tree, node))
        },
        node,
    );
    if !button {
        return Err(Exception::throw_type(
            ctx,
            concat!(
                "requestSubmit needs a submit button. ",
                "pass a button of type submit or an input of type submit or image"
            ),
        ));
    }
    if owner != Some(form) {
        return Err(Exception::throw_dom(
            ctx,
            "NotFoundError",
            "the submitter belongs to another form. pass a submit button of this form",
        ));
    }
    Ok(node)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use inca_node::NodeId;
    use rstest::rstest;
    use serde_json::json;

    use crate::test_support::member_json;
    use crate::tests::focus_of;

    /// A connected `form` with a `submit` listener that pushes into `out`, and `el(tag, parent)`,
    /// which appends a new element to a parent.
    const MOUNT: &str = r"
        const el = (tag, parent) => {
            const child = loose(tag);
            n.appendChild(parent.__node_id, child.__node_id);
            return child;
        };
        const form = mk('form');
        const out = [];
        __inca_test_listen__(form.__node_id, 'submit', () => out.push('submit'));
    ";

    #[rstest]
    #[case::no_argument("", json!(["submit"]))]
    #[case::null("null", json!(["submit"]))]
    #[case::own_button("el('button', form)", json!(["submit"]))]
    #[case::a_div("el('div', form)", json!(["TypeError", "requestSubmit needs a submit button. pass a button of type submit or an input of type submit or image"]))]
    #[case::a_plain_object("({})", json!(["TypeError", "submitter must be an HTML element or null. pass an element of the document"]))]
    #[case::another_forms_button("el('button', mk('form'))", json!(["NotFoundError", "the submitter belongs to another form. pass a submit button of this form"]))]
    fn request_submit_takes_only_a_submit_button_of_the_form(
        #[case] argument: &str,
        #[case] want: serde_json::Value,
    ) {
        let (got, _host) = member_json(&format!(
            r"
            {MOUNT}
            try {{
                form.requestSubmit({argument});
                return out;
            }} catch (e) {{
                return [e.name, e.message];
            }}
            "
        ));

        assert_eq!(got, want);
    }

    #[test]
    fn request_submit_on_a_freed_form_does_nothing() {
        let (got, _host) = member_json(&format!(
            "{MOUNT} free(form); return [form.requestSubmit(el('button', mk('form'))) ?? null, out];"
        ));

        assert_eq!(got, json!([null, []]));
    }

    #[test]
    fn submit_fires_nothing_and_returns_undefined() {
        let (got, _host) = member_json(&format!(
            "{MOUNT} return [form.submit() === undefined, out];"
        ));

        assert_eq!(got, json!([true, []]));
    }

    #[rstest]
    #[case::check_valid("checkValidity", "", json!([true, []]), None)]
    #[case::check_invalid("checkValidity", "a.setCustomValidity('x'); b.setCustomValidity('x');", json!([false, ["a", "b"]]), None)]
    #[case::report_invalid("reportValidity", "a.setCustomValidity('x'); b.setCustomValidity('x');", json!([false, ["a", "b"]]), Some(0))]
    #[case::report_handled("reportValidity", "a.setCustomValidity('x'); __inca_test_listen__(a.__node_id, 'invalid', (e) => e.preventDefault());", json!([false, ["a"]]), None)]
    fn a_form_validity_method_fires_invalid_at_its_invalid_controls(
        #[case] method: &str,
        #[case] setup: &str,
        #[case] want: serde_json::Value,
        #[case] focus: Option<usize>,
    ) {
        let (got, host) = member_json(&format!(
            r"
            {MOUNT}
            const [a, b] = ['a', 'b'].map((key) => {{
                const input = el('input', form);
                __inca_test_listen__(input.__node_id, 'invalid', () => out.push(key));
                return input;
            }});
            {setup}
            const valid = form.{method}();
            return [[valid, out], [a.__node_id, b.__node_id]];
            "
        ));

        assert_eq!(got[0], want);
        let ids: [NodeId; 2] = serde_json::from_value(got[1].clone()).unwrap();
        let want = focus.map(|index| ids[index]);
        // A report asks for the focus with its indication.
        assert_eq!(focus_of(&host), (want, want.is_some()));
        let user_validity = host.document.with(
            |document, id| {
                let state = document.tree().control_state(id);
                state.is_some_and(inca_node::ControlState::has_user_validity)
            },
            ids[0],
        );
        assert!(!user_validity);
    }
}
