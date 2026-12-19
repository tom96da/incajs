// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The members of `HTMLTextAreaElement`: `value`, `defaultValue`, `textLength`, `type`, the
//! reflected content attributes, the selection members and the validation members. A member of a
//! node the host has freed reads the default of its type and does nothing on a write.

use std::rc::Rc;

use rquickjs::convert::Coerced;
use rquickjs::{Ctx, Exception, FromJs, IntoJs, Result as JsResult, Value};

use inca_document::{ReflectError, ReflectKind, Reflected, TEXT_AREA_REFLECTIONS};
use inca_jsenv::class::text_or_empty;
use inca_jsenv::required_prototype;
use inca_node::NodeId;

use super::selection::{SelectionTarget, install_selection_members};
use super::validation::{ValidationTarget, install_validation_members};
use crate::bindings::Host;
use crate::bindings::convert::{saturated, unsigned};
use crate::bindings::members::{Shared, accessor, getter};
use crate::node::handle::HTML_ELEMENT;

/// The selection members apply to every `textarea`, whatever its attributes.
static TEXT_AREA_SELECTION: SelectionTarget = SelectionTarget {
    tag: "textarea",
    selection_applies: |_| true,
    select_applies: |_| true,
};

static TEXT_AREA_VALIDATION: ValidationTarget = ValidationTarget { tag: "textarea" };

/// Defines the members of `HTMLTextAreaElement` on its prototype.
pub(crate) fn install_textarea_members(ctx: &Ctx<'_>, host: &Rc<Host>) -> JsResult<()> {
    let proto = required_prototype(ctx, "HTMLTextAreaElement")?;
    accessor(
        ctx,
        &proto,
        host,
        "value",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            if !is_live(ctx, host, node)? {
                return Ok(String::new());
            }
            Ok(host.document.with(
                |document, node| {
                    document
                        .text_control(node)
                        .map_or_else(String::new, |state| state.value().to_owned())
                },
                node,
            ))
        },
        |ctx, host, node, _, value| {
            let text = text_or_empty(ctx, &value)?;
            if is_live(ctx, host, node)? {
                host.document.with_mut(
                    |document, (node, text): (_, String)| {
                        document.set_text_control_value(node, &text, cfg!(target_os = "macos"));
                    },
                    (node, text),
                );
            }
            Ok(())
        },
    )?;
    getter(
        ctx,
        &proto,
        host,
        "defaultValue",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            if !is_live(ctx, host, node)? {
                return Ok(String::new());
            }
            Ok(host.document.with(
                |document, node| document.tree().child_text_content(node).unwrap_or_default(),
                node,
            ))
        },
    )?;
    getter(
        ctx,
        &proto,
        host,
        "textLength",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            if !is_live(ctx, host, node)? {
                return Ok(0);
            }
            Ok(saturated(host.document.with(
                |document, node| {
                    document
                        .text_control(node)
                        .map_or(0, inca_document::TextControlState::len_utf16)
                },
                node,
            )))
        },
    )?;
    getter(
        ctx,
        &proto,
        host,
        "type",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            Ok(if is_live(ctx, host, node)? {
                "textarea"
            } else {
                ""
            })
        },
    )?;
    install_reflections(ctx, host, &proto)?;
    install_selection_members(ctx, host, &proto, &TEXT_AREA_SELECTION)?;
    install_validation_members(ctx, host, &proto, &TEXT_AREA_VALIDATION)
}

/// Defines one accessor for each row of the reflected members.
fn install_reflections<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    proto: &rquickjs::Object<'js>,
) -> JsResult<()> {
    for row in TEXT_AREA_REFLECTIONS {
        accessor(
            ctx,
            proto,
            host,
            row.idl,
            &HTML_ELEMENT,
            move |ctx, host, node, _| {
                is_live(ctx, host, node)?;
                let value = host.document.with(
                    |document, (node, row)| document.reflected(node, &row),
                    (node, row),
                );
                reflected_to_js(ctx, value)
            },
            move |ctx, host, node, _, value| {
                let live = is_live(ctx, host, node)?;
                let value = reflected_from_js(ctx, row.kind, value)?;
                if !live {
                    return Ok(());
                }
                let written = host.document.with_mut(
                    |document, (node, row, value)| document.set_reflected(node, &row, value),
                    (node, row, value),
                );
                written.map_err(|ReflectError::IndexSize| {
                    Exception::throw_dom(
                        ctx,
                        "IndexSizeError",
                        "the value is negative. pass zero or a positive number",
                    )
                })
            },
        )?;
    }
    Ok(())
}

