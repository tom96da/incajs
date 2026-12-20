// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The selection members that HTML gives a text control: `selectionStart`, `selectionEnd`,
//! `selectionDirection`, `setSelectionRange`, `select` and `setRangeText`. The offsets are UTF-16
//! code units of the value. A member of a node the host has freed reads the default of its type
//! and does nothing.

use rquickjs::convert::Coerced;
use rquickjs::{Ctx, Exception, FromJs, Object, Result as JsResult, Value};

use inca_document::{Direction, RangeError, SelectionMode, TextControlState};
use inca_node::NodeId;
use inca_node::form::{InputKind, input_kind};

use crate::bindings::convert::unsigned;
use crate::bindings::members::{Shared, accessor, method};
use crate::node::handle::HTML_ELEMENT;

/// The element that takes the selection members, and the `input` states the members apply to.
pub(crate) struct SelectionTarget {
    /// The local name of the HTML element whose receivers the members accept.
    pub(crate) tag: &'static str,
    /// Whether the selection members, other than `select`, apply to an `input` state.
    pub(crate) selection_applies: fn(InputKind) -> bool,
    /// Whether `select` applies to an `input` state.
    pub(crate) select_applies: fn(InputKind) -> bool,
}

/// What a member finds on its receiver.
enum Found {
    /// The host has freed the node.
    Freed,
    /// The rule of the member does not apply to the state of the node.
    Inapplicable,
    Applies,
}

/// Looks at the node of a receiver. Throws a `TypeError` unless it is an HTML element named
/// `target.tag`; a freed node has no name to check.
fn found(
    ctx: &Ctx<'_>,
    host: &Shared,
    node: NodeId,
    target: &SelectionTarget,
    applies: fn(InputKind) -> bool,
) -> JsResult<Found> {
    let found = host.document.with(
        |document, (node, tag, applies): (_, &'static str, fn(InputKind) -> bool)| {
            let element = document.tree().get(node)?;
            Some(element.is_html(tag).then(|| applies(input_kind(element))))
        },
        (node, target.tag, applies),
    );
    match found {
        None => Ok(Found::Freed),
        Some(Some(true)) => Ok(Found::Applies),
        Some(Some(false)) => Ok(Found::Inapplicable),
        Some(None) => {
            let message = format!(
                "node {node} is not {}. call the member on that element",
                target.tag
            );
            Err(Exception::throw_type(ctx, &message))
        }
    }
}

fn invalid_state(ctx: &Ctx<'_>) -> rquickjs::Error {
    Exception::throw_dom(
        ctx,
        "InvalidStateError",
        "the selection does not apply to this type of input. set a type that has a selection",
    )
}

/// The selection of the text control `node` in UTF-16 code units, and its direction as the platform
/// reads it. A node with no text state has the state of a new control.
fn selection_of(host: &Shared, node: NodeId) -> ((u32, u32), Direction) {
    host.document.with(
        |document, node| {
            let new_control = TextControlState::default();
            let state = document.text_control(node).unwrap_or(&new_control);
            (state.selection_utf16(), state.direction())
        },
        node,
    )
}

fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::None => "none",
        Direction::Forward => "forward",
        Direction::Backward => "backward",
    }
}

/// The direction a name gives: `"forward"` and `"backward"`, and none for any other text.
fn direction_named(name: &str) -> Direction {
    match name {
        "forward" => Direction::Forward,
        "backward" => Direction::Backward,
        _ => Direction::None,
    }
}

/// The unsigned long that the argument `value` converts to, 0 for a missing or `null` argument.
fn offset<'js>(ctx: &Ctx<'js>, value: Option<&Value<'js>>) -> JsResult<u32> {
    match value {
        Some(value) => Ok(unsigned(Coerced::<i32>::from_js(ctx, value.clone())?)),
        None => Ok(0),
    }
}

fn set_range(host: &Shared, node: NodeId, start: u32, end: u32, direction: Direction) {
    host.document.with_mut(
        |document, (node, start, end, direction)| {
            document.set_text_control_selection_range(node, start, end, direction);
        },
        (node, start, end, direction),
    );
}

/// The `selectionMode` argument of `setRangeText`: `preserve` when missing.
fn mode_of<'js>(ctx: &Ctx<'js>, value: Option<&Value<'js>>) -> JsResult<SelectionMode> {
    let Some(value) = value.filter(|value| !value.is_undefined()) else {
        return Ok(SelectionMode::Preserve);
    };
    let Coerced(name) = Coerced::<String>::from_js(ctx, value.clone())?;
    match name.as_str() {
        "select" => Ok(SelectionMode::Select),
        "start" => Ok(SelectionMode::Start),
        "end" => Ok(SelectionMode::End),
        "preserve" => Ok(SelectionMode::Preserve),
        _ => Err(Exception::throw_type(
            ctx,
            &format!("{name} is not a selection mode. use select, start, end or preserve"),
        )),
    }
}

