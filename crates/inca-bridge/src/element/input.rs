// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The members of `HTMLInputElement`: `value`, `defaultValue`, `type`, the checkedness members, the
//! selection members, the validation members and the step methods.

use std::rc::Rc;

use rquickjs::{Coerced, Ctx, Exception, FromJs, Object, Result as JsResult, Value};

use inca_document::{DocumentState, ValueModeError};
use inca_jsenv::class::text_or_empty;
use inca_jsenv::required_prototype;
use inca_node::NodeId;
use inca_node::form::{InputKind, StepCall, StepError, input_kind};

use super::selection::{SelectionTarget, install_selection_members};
use super::validation::{ValidationTarget, install_validation_members};
use crate::bindings::Host;
use crate::bindings::members::{accessor, method};
use crate::node::handle::HTML_ELEMENT;

/// The input types that the selection members apply to.
static INPUT_SELECTION: SelectionTarget = SelectionTarget {
    tag: "input",
    selection_applies: InputKind::selection_applies,
    select_applies: InputKind::select_applies,
};

static INPUT_VALIDATION: ValidationTarget = ValidationTarget { tag: "input" };

/// Defines `value`, `defaultValue`, `type`, the checkedness, selection, validation and step members
/// on the prototype of `HTMLInputElement`.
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
    install_checkedness_members(ctx, host, &proto)?;
    install_type_member(ctx, host, &proto)?;
    install_selection_members(ctx, host, &proto, &INPUT_SELECTION)?;
    install_step_members(ctx, host, &proto)?;
    install_validation_members(ctx, host, &proto, &INPUT_VALIDATION)
}

/// Defines `checked`, `defaultChecked` and `indeterminate`. None of them fires an event.
fn install_checkedness_members<'js>(
    ctx: &Ctx<'js>,
    host: &Rc<Host>,
    proto: &Object<'js>,
) -> JsResult<()> {
    accessor(
        ctx,
        proto,
        host,
        "checked",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            let Some(input) = is_input(host, node) else {
                return Ok(false);
            };
            input_only(ctx, input, node)?;
            Ok(host
                .document
                .with(|document, node| document.tree().checkedness(node), node))
        },
        |ctx, host, node, _, value| {
            let Coerced(checked) = Coerced::<bool>::from_js(ctx, value)?;
            let Some(input) = is_input(host, node) else {
                return Ok(());
            };
            input_only(ctx, input, node)?;
            host.document.with_mut(
                |document, (node, checked)| document.set_checkedness(node, checked),
                (node, checked),
            );
            Ok(())
        },
    )?;
    accessor(
        ctx,
        proto,
        host,
        "defaultChecked",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            let Some(input) = is_input(host, node) else {
                return Ok(false);
            };
            input_only(ctx, input, node)?;
            Ok(host.document.with(
                |document, node| {
                    document
                        .tree()
                        .get(node)
                        .is_some_and(|node| node.attributes().get("checked").is_some())
                },
                node,
            ))
        },
        |ctx, host, node, _, value| {
            let Coerced(checked) = Coerced::<bool>::from_js(ctx, value)?;
            let Some(input) = is_input(host, node) else {
                return Ok(());
            };
            input_only(ctx, input, node)?;
            // The node is in the tree, so the write cannot fail.
            host.document.with_mut(
                |document, (node, checked)| {
                    let _ = if checked {
                        document.set_attribute(node, "checked", String::new())
                    } else {
                        document.remove_attribute(node, "checked")
                    };
                },
                (node, checked),
            );
            Ok(())
        },
    )?;
    accessor(
        ctx,
        proto,
        host,
        "indeterminate",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            let Some(input) = is_input(host, node) else {
                return Ok(false);
            };
            input_only(ctx, input, node)?;
            Ok(host
                .document
                .with(|document, node| document.tree().indeterminate(node), node))
        },
        |ctx, host, node, _, value| {
            let Coerced(indeterminate) = Coerced::<bool>::from_js(ctx, value)?;
            let Some(input) = is_input(host, node) else {
                return Ok(());
            };
            input_only(ctx, input, node)?;
            host.document.with_mut(
                |document, (node, indeterminate)| {
                    document.set_indeterminate(node, indeterminate);
                },
                (node, indeterminate),
            );
            Ok(())
        },
    )
}