/// Whether the host still has the receiver `node`. Throws a `TypeError` unless a live node is an
/// HTML `textarea`.
fn is_live(ctx: &Ctx<'_>, host: &Shared, node: NodeId) -> JsResult<bool> {
    let Some(is_textarea) = host.document.with(
        |document, node| Some(document.tree().get(node)?.is_html("textarea")),
        node,
    ) else {
        return Ok(false);
    };
    if !is_textarea {
        let message =
            format!("node {node} is not a textarea. call the member on a textarea element");
        return Err(Exception::throw_type(ctx, &message));
    }
    Ok(true)
}

fn reflected_to_js<'js>(ctx: &Ctx<'js>, value: Reflected) -> JsResult<Value<'js>> {
    match value {
        Reflected::Text(text) => text.into_js(ctx),
        Reflected::Boolean(flag) => flag.into_js(ctx),
        Reflected::Long(number) => number.into_js(ctx),
        Reflected::UnsignedLong(number) => number.into_js(ctx),
    }
}

/// The value that the conversion of the type of `kind` makes of `value`.
fn reflected_from_js<'js>(
    ctx: &Ctx<'js>,
    kind: ReflectKind,
    value: Value<'js>,
) -> JsResult<Reflected> {
    Ok(match kind {
        ReflectKind::Text | ReflectKind::AutofillSetter => {
            Reflected::Text(Coerced::<String>::from_js(ctx, value)?.0)
        }
        ReflectKind::Boolean => Reflected::Boolean(Coerced::<bool>::from_js(ctx, value)?.0),
        ReflectKind::PositiveWithFallback(_) => {
            Reflected::UnsignedLong(unsigned(Coerced::<i32>::from_js(ctx, value)?))
        }
        ReflectKind::NonNegative => Reflected::Long(Coerced::<i32>::from_js(ctx, value)?.0),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;
    use serde_json::json;

    use crate::test_support::{member_error, member_json};

    /// The result of `body` over `mk('textarea')` named `ta`.
    fn on_textarea(body: &str) -> serde_json::Value {
        member_json(&format!("const ta = mk('textarea');\n{body}")).0
    }

    #[test]
    fn value_reads_empty_on_a_new_textarea() {
        assert_eq!(on_textarea("return ta.value;"), json!(""));
    }

    #[test]
    fn value_reads_back_the_written_text() {
        let got = on_textarea(
            r"
            ta.value = 'a\nb';
            return ta.value;
            ",
        );

        assert_eq!(got, json!("a\nb"));
    }

    #[test]
    fn value_set_to_null_reads_empty() {
        let got = on_textarea(
            r"
            ta.value = 'x';
            ta.value = null;
            return ta.value;
            ",
        );

        assert_eq!(got, json!(""));
    }

    #[test]
    fn value_set_to_the_same_text_keeps_the_selection() {
        let got = on_textarea(
            r"
            ta.value = 'abc';
            ta.setSelectionRange(1, 2);
            ta.value = 'abc';
            return [ta.selectionStart, ta.selectionEnd];
            ",
        );

        assert_eq!(got, json!([1, 2]));
    }

    #[test]
    fn text_length_counts_utf16_units() {
        let got = on_textarea(
            r"
            ta.value = 'a😀';
            return ta.textLength;
            ",
        );

        assert_eq!(got, json!(3));
    }

    #[test]
    fn type_reads_textarea() {
        assert_eq!(on_textarea("return ta.type;"), json!("textarea"));
    }

    #[test]
    fn default_value_reads_the_child_text_content() {
        let got = on_textarea(
            r"
            const text = n.createNode('#text')[0];
            n.setCharacterData(text.__node_id, 'hi');
            n.appendChild(ta.__node_id, text.__node_id);
            return ta.defaultValue;
            ",
        );

        assert_eq!(got, json!("hi"));
    }

    #[test]
    fn the_selection_members_apply_whatever_the_type_attribute_says() {
        let got = on_textarea(
            r"
            ta.setAttribute('type', 'email');
            ta.value = 'abc';
            ta.setSelectionRange(1, 2);
            return [ta.selectionStart, ta.selectionEnd];
            ",
        );

        assert_eq!(got, json!([1, 2]));
    }

    #[test]
    fn a_zero_rows_write_reads_back_the_default_and_stores_it() {
        let got = on_textarea(
            r"
            ta.rows = 0;
            return [ta.rows, ta.getAttribute('rows')];
            ",
        );

        assert_eq!(got, json!([2, "2"]));
    }

    #[test]
    fn a_true_boolean_write_sets_the_empty_attribute() {
        let got = on_textarea(
            r"
            ta.readOnly = true;
            return [ta.readOnly, ta.getAttribute('readonly')];
            ",
        );

        assert_eq!(got, json!([true, ""]));
    }

    #[test]
    fn a_false_boolean_write_removes_the_attribute() {
        let got = on_textarea(
            r"
            ta.readOnly = true;
            ta.readOnly = false;
            return [ta.readOnly, ta.hasAttribute('readonly')];
            ",
        );

        assert_eq!(got, json!([false, false]));
    }

    #[test]
    fn a_negative_max_length_write_throws_index_size() {
        let got = on_textarea(
            r"
            let name = 'none';
            try {
                ta.maxLength = -1;
            } catch (e) {
                name = e.name;
            }
            return name;
            ",
        );

        assert_eq!(got, json!("IndexSizeError"));
    }

    #[test]
    fn an_autocomplete_write_reads_back_the_autofill_value() {
        let got = on_textarea(
            r"
            ta.autocomplete = 'Email';
            return [ta.autocomplete, ta.getAttribute('autocomplete')];
            ",
        );

        assert_eq!(got, json!(["Email", "Email"]));
    }

    #[test]
    fn a_text_write_converts_its_argument_to_a_string() {
        let got = on_textarea(
            r"
            ta.name = 5;
            return ta.getAttribute('name');
            ",
        );

        assert_eq!(got, json!("5"));
    }

    #[test]
    fn a_freed_textarea_reads_the_defaults() {
        let got = on_textarea(
            r"
            free(ta);
            return [ta.value, ta.defaultValue, ta.textLength, ta.type, ta.cols, ta.name, ta.maxLength];
            ",
        );

        assert_eq!(got, json!(["", "", 0, "", 20, "", -1]));
    }

    #[test]
    fn a_write_to_a_freed_textarea_does_not_throw() {
        let got = on_textarea(
            r"
            free(ta);
            ta.value = 'x';
            ta.name = 'x';
            ta.maxLength = -1;
            return 'done';
            ",
        );

        assert_eq!(got, json!("done"));
    }

    #[rstest]
    #[case::value_getter("Object.getOwnPropertyDescriptor(P, 'value').get.call(mk('div'))")]
    #[case::value_setter("Object.getOwnPropertyDescriptor(P, 'value').set.call(mk('div'), 'x')")]
    #[case::default_value("Object.getOwnPropertyDescriptor(P, 'defaultValue').get.call(mk('div'))")]
    #[case::text_length("Object.getOwnPropertyDescriptor(P, 'textLength').get.call(mk('div'))")]
    #[case::type_getter("Object.getOwnPropertyDescriptor(P, 'type').get.call(mk('div'))")]
    #[case::reflected_getter("Object.getOwnPropertyDescriptor(P, 'name').get.call(mk('div'))")]
    #[case::reflected_setter("Object.getOwnPropertyDescriptor(P, 'name').set.call(mk('div'), 'x')")]
    fn a_member_on_a_receiver_that_is_no_textarea_throws_a_type_error(#[case] call: &str) {
        let got = member_error(&format!(
            r"
            const P = HTMLTextAreaElement.prototype;
            {call};
            "
        ));

        assert_eq!(got, "TypeError");
    }
}
