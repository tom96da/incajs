// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The members of `HTMLOptionElement` and `HTMLOptGroupElement`, and the native of the form owner of
//! an option. A member of a node the host has freed reads the default of its type and does nothing
//! on a write.

use std::rc::Rc;

use rquickjs::convert::Coerced;
use rquickjs::{Ctx, FromJs, Object, Result as JsResult, Value};

use inca_document::{OPT_GROUP_REFLECTIONS, OPTION_REFLECTIONS};
use inca_jsenv::required_prototype;
use inca_node::form::{is_selected, option_form_owner, option_index, option_text, option_value};
use inca_node::{AttributeValue, NodeId, VirtualTree};

use super::reflect::install_reflections;
use super::validation::{ValidationTarget, is_live};
use crate::bindings::convert::{JsNodeId, or_null, saturated};
use crate::bindings::members::{Shared, accessor, getter};
use crate::bindings::{Host, Natives};
use crate::node::handle::HTML_ELEMENT;

static OPTION: ValidationTarget = ValidationTarget { tag: "option" };
static OPT_GROUP: ValidationTarget = ValidationTarget { tag: "optgroup" };

/// Defines the members of `HTMLOptionElement` and `HTMLOptGroupElement` on their prototypes.
pub(crate) fn install_option_members(ctx: &Ctx<'_>, host: &Rc<Host>) -> JsResult<()> {
    let group = required_prototype(ctx, "HTMLOptGroupElement")?;
    install_reflections(ctx, host, &group, &OPT_GROUP_REFLECTIONS, &OPT_GROUP)?;

    let proto = required_prototype(ctx, "HTMLOptionElement")?;
    install_reflections(ctx, host, &proto, &OPTION_REFLECTIONS, &OPTION)?;
    accessor(
        ctx,
        &proto,
        host,
        "selected",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            is_live(ctx, host, node, &OPTION)?;
            Ok(host
                .document
                .with(|document, node| is_selected(document.tree(), node), node))
        },
        |ctx, host, node, _, value| {
            is_live(ctx, host, node, &OPTION)?;
            let selected = Coerced::<bool>::from_js(ctx, value)?.0;
            host.document.with_mut(
                |document, (node, selected)| document.set_option_selected(node, selected),
                (node, selected),
            );
            Ok(())
        },
    )?;
    string_member(ctx, host, &proto, "label", |tree, node| {
        // An empty `label` attribute reads as it is, unlike the label that is drawn.
        tree.get(node)
            .and_then(|option| option.attributes().get("label"))
            .map_or_else(|| option_text(tree, node), AttributeValue::text)
    })?;
    string_member(ctx, host, &proto, "value", option_value)?;
    // Read-only here, since a write to `text` moves handles.
    getter(
        ctx,
        &proto,
        host,
        "text",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            is_live(ctx, host, node, &OPTION)?;
            Ok(host
                .document
                .with(|document, node| option_text(document.tree(), node), node))
        },
    )?;
    getter(
        ctx,
        &proto,
        host,
        "index",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            is_live(ctx, host, node, &OPTION)?;
            Ok(saturated(host.document.with(
                |document, node| option_index(document.tree(), node),
                node,
            )))
        },
    )
}

/// Defines the accessor `name` of an `option`, which reads `read` and writes the attribute of the
/// same name.
fn string_member<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    proto: &Object<'js>,
    name: &'static str,
    read: fn(&VirtualTree, NodeId) -> String,
) -> JsResult<()> {
    accessor(
        ctx,
        proto,
        host,
        name,
        &HTML_ELEMENT,
        move |ctx, host, node, _| {
            is_live(ctx, host, node, &OPTION)?;
            Ok(host.document.with(
                |document, (node, read): (_, fn(&VirtualTree, NodeId) -> String)| {
                    read(document.tree(), node)
                },
                (node, read),
            ))
        },
        move |ctx, host, node, _, value: Value<'js>| {
            let live = is_live(ctx, host, node, &OPTION)?;
            let text = Coerced::<String>::from_js(ctx, value)?.0;
            if live {
                host.document.with_mut(
                    |document, (node, name, text): (_, &'static str, String)| {
                        // A live node takes the attribute.
                        let _ = document.set_attribute(node, name, text);
                    },
                    (node, name, text),
                );
            }
            Ok(())
        },
    )
}

