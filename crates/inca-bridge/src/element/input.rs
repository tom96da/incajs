// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The members of `HTMLInputElement`: `value` and the selection members.

use std::rc::Rc;

use rquickjs::convert::Coerced;
use rquickjs::{Ctx, Exception, FromJs, Result as JsResult};

use inca_jsenv::required_prototype;
use inca_node::NodeId;
use inca_node::form::InputKind;

use super::selection::{SelectionTarget, install_selection_members};
use crate::bindings::Host;
use crate::bindings::members::accessor;
use crate::node::handle::HTML_ELEMENT;

/// The input types that the selection members apply to.
static INPUT_SELECTION: SelectionTarget = SelectionTarget {
    tag: "input",
    selection_applies: InputKind::selection_applies,
    select_applies: InputKind::select_applies,
};

/// Defines `value` and the selection members on the prototype of `HTMLInputElement`.
pub(crate) fn install_input_members(ctx: &Ctx<'_>, host: &Rc<Host>) -> JsResult<()> {
    let proto = required_prototype(ctx, "HTMLInputElement")?;
    accessor(
        ctx,
        &proto,
        host,
        "value",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            let document = host.document.borrow();
            let Some(element) = document.tree().get(node) else {
                return Ok(String::new());
            };
            input_only(ctx, element.is_html("input"), node)?;
            Ok(document
                .text_control(node)
                .map_or_else(String::new, |state| state.value().to_owned()))
        },
        |ctx, host, node, _, value| {
            let text = if value.is_null() {
                String::new()
            } else {
                Coerced::<String>::from_js(ctx, value)?.0
            };
            let mut document = host.document.borrow_mut();
            let Some(element) = document.tree().get(node) else {
                return Ok(());
            };
            input_only(ctx, element.is_html("input"), node)?;
            document.set_text_control_value(node, &text, cfg!(target_os = "macos"));
            Ok(())
        },
    )?;
    install_selection_members(ctx, host, &proto, &INPUT_SELECTION)
}

/// Throws a `TypeError` unless the receiver `node` is an `input`.
fn input_only(ctx: &Ctx<'_>, is_input: bool, node: NodeId) -> JsResult<()> {
    if is_input {
        return Ok(());
    }
    let message = format!("node {node} is not an input. call the member on an input element");
    Err(Exception::throw_type(ctx, &message))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;

    use crate::test_support::member_json;

    #[test]
    fn value_reads_what_it_wrote_without_line_breaks() {
        let (got, _host) = member_json(
            r"
            const input = mk('input');
            const before = input.value;
            input.value = 'a\nb';
            return [before, input.value];
            ",
        );

        assert_eq!(got, json!(["", "ab"]));
    }

    #[test]
    fn value_of_a_freed_input_reads_empty() {
        let (got, _host) = member_json(
            r"
            const input = mk('input');
            input.value = 'abc';
            free(input);
            return input.value;
            ",
        );

        assert_eq!(got, json!(""));
    }
}