/// Runs `change` for a setter or a method of the selection. A freed node does nothing, and a type
/// the selection does not apply to throws `InvalidStateError`.
fn change(
    ctx: &Ctx<'_>,
    host: &Shared,
    node: NodeId,
    target: &SelectionTarget,
    change: impl FnOnce() -> JsResult<()>,
) -> JsResult<()> {
    match found(ctx, host, node, target, target.selection_applies)? {
        Found::Freed => Ok(()),
        Found::Inapplicable => Err(invalid_state(ctx)),
        Found::Applies => change(),
    }
}

/// Defines `selectionStart` and `selectionEnd`.
fn install_offsets<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    proto: &Object<'js>,
    target: &'static SelectionTarget,
) -> JsResult<()> {
    for (key, end) in [("selectionStart", false), ("selectionEnd", true)] {
        accessor(
            ctx,
            proto,
            host,
            key,
            &HTML_ELEMENT,
            move |ctx, host, node, _| {
                Ok(
                    match found(ctx, host, node, target, target.selection_applies)? {
                        Found::Freed => Some(0),
                        Found::Inapplicable => None,
                        Found::Applies => {
                            let ((start, stop), _) = selection_of(host, node);
                            Some(if end { stop } else { start })
                        }
                    },
                )
            },
            move |ctx, host, node, _, value| {
                let value = offset(ctx, Some(&value))?;
                change(ctx, host, node, target, || {
                    let ((start, stop), direction) = selection_of(host, node);
                    let (start, stop) = if end {
                        (start, value)
                    } else {
                        (value, stop.max(value))
                    };
                    set_range(host, node, start, stop, direction);
                    Ok(())
                })
            },
        )?;
    }
    Ok(())
}

/// Defines `selectionDirection`.
fn install_direction<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    proto: &Object<'js>,
    target: &'static SelectionTarget,
) -> JsResult<()> {
    accessor(
        ctx,
        proto,
        host,
        "selectionDirection",
        &HTML_ELEMENT,
        move |ctx, host, node, _| {
            Ok(
                match found(ctx, host, node, target, target.selection_applies)? {
                    Found::Inapplicable => None,
                    Found::Freed | Found::Applies => {
                        Some(direction_name(selection_of(host, node).1))
                    }
                },
            )
        },
        move |ctx, host, node, _, value| {
            let Coerced(name) = Coerced::<String>::from_js(ctx, value)?;
            change(ctx, host, node, target, || {
                let ((start, stop), _) = selection_of(host, node);
                set_range(host, node, start, stop, direction_named(&name));
                Ok(())
            })
        },
    )
}

/// Defines `setSelectionRange` and `select`.
fn install_range_methods<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    proto: &Object<'js>,
    target: &'static SelectionTarget,
) -> JsResult<()> {
    method(
        ctx,
        proto,
        host,
        "setSelectionRange",
        2,
        &HTML_ELEMENT,
        move |ctx, host, node, _, args| {
            if args.len() < 2 {
                return Err(Exception::throw_type(
                    ctx,
                    "setSelectionRange takes a start and an end. pass both offsets",
                ));
            }
            let start = offset(ctx, args.first())?;
            let end = offset(ctx, args.get(1))?;
            let direction = match args.get(2).filter(|value| !value.is_undefined()) {
                Some(value) => direction_named(&Coerced::<String>::from_js(ctx, value.clone())?.0),
                None => Direction::None,
            };
            change(ctx, host, node, target, || {
                set_range(host, node, start, end, direction);
                Ok(())
            })?;
            Ok(Value::new_undefined(ctx.clone()))
        },
    )?;
    method(
        ctx,
        proto,
        host,
        "select",
        0,
        &HTML_ELEMENT,
        move |ctx, host, node, _, _| {
            if let Found::Applies = found(ctx, host, node, target, target.select_applies)? {
                set_range(host, node, 0, u32::MAX, Direction::None);
            }
            Ok(Value::new_undefined(ctx.clone()))
        },
    )
}