/// `optionForm`.
pub(crate) fn install(n: &Natives<'_, '_>) -> JsResult<()> {
    n.set("optionForm", option_form)
}

fn option_form<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node)| {
        let owner = if is_live(&ctx, &host, node, &OPTION)? {
            host.document.with(
                |document, node| option_form_owner(document.tree(), node),
                node,
            )
        } else {
            None
        };
        or_null(&ctx, owner)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;
    use serde_json::json;

    use crate::test_support::{member_error, member_json};

    /// A `form` `f` that holds a `select` `s` with an `optgroup` `g` and its option `o`.
    const MOUNT: &str = r"
        const el = (tag, parent) => {
            const child = loose(tag);
            n.appendChild(parent.__node_id, child.__node_id);
            return child;
        };
        const f = mk('form');
        const s = el('select', f);
        const g = el('optgroup', s);
        const o = el('option', g);
        o.setAttribute('value', 'v');
        n.appendChild(o.__node_id, n.createNode('#text')[0].__node_id);
        n.setCharacterData(n.childNodeIds(o.__node_id)[0], '  a   b ');
    ";

    fn mounted(body: &str) -> serde_json::Value {
        member_json(&format!("{MOUNT}\n{body}")).0
    }

    #[rstest]
    #[case::selected("o.selected", json!(true))]
    #[case::selected_write("(o.selected = false, o.selected)", json!(true))]
    #[case::default_selected("(o.defaultSelected = true, [o.defaultSelected, o.getAttribute('selected')])", json!([true, ""]))]
    #[case::disabled("(o.disabled = true, o.getAttribute('disabled'))", json!(""))]
    #[case::label_from_text("o.label", json!("a b"))]
    #[case::label_empty("(o.setAttribute('label', ''), o.label)", json!(""))]
    #[case::label_write("(o.label = 'l', [o.label, o.getAttribute('label')])", json!(["l", "l"]))]
    #[case::value_attribute("o.value", json!("v"))]
    #[case::value_from_text("(o.removeAttribute('value'), o.value)", json!("a b"))]
    #[case::value_write("(o.value = 'w', o.getAttribute('value'))", json!("w"))]
    #[case::text("o.text", json!("a b"))]
    #[case::index("(el('option', s).index)", json!(1))]
    #[case::group_disabled("(g.disabled = true, [g.disabled, g.getAttribute('disabled')])", json!([true, ""]))]
    #[case::group_label("(g.label = 'l', [g.label, g.getAttribute('label')])", json!(["l", "l"]))]
    #[case::form("n.optionForm(o.__node_id) === f.__node_id", json!(true))]
    #[case::form_outside_a_select("n.optionForm(el('option', f).__node_id)", json!(null))]
    fn an_option_member_reads_and_writes(
        #[case] expression: &str,
        #[case] want: serde_json::Value,
    ) {
        assert_eq!(mounted(&format!("return {expression};")), want);
    }

    #[rstest]
    #[case::selected("o.selected", json!(false))]
    #[case::label("(o.label = 'l', o.label)", json!(""))]
    #[case::value("o.value", json!(""))]
    #[case::text("o.text", json!(""))]
    #[case::index("o.index", json!(0))]
    #[case::form("n.optionForm(o.__node_id)", json!(null))]
    fn a_member_of_a_freed_option_reads_the_default(
        #[case] expression: &str,
        #[case] want: serde_json::Value,
    ) {
        assert_eq!(mounted(&format!("free(o); return {expression};")), want);
    }

    #[rstest]
    #[case::selected(
        "Object.getOwnPropertyDescriptor(Object.getPrototypeOf(o), 'selected').get.call(g)"
    )]
    #[case::group_label(
        "Object.getOwnPropertyDescriptor(Object.getPrototypeOf(g), 'label').get.call(o)"
    )]
    #[case::native("n.optionForm(g.__node_id)")]
    fn an_option_member_on_another_tag_throws_a_type_error(#[case] call: &str) {
        assert_eq!(member_error(&format!("{MOUNT}\n{call};")), "TypeError");
    }
}
