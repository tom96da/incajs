// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `ValidityState` class of `validity`.
//!
//! A state holds the id of its node and reads the validity states at every call. A state of a
//! freed node reads valid.

use std::rc::Rc;

// `ValidityInstance` derives `JsLifetime`, and the class holds a node id and no JS value.
#[allow(clippy::disallowed_types)]
use rquickjs::JsLifetime;
use rquickjs::{Class, Ctx, Object, Result as JsResult};

use inca_jsenv::class::{define_this_getter, plain_class, receiver};
use inca_jsenv::required_prototype;
use inca_node::NodeId;
use inca_node::form::{Constraint, validity_states};

use crate::bindings::Host;
use crate::bindings::Natives;
use crate::bindings::convert::JsNodeId;
use crate::interfaces::define_unconstructable;

/// A `ValidityState` instance. It holds the node id and no JS value.
// `ValidityInstance` holds a node id and no JS value, so the derive is sound.
#[allow(clippy::disallowed_macros)]
#[derive(JsLifetime)]
struct ValidityInstance {
    node: NodeId,
}

plain_class!(ValidityInstance, "ValidityState");

/// The attributes of `ValidityState` before `valid`, in the order of the interface.
const FLAGS: [(&str, Constraint); 10] = [
    ("valueMissing", Constraint::ValueMissing),
    ("typeMismatch", Constraint::TypeMismatch),
    ("patternMismatch", Constraint::PatternMismatch),
    ("tooLong", Constraint::TooLong),
    ("tooShort", Constraint::TooShort),
    ("rangeUnderflow", Constraint::RangeUnderflow),
    ("rangeOverflow", Constraint::RangeOverflow),
    ("stepMismatch", Constraint::StepMismatch),
    ("badInput", Constraint::BadInput),
    ("customError", Constraint::CustomError),
];

/// `validityState`, and the class `ValidityState`.
pub(crate) fn install_validity_state(n: &Natives<'_, '_>) -> JsResult<()> {
    let ctx = n.ctx;
    let proto = Object::new(ctx.clone())?;
    for (name, constraint) in FLAGS {
        let host = Rc::clone(n.host);
        define_this_getter(ctx, &proto, name, move |ctx, this| {
            let node = receiver::<ValidityInstance>(ctx, &this)?.borrow().node;
            let states = host.document.with(
                |document, node| validity_states(document.tree(), node),
                node,
            );
            Ok(states.has(constraint))
        })?;
    }
    let host = Rc::clone(n.host);
    define_this_getter(ctx, &proto, "valid", move |ctx, this| {
        let node = receiver::<ValidityInstance>(ctx, &this)?.borrow().node;
        let states = host.document.with(
            |document, node| validity_states(document.tree(), node),
            node,
        );
        Ok(states.is_valid())
    })?;
    define_unconstructable(
        ctx,
        &proto,
        "ValidityState",
        "a ValidityState cannot be constructed. read it from the validity of an input or a textarea",
    )?;
    n.set("validityState", validity_state)
}