/// Defines `setRangeText`.
fn install_range_text<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    proto: &Object<'js>,
    target: &'static SelectionTarget,
) -> JsResult<()> {
    method(
        ctx,
        proto,
        host,
        "setRangeText",
        1,
        &HTML_ELEMENT,
        move |ctx, host, node, _, args| {
            if matches!(args.len(), 0 | 2) {
                return Err(Exception::throw_type(
                    ctx,
                    "setRangeText takes one argument or at least three. pass the replacement alone or with a start and an end",
                ));
            }
            let Coerced(replacement) = Coerced::<String>::from_js(
                ctx,
                args.first()
                    .cloned()
                    .unwrap_or_else(|| Value::new_undefined(ctx.clone())),
            )?;
            let range = if args.len() >= 3 {
                Some((offset(ctx, args.get(1))?, offset(ctx, args.get(2))?))
            } else {
                None
            };
            let mode = mode_of(ctx, args.get(3))?;
            change(ctx, host, node, target, || {
                let done = host.document.with_mut(
                    |document, (node, replacement, range, mode): (_, String, _, _)| {
                        document.set_text_control_range_text(node, &replacement, range, mode)
                    },
                    (node, replacement.clone(), range, mode),
                );
                done.map_err(|RangeError::IndexSize| {
                    Exception::throw_dom(
                        ctx,
                        "IndexSizeError",
                        "the start is after the end. pass a start that is not past the end",
                    )
                })
            })?;
            Ok(Value::new_undefined(ctx.clone()))
        },
    )
}

