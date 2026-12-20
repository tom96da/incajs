// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The members of `HTMLInputElement`: `value`, `defaultValue`, the selection members and the
//! validation members.

use std::rc::Rc;

use rquickjs::{Coerced, Ctx, Exception, FromJs, Result as JsResult};

use inca_document::{DocumentState, ValueModeError};
use inca_jsenv::class::text_or_empty;
use inca_jsenv::required_prototype;
use inca_node::NodeId;
use inca_node::form::InputKind;

use super::selection::{SelectionTarget, install_selection_members};
use super::validation::{ValidationTarget, install_validation_members};
use crate::bindings::Host;
use crate::bindings::members::accessor;
use crate::node::handle::HTML_ELEMENT;

/// The input types that the selection members apply to.
static INPUT_SELECTION: SelectionTarget = SelectionTarget {
    tag: "input",
    selection_applies: InputKind::selection_applies,
    select_applies: InputKind::select_applies,
};

static INPUT_VALIDATION: ValidationTarget = ValidationTarget { tag: "input" };

/// Defines `value`, `defaultValue`, the selection members and the validation members on the
/// prototype of `HTMLInputElement`.
pub(crate) fn install_input_members(ctx: &Ctx<'_>, host: &Rc<Host>) -> JsResult<()> {
    let proto = required_prototype(ctx, "HTMLInputElement")?;
    accessor(
        ctx,
        &proto,
        host,
        "value",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            let Some(input) = is_input(host, node) else {
                return Ok(String::new());
            };
            input_only(ctx, input, node)?;
            Ok(host.document.with(DocumentState::input_value, node))
        },
        |ctx, host, node, _, value| {
            let text = text_or_empty(ctx, &value)?;
            let Some(input) = is_input(host, node) else {
                return Ok(());
            };
            input_only(ctx, input, node)?;
            let written = host.document.with_mut(
                |document, (node, text): (_, String)| document.set_input_value(node, &text),
                (node, text),
            );
            written.map_err(|ValueModeError::Filename| {
                Exception::throw_dom(
                    ctx,
                    "InvalidStateError",
                    "a file input takes only an empty value",
                )
            })
        },
    )?;
    accessor(
        ctx,
        &proto,
        host,
        "defaultValue",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            let Some(input) = is_input(host, node) else {
                return Ok(String::new());
            };
            input_only(ctx, input, node)?;
            Ok(host
                .document
                .with(
                    |document, node| {
                        let value = document.tree().get(node)?.attributes().get("value")?;
                        Some(value.text())
                    },
                    node,
                )
                .unwrap_or_default())
        },
        |ctx, host, node, _, value| {
            let Coerced(text) = Coerced::<String>::from_js(ctx, value)?;
            let Some(input) = is_input(host, node) else {
                return Ok(());
            };
            input_only(ctx, input, node)?;
            // The node is in the tree, so the write cannot fail.
            host.document.with_mut(
                |document, (node, text): (_, String)| {
                    let _ = document.set_attribute(node, "value", text);
                },
                (node, text),
            );
            Ok(())
        },
    )?;
    install_selection_members(ctx, host, &proto, &INPUT_SELECTION)?;
    install_validation_members(ctx, host, &proto, &INPUT_VALIDATION)
}

/// Whether the node `node` is an `input`, `None` for a freed node.
fn is_input(host: &Host, node: NodeId) -> Option<bool> {
    host.document.with(
        |document, node| Some(document.tree().get(node)?.is_html("input")),
        node,
    )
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

    use rstest::rstest;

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

    #[rstest]
    #[case::new_checkbox("checkbox", None, "on")]
    #[case::checkbox_with_value("checkbox", Some("b"), "b")]
    #[case::hidden_without_value("hidden", None, "")]
    #[case::file("file", Some("b"), "")]
    fn value_reads_by_the_value_mode_of_the_type(
        #[case] kind: &str,
        #[case] attribute: Option<&str>,
        #[case] want: &str,
    ) {
        let set = attribute.map_or_else(String::new, |value| {
            format!("input.setAttribute('value', '{value}');")
        });
        let (got, _host) = member_json(&format!(
            r"
            const input = mk('input');
            input.setAttribute('type', '{kind}');
            {set}
            return input.value;
            "
        ));

        assert_eq!(got, json!(want));
    }

    #[rstest]
    #[case::checkbox("checkbox")]
    #[case::hidden("hidden")]
    #[case::button("button")]
    fn a_value_write_in_a_default_mode_writes_the_attribute(#[case] kind: &str) {
        let (got, _host) = member_json(&format!(
            r"
            const input = mk('input');
            input.setAttribute('type', '{kind}');
            input.value = 'b';
            return input.getAttribute('value');
            "
        ));

        assert_eq!(got, json!("b"));
    }

    #[test]
    fn a_file_input_takes_an_empty_value_and_throws_for_any_other() {
        let (got, _host) = member_json(
            r"
            const input = mk('input');
            input.setAttribute('type', 'file');
            input.value = '';
            try {
                input.value = 'x';
            } catch (e) {
                return [e.name, e.message];
            }
            ",
        );

        assert_eq!(
            got,
            json!([
                "InvalidStateError",
                "a file input takes only an empty value"
            ])
        );
    }

    #[test]
    fn default_value_reads_and_writes_the_value_attribute() {
        let (got, _host) = member_json(
            r"
            const input = mk('input');
            const before = input.defaultValue;
            input.defaultValue = 'a';
            return [before, input.defaultValue, input.getAttribute('value')];
            ",
        );

        assert_eq!(got, json!(["", "a", "a"]));
    }
}