/// The state of the node `node_id`, which may be freed.
fn validity_state<'js>(
    _host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Class<'js, ValidityInstance>> {
    move |ctx, JsNodeId(node)| {
        let proto = required_prototype(&ctx, "ValidityState")?;
        Class::instance_proto(ValidityInstance { node }, proto)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;
    use serde_json::json;

    use inca_document::{DocumentState, InputType, TextControlState, Unit};
    use inca_node::NodeId;

    use crate::test_support::{engine_with_bindings, json_of, member_json};

    /// The user edit of a case, made on the text control after its script setup.
    #[derive(Clone, Copy)]
    enum Typed {
        Nothing,
        Insert(&'static str),
        Erase,
    }

    fn type_in(document: &mut DocumentState, node: NodeId, typed: Typed) {
        let state: Option<&TextControlState> = document.text_control(node);
        let edit = match typed {
            Typed::Nothing => return,
            Typed::Insert(text) => state.unwrap().insert(text, InputType::InsertText).unwrap(),
            Typed::Erase => state.unwrap().delete(false, Unit::Grapheme),
        };
        document.apply_text_control_edit(node, &edit, None, false);
    }

    #[rstest]
    #[case::value_missing("el.setAttribute('required', '');", Typed::Nothing, "valueMissing")]
    #[case::type_mismatch(
        r"
        el.setAttribute('type', 'email');
        el.value = 'a';
        ",
        Typed::Nothing,
        "typeMismatch"
    )]
    #[case::pattern_mismatch(
        r"
        el.setAttribute('pattern', 'x');
        el.value = 'a';
        ",
        Typed::Nothing,
        "patternMismatch"
    )]
    #[case::too_long(
        r"
        el.setAttribute('maxlength', '1');
        el.value = 'abc';
        ",
        Typed::Erase,
        "tooLong"
    )]
    #[case::too_short(
        r"
        el.setAttribute('minlength', '3');
        el.value = '';
        ",
        Typed::Insert("a"),
        "tooShort"
    )]
    #[case::range_underflow(
        r"
        el.setAttribute('type', 'number');
        el.setAttribute('min', '5');
        el.value = '1';
        ",
        Typed::Nothing,
        "rangeUnderflow"
    )]
    #[case::range_overflow(
        r"
        el.setAttribute('type', 'number');
        el.setAttribute('max', '5');
        el.value = '9';
        ",
        Typed::Nothing,
        "rangeOverflow"
    )]
    #[case::step_mismatch(
        r"
        el.setAttribute('type', 'number');
        el.setAttribute('step', '2');
        el.value = '3';
        ",
        Typed::Nothing,
        "stepMismatch"
    )]
    #[case::bad_input(
        r"
        el.setAttribute('type', 'number');
        el.value = '';
        ",
        Typed::Insert("e"),
        "badInput"
    )]
    #[case::custom_error("el.setCustomValidity('x');", Typed::Nothing, "customError")]
    #[case::valid("", Typed::Nothing, "valid")]
    fn a_flag_is_true_for_a_control_that_suffers_from_it_alone(
        #[case] setup: &str,
        #[case] typed: Typed,
        #[case] flag: &str,
    ) {
        let (engine, host) = engine_with_bindings();
        engine
            .eval::<()>(&format!(
                r"
                const n = __inca_native__;
                globalThis.el = n.createNode('input')[0];
                n.appendChild(n.bodyElement(n.documentNodeId()), el.__node_id);
                {setup}
                "
            ))
            .unwrap();
        let node: NodeId = engine.eval("el.__node_id").unwrap();
        host.document.with_mut(
            |document, (node, typed)| type_in(document, node, typed),
            (node, typed),
        );

        let got = json_of(
            &engine,
            r"
            (() => {
                const state = __inca_native__.validityState(el.__node_id);
                return Object.keys(ValidityState.prototype).filter((key) => state[key]);
            })()
            ",
        );

        assert_eq!(got, json!([flag]));
    }

    #[test]
    fn valid_and_will_validate_agree_with_the_flags_and_the_message() {
        let (got, _host) = member_json(
            r"
            const input = mk('input');
            input.setAttribute('required', '');
            const state = n.validityState(input.__node_id);
            const read = () => [
                input.willValidate,
                state.valid,
                state.valueMissing,
                input.validationMessage !== '',
            ];
            const empty = read();
            input.value = 'a';
            const filled = read();
            input.value = '';
            input.setAttribute('disabled', '');
            return [empty, filled, read()];
            ",
        );

        assert_eq!(
            got,
            json!([
                [true, false, true, true],
                [true, true, false, false],
                [false, true, false, false]
            ])
        );
    }

    #[test]
    fn a_state_reads_the_control_as_it_is_now() {
        let (got, _host) = member_json(
            r"
            const input = mk('input');
            input.setAttribute('required', '');
            const state = n.validityState(input.__node_id);
            const seen = [state.valueMissing];
            input.value = 'a';
            seen.push(state.valueMissing, state.typeMismatch);
            input.setAttribute('type', 'email');
            seen.push(state.typeMismatch, state.customError);
            input.setCustomValidity('x');
            seen.push(state.customError);
            return seen;
            ",
        );

        assert_eq!(got, json!([true, false, false, true, false, true]));
    }

    #[rstest]
    #[case::construct("new ValidityState()")]
    #[case::call("ValidityState()")]
    fn a_validity_state_cannot_be_constructed(#[case] call: &str) {
        let (got, _host) = member_json(&format!(
            r"
            try {{
                {call};
            }} catch (e) {{
                return `${{e.name}}: ${{e.message}}`;
            }}
            "
        ));

        assert_eq!(
            got,
            json!(concat!(
                "TypeError: a ValidityState cannot be constructed. ",
                "read it from the validity of an input or a textarea"
            ))
        );
    }

    #[test]
    fn a_getter_throws_on_the_prototype_itself() {
        let (engine, _host) = engine_with_bindings();

        let got = crate::test_support::error_name(&engine, "ValidityState.prototype.valid");

        assert_eq!(got, "TypeError");
    }

    #[test]
    fn the_accessors_are_enumerable_getters_in_the_order_of_the_interface() {
        let (engine, _host) = engine_with_bindings();

        let got = json_of(
            &engine,
            r"
            Object.getOwnPropertyNames(ValidityState.prototype).map((key) => {
                const d = Object.getOwnPropertyDescriptor(ValidityState.prototype, key);
                return [key, typeof d.get, typeof d.set, d.enumerable, d.configurable];
            })
            ",
        );

        let mut want: Vec<_> = [
            "valueMissing",
            "typeMismatch",
            "patternMismatch",
            "tooLong",
            "tooShort",
            "rangeUnderflow",
            "rangeOverflow",
            "stepMismatch",
            "badInput",
            "customError",
            "valid",
        ]
        .map(|key| json!([key, "function", "undefined", true, true]))
        .into();
        want.push(json!([
            "constructor",
            "undefined",
            "undefined",
            false,
            true
        ]));
        assert_eq!(got, json!(want));
    }

    #[test]
    fn a_getter_reads_the_state_it_is_called_on() {
        let (got, _host) = member_json(
            r"
            const required = mk('input');
            required.setAttribute('required', '');
            const state = n.validityState(mk('input').__node_id);
            const get = Object.getOwnPropertyDescriptor(ValidityState.prototype, 'valueMissing').get;
            return [
                String(state),
                get.call(state),
                get.call(n.validityState(required.__node_id)),
            ];
            ",
        );

        assert_eq!(got, json!(["[object ValidityState]", false, true]));
    }
}