/// Defines the selection members on `proto` for the receivers `target` names.
pub(crate) fn install_selection_members<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    proto: &Object<'js>,
    target: &'static SelectionTarget,
) -> JsResult<()> {
    install_offsets(ctx, host, proto, target)?;
    install_direction(ctx, host, proto, target)?;
    install_range_methods(ctx, host, proto, target)?;
    install_range_text(ctx, host, proto, target)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use inca_document::platform;
    use inca_node::NodeId;
    use rstest::rstest;
    use serde_json::json;

    use super::{SelectionTarget, install_selection_members};
    use crate::test_support::{engine_with_bindings, json_of, member_error, member_json};

    /// What `selectionDirection` reads for a selection with no direction.
    fn no_direction() -> &'static str {
        if platform::macos() { "none" } else { "forward" }
    }

    /// The result of `body` over `mk('input')` named `input`.
    fn on_input(body: &str) -> serde_json::Value {
        member_json(&format!("const input = mk('input');\n{body}")).0
    }

    #[test]
    fn the_getters_give_utf16_offsets() {
        let got = on_input(
            r"
            input.value = 'a😀b';
            input.setSelectionRange(1, 3, 'backward');
            return [input.selectionStart, input.selectionEnd, input.selectionDirection];
            ",
        );

        assert_eq!(got, json!([1, 3, "backward"]));
    }

    #[test]
    fn a_range_inside_a_surrogate_pair_reads_back_as_set() {
        let got = on_input(
            r"
            input.value = 'a😀b';
            input.setSelectionRange(2, 2);
            return [input.selectionStart, input.selectionEnd];
            ",
        );

        assert_eq!(got, json!([2, 2]));
    }

    #[test]
    fn a_new_input_has_the_default_direction_of_the_platform() {
        let got = on_input("return input.selectionDirection;");

        assert_eq!(got, json!(no_direction()));
    }

    #[rstest]
    #[case::start_pushes_end("input.selectionStart = 4;", json!([4, 4]))]
    #[case::start_below_end("input.selectionStart = 0;", json!([0, 2]))]
    #[case::end_pulls_start("input.selectionEnd = 0;", json!([0, 0]))]
    #[case::end_past_the_text("input.selectionEnd = 99;", json!([1, 4]))]
    #[case::null_start_is_zero("input.selectionStart = null;", json!([0, 2]))]
    #[case::range("input.setSelectionRange(2, 3);", json!([2, 3]))]
    #[case::range_with_end_before_start("input.setSelectionRange(3, 1);", json!([1, 1]))]
    #[case::range_with_a_negative_start("input.setSelectionRange(-1, 2);", json!([2, 2]))]
    #[case::range_past_the_text("input.setSelectionRange(1, 99);", json!([1, 4]))]
    fn a_setter_sets_the_range_by_the_html_steps(
        #[case] code: &str,
        #[case] expected: serde_json::Value,
    ) {
        let got = on_input(&format!(
            r"
            input.value = 'abcd';
            input.setSelectionRange(1, 2);
            {code}
            return [input.selectionStart, input.selectionEnd];
            "
        ));

        assert_eq!(got, expected);
    }

    #[rstest]
    #[case::forward("input.selectionDirection = 'forward';", "forward")]
    #[case::backward("input.selectionDirection = 'backward';", "backward")]
    #[case::unknown_name("input.selectionDirection = 'bogus';", no_direction())]
    #[case::range_without_direction("input.setSelectionRange(1, 2);", no_direction())]
    fn a_direction_is_forward_backward_or_none(#[case] code: &str, #[case] expected: &str) {
        let got = on_input(&format!(
            r"
            input.value = 'abcd';
            input.setSelectionRange(1, 2, 'backward');
            {code}
            return input.selectionDirection;
            "
        ));

        assert_eq!(got, json!(expected));
    }

    #[test]
    fn a_direction_set_keeps_the_range() {
        let got = on_input(
            r"
            input.value = 'abcd';
            input.setSelectionRange(1, 3);
            input.selectionDirection = 'backward';
            return [input.selectionStart, input.selectionEnd];
            ",
        );

        assert_eq!(got, json!([1, 3]));
    }

    #[test]
    fn select_selects_the_whole_value() {
        let got = on_input(
            r"
            input.value = 'abc';
            input.setSelectionRange(1, 1);
            input.select();
            return [input.selectionStart, input.selectionEnd];
            ",
        );

        assert_eq!(got, json!([0, 3]));
    }

    /// The selected bytes of the text state of the `input` that `body` names, read on the host,
    /// since a type without a selection gives a script none.
    fn selected_after(body: &str) -> Option<std::ops::Range<usize>> {
        let (id, host) = member_json(&format!(
            "const input = mk('input');\n{body}\nreturn input.__node_id;"
        ));
        let id: NodeId = serde_json::from_value(id).unwrap();
        host.document.with(
            |document, id| {
                document
                    .text_control(id)
                    .map(inca_document::TextControlState::selection)
            },
            id,
        )
    }

    #[test]
    fn select_on_a_checkbox_does_nothing() {
        let got = selected_after(
            r"
            input.value = 'abc';
            input.setAttribute('type', 'checkbox');
            input.select();
            ",
        );

        assert_eq!(got, Some(3..3));
    }

    #[test]
    fn select_on_an_email_input_selects_the_value() {
        let got = selected_after(
            r"
            input.value = 'abc';
            input.setSelectionRange(1, 1);
            input.setAttribute('type', 'email');
            input.select();
            ",
        );

        assert_eq!(got, Some(0..3));
    }

    #[test]
    fn the_getters_of_an_email_input_give_null() {
        let got = on_input(
            r"
            input.setAttribute('type', 'email');
            return [input.selectionStart, input.selectionEnd, input.selectionDirection];
            ",
        );

        assert_eq!(got, json!([null, null, null]));
    }

    #[rstest]
    #[case::start("input.selectionStart = 1")]
    #[case::end("input.selectionEnd = 1")]
    #[case::direction("input.selectionDirection = 'forward'")]
    #[case::range("input.setSelectionRange(0, 1)")]
    #[case::range_text("input.setRangeText('x')")]
    fn a_setter_or_method_on_an_email_input_throws_invalid_state(#[case] call: &str) {
        let got = member_error(&format!(
            r"
            const input = mk('input');
            input.setAttribute('type', 'email');
            {call};
            "
        ));

        assert_eq!(got, "InvalidStateError");
    }

    #[test]
    fn set_range_text_with_a_start_after_the_end_throws_index_size() {
        let got = member_error(
            r"
            const input = mk('input');
            input.setRangeText('x', 3, 1);
            ",
        );

        assert_eq!(got, "IndexSizeError");
    }

    #[test]
    fn set_range_text_with_an_unknown_mode_throws_a_type_error() {
        let got = member_error(
            r"
            const input = mk('input');
            input.setRangeText('x', 0, 0, 'bogus');
            ",
        );

        assert_eq!(got, "TypeError");
    }

    #[rstest]
    #[case::select(Some("select"), json!(["aXdef", 1, 2]))]
    #[case::start(Some("start"), json!(["aXdef", 1, 1]))]
    #[case::end(Some("end"), json!(["aXdef", 2, 2]))]
    #[case::preserve(Some("preserve"), json!(["aXdef", 3, 5]))]
    #[case::omitted(None, json!(["aXdef", 3, 5]))]
    fn set_range_text_places_the_selection_by_its_mode(
        #[case] mode: Option<&str>,
        #[case] expected: serde_json::Value,
    ) {
        let mode = mode.map_or_else(String::new, |mode| format!(", '{mode}'"));
        let got = on_input(&format!(
            r"
            input.value = 'abcdef';
            input.setSelectionRange(4, 6);
            input.setRangeText('X', 1, 3{mode});
            return [input.value, input.selectionStart, input.selectionEnd];
            "
        ));

        assert_eq!(got, expected);
    }

    #[rstest]
    #[case::no_arguments("input.setRangeText()")]
    #[case::replacement_and_start("input.setRangeText('x', 1)")]
    fn set_range_text_with_no_or_two_arguments_throws_a_type_error(#[case] call: &str) {
        let got = on_input(&format!(
            r"
            input.value = 'abcdef';
            input.setSelectionRange(1, 3);
            let error = 'none';
            try {{
                {call};
            }} catch (e) {{
                error = e.name;
            }}
            return [error, input.value, input.selectionStart, input.selectionEnd];
            "
        ));

        assert_eq!(got, json!(["TypeError", "abcdef", 1, 3]));
    }

    #[rstest]
    #[case::no_arguments("input.setSelectionRange()")]
    #[case::start_only("input.setSelectionRange(0)")]
    fn set_selection_range_with_fewer_than_two_arguments_throws_a_type_error(#[case] call: &str) {
        let got = on_input(&format!(
            r"
            input.value = 'abcdef';
            input.setSelectionRange(1, 3);
            let error = 'none';
            try {{
                {call};
            }} catch (e) {{
                error = e.name;
            }}
            return [error, input.selectionStart, input.selectionEnd];
            "
        ));

        assert_eq!(got, json!(["TypeError", 1, 3]));
    }

    #[test]
    fn set_range_text_with_no_range_replaces_the_selection() {
        let got = on_input(
            r"
            input.value = 'abcdef';
            input.setSelectionRange(1, 3);
            input.setRangeText('X');
            return [input.value, input.selectionStart, input.selectionEnd];
            ",
        );

        assert_eq!(got, json!(["aXdef", 1, 2]));
    }

    #[rstest]
    #[case::getter_on_a_div(
        "Object.getOwnPropertyDescriptor(P, 'selectionStart').get.call(mk('div'))"
    )]
    #[case::setter_on_a_div(
        "Object.getOwnPropertyDescriptor(P, 'selectionEnd').set.call(mk('div'), 1)"
    )]
    #[case::method_on_a_div("P.select.call(mk('div'))")]
    #[case::method_on_an_svg_input(
        "P.select.call(n.createElementNS('http://www.w3.org/2000/svg', 'input')[0])"
    )]
    fn a_member_on_a_receiver_that_is_no_input_throws_a_type_error(#[case] call: &str) {
        let got = member_error(&format!(
            r"
            const P = HTMLInputElement.prototype;
            {call};
            "
        ));

        assert_eq!(got, "TypeError");
    }

    #[test]
    fn a_member_on_a_freed_input_gives_the_defaults() {
        let got = on_input(
            r"
            free(input);
            input.selectionStart = 1;
            input.selectionEnd = 1;
            input.selectionDirection = 'backward';
            input.setSelectionRange(0, 1);
            input.setRangeText('x');
            input.select();
            return [input.selectionStart, input.selectionEnd, input.selectionDirection];
            ",
        );

        assert_eq!(got, json!([0, 0, no_direction()]));
    }

    #[test]
    fn the_install_takes_its_tag_and_type_rules_from_the_target() {
        static ANY_TYPE: SelectionTarget = SelectionTarget {
            tag: "input",
            selection_applies: |_| true,
            select_applies: |_| true,
        };
        let (engine, host) = engine_with_bindings();
        engine.with(|ctx| {
            let proto = rquickjs::Object::new(ctx.clone()).unwrap();
            install_selection_members(&ctx, &host, &proto, &ANY_TYPE).unwrap();
            ctx.globals().set("proto", proto).unwrap();
        });

        let got = json_of(
            &engine,
            r"
            (() => {
                const n = __inca_native__;
                const input = n.createNode('input')[0];
                n.setAttribute(input.__node_id, 'type', 'email');
                const value = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
                value.set.call(input, 'abcd');
                const div = n.createNode('div')[0];
                const get = (name) => Object.getOwnPropertyDescriptor(proto, name).get;
                proto.setSelectionRange.call(input, 1, 1);
                proto.select.call(input);
                let divError = 'none';
                try {
                    get('selectionStart').call(div);
                } catch (e) {
                    divError = e.name;
                }
                return [get('selectionStart').call(input), get('selectionEnd').call(input), divError];
            })()
            ",
        );

        assert_eq!(got, json!([0, 4, "TypeError"]));
    }
}