/// Defines `type`, which reads the keyword of the state of the attribute.
fn install_type_member<'js>(ctx: &Ctx<'js>, host: &Rc<Host>, proto: &Object<'js>) -> JsResult<()> {
    accessor(
        ctx,
        proto,
        host,
        "type",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            let Some(input) = is_input(host, node) else {
                return Ok(String::new());
            };
            input_only(ctx, input, node)?;
            Ok(host.document.with(
                |document, node| {
                    let Some(input) = document.tree().get(node) else {
                        return String::new();
                    };
                    match input.attributes().get("type") {
                        // Every other state has its attribute value, in lower case, as keyword.
                        Some(value) if input_kind(input) != InputKind::Text => {
                            value.text().to_ascii_lowercase()
                        }
                        _ => "text".to_owned(),
                    }
                },
                node,
            ))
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
                    let _ = document.set_attribute(node, "type", text);
                },
                (node, text),
            );
            Ok(())
        },
    )
}

/// Defines `stepUp` and `stepDown`. Neither fires `input` or `change`.
fn install_step_members<'js>(ctx: &Ctx<'js>, host: &Rc<Host>, proto: &Object<'js>) -> JsResult<()> {
    for (name, up) in [("stepUp", true), ("stepDown", false)] {
        method(
            ctx,
            proto,
            host,
            name,
            0,
            &HTML_ELEMENT,
            move |ctx, host, node, _, args| {
                let Some(input) = is_input(host, node) else {
                    return Ok(());
                };
                input_only(ctx, input, node)?;
                // `n` wraps to 32 bits, and a fraction is cut.
                let n = match args.first().filter(|value| !value.is_undefined()) {
                    Some(value) => Coerced::<i32>::from_js(ctx, Value::clone(value))?.0,
                    None => 1,
                };
                let call = StepCall {
                    up,
                    n,
                    by_key: false,
                };
                host.document
                    .with_mut(
                        |document, (node, call)| document.step_input(node, call, false),
                        (node, call),
                    )
                    .map(drop)
                    .map_err(|error| step_error(ctx, error))
            },
        )?;
    }
    Ok(())
}

/// The `InvalidStateError` of a step that `error` refuses.
fn step_error(ctx: &Ctx<'_>, error: StepError) -> rquickjs::Error {
    let message = match error {
        StepError::NotApplicable => {
            "this type of input has no step. set a number, range, date or time type"
        }
        StepError::NoStep => "a step of any allows no step. set step to a number",
    };
    Exception::throw_dom(ctx, "InvalidStateError", message)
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

    use crate::test_support::{member_error, member_json};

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

    #[rstest]
    #[case::string("'x'", true)]
    #[case::empty_string("''", false)]
    fn a_checked_write_sets_only_the_checkedness_by_truthiness(
        #[case] value: &str,
        #[case] want: bool,
    ) {
        let start = !want;
        let (got, _host) = member_json(&format!(
            r"
            const input = mk('input');
            input.setAttribute('type', 'checkbox');
            input.checked = {start};
            const before = input.checked;
            input.checked = {value};
            return [before, input.checked, input.hasAttribute('checked')];
            "
        ));

        assert_eq!(got, json!([start, want, false]));
    }

    #[test]
    fn default_checked_reflects_the_checked_attribute() {
        let (got, _host) = member_json(
            r"
            const input = mk('input');
            const read = () => [input.defaultChecked, input.getAttribute('checked')];
            const before = read();
            input.defaultChecked = 1;
            const set = read();
            input.defaultChecked = 0;
            return [before, set, read()];
            ",
        );

        assert_eq!(got, json!([[false, null], [true, ""], [false, null]]));
    }

    #[rstest]
    #[case::checkbox("checkbox")]
    #[case::text("text")]
    fn indeterminate_reads_the_boolean_it_was_given(#[case] kind: &str) {
        let (got, _host) = member_json(&format!(
            r"
            const input = mk('input');
            input.setAttribute('type', '{kind}');
            const before = input.indeterminate;
            input.indeterminate = 'x';
            const set = input.indeterminate;
            input.indeterminate = '';
            return [before, set, input.indeterminate];
            "
        ));

        assert_eq!(got, json!([false, true, false]));
    }

    #[rstest]
    #[case::missing(None, "text")]
    #[case::unknown(Some("bogus"), "text")]
    #[case::mixed_case(Some("CheckBox"), "checkbox")]
    fn type_reads_the_keyword_of_the_state(#[case] attribute: Option<&str>, #[case] want: &str) {
        let set = attribute.map_or_else(String::new, |value| {
            format!("input.setAttribute('type', '{value}');")
        });
        let (got, _host) = member_json(&format!(
            r"
            const input = mk('input');
            {set}
            return input.type;
            "
        ));

        assert_eq!(got, json!(want));
    }

    #[test]
    fn a_type_write_writes_the_attribute() {
        let (got, _host) = member_json(
            r"
            const input = mk('input');
            input.type = 'Radio';
            return [input.getAttribute('type'), input.type];
            ",
        );

        assert_eq!(got, json!(["Radio", "radio"]));
    }

    #[rstest]
    #[case::checked("checked")]
    #[case::default_checked("defaultChecked")]
    #[case::indeterminate("indeterminate")]
    #[case::type_member("type")]
    fn a_state_member_on_a_div_throws_a_type_error(#[case] member: &str) {
        let (got, _host) = member_json(&format!(
            r"
            const P = HTMLInputElement.prototype;
            const property = Object.getOwnPropertyDescriptor(P, '{member}');
            const div = mk('div');
            const thrown = (call) => {{
                try {{
                    call();
                    return 'none';
                }} catch (e) {{
                    return e.name;
                }}
            }};
            return [
                thrown(() => property.get.call(div)),
                thrown(() => property.set.call(div, 'x')),
            ];
            "
        ));

        assert_eq!(got, json!(["TypeError", "TypeError"]));
    }

    #[test]
    fn a_state_member_of_a_freed_input_gives_the_default() {
        let (got, _host) = member_json(
            r"
            const input = mk('input');
            input.type = 'checkbox';
            input.checked = true;
            input.defaultChecked = true;
            input.indeterminate = true;
            free(input);
            input.checked = true;
            input.defaultChecked = true;
            input.indeterminate = true;
            input.type = 'radio';
            return [input.checked, input.defaultChecked, input.indeterminate, input.type];
            ",
        );

        assert_eq!(got, json!([false, false, false, ""]));
    }

    #[rstest]
    #[case::step_any("number", "any")]
    #[case::text_input("text", "1")]
    fn a_step_that_the_input_does_not_allow_throws(#[case] kind: &str, #[case] step: &str) {
        let got = member_error(&format!(
            r"
            const input = mk('input');
            input.setAttribute('type', '{kind}');
            input.setAttribute('step', '{step}');
            input.stepUp();
            "
        ));

        assert_eq!(got, "InvalidStateError");
    }

    #[test]
    fn a_step_method_on_another_element_throws_a_type_error() {
        let got = member_error("n.interfacePrototypes().HTMLInputElement.stepUp.call(mk('div'));");

        assert_eq!(got, "TypeError");
    }

    #[rstest]
    #[case::missing_is_one("stepUp()", "11")]
    #[case::undefined_is_one("stepUp(undefined)", "11")]
    #[case::fraction_is_cut("stepUp(2.9)", "12")]
    #[case::wraps_at_32_bits("stepUp(2 ** 32 + 1)", "11")]
    fn a_step_count_converts_as_a_long(#[case] call: &str, #[case] want: &str) {
        let (got, _host) = member_json(&format!(
            r"
            const input = mk('input');
            input.setAttribute('type', 'number');
            input.value = '10';
            input.{call};
            return input.value;
            "
        ));

        assert_eq!(got, json!(want));
    }

    #[test]
    fn step_down_subtracts_its_count_of_steps() {
        let (got, _host) = member_json(
            r"
            const input = mk('input');
            input.setAttribute('type', 'number');
            input.value = '10';
            input.stepDown(3);
            return input.value;
            ",
        );

        assert_eq!(got, json!("7"));
    }

    #[test]
    fn a_step_of_a_freed_input_does_not_throw() {
        let (got, _host) = member_json(
            r"
            const input = mk('input');
            input.setAttribute('type', 'number');
            free(input);
            input.stepUp();
            input.stepDown();
            return 'returned';
            ",
        );

        assert_eq!(got, json!("returned"));
    }

    #[test]
    fn a_script_step_fires_no_event() {
        let (got, _host) = member_json(
            r"
            const input = mk('input');
            input.setAttribute('type', 'number');
            const seen = [];
            for (const type of ['beforeinput', 'input', 'change']) {
                __inca_test_listen__(input.__node_id, type, () => seen.push(type));
            }
            input.stepUp();
            return [input.value, seen];
            ",
        );

        assert_eq!(got, json!(["1", []]));
    }
}
