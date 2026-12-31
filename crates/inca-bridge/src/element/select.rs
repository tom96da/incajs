// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The members of `HTMLSelectElement`: `type`, the reflected content attributes, `selectedIndex`,
//! `value`, `length` and the validation members, and the natives that read and edit its options,
//! its form owner and its labels, and the indexed properties of its handle. A member or native of
//! a node the host has freed reads the default of its type and does nothing on a write.

use std::rc::Rc;

use rquickjs::class::PropertyDescriptor;
use rquickjs::convert::Coerced;
use rquickjs::{Array, Atom, Ctx, Exception, FromJs, Function, Object, Result as JsResult, Value};

use inca_document::{
    DocumentState, EventTargetId, OptionBefore, OptionsEdit, SELECT_REFLECTIONS, SelectError, View,
};
use inca_jsenv::{OwnProperties, required_prototype};
use inca_node::NodeId;
use inca_node::form::{
    form_owner, indexed_options, indexed_selected_options, option_value, options, selected_options,
};

use super::reflect::install_reflections;
use super::validation::{ValidationTarget, install_validation_members, is_live};
use crate::bindings::convert::{JsNodeId, or_null, saturated, unsigned};
use crate::bindings::members::{Shared, accessor, getter};
use crate::bindings::{Host, Natives};
use crate::event::{array_of, targets_of};
use crate::node::handle::{HTML_ELEMENT, SelectHandle, receiver_of};
use crate::node::{placed_array, removed_array};

static SELECT: ValidationTarget = ValidationTarget { tag: "select" };

/// The global that writes an option of a `select`, `(selectId, index, value)`.
const SET_OPTION: &str = "__inca_set_option__";

/// The array index `key` names, if it names one.
fn array_index(key: &Value<'_>) -> Option<u32> {
    let key = key.as_string()?.to_string().ok()?;
    let index: u32 = key.parse().ok()?;
    (index != u32::MAX && index.to_string() == key).then_some(index)
}

impl SelectHandle {
    /// The id of the option at `index`. No cell stays borrowed.
    fn option(&self, index: u32) -> Option<NodeId> {
        self.host.document.with(
            |document, (node, index)| document.option_at(node, index),
            (self.node, index as usize),
        )
    }
}

/// The options are the indexed properties of the handle.
impl OwnProperties for SelectHandle {
    fn get_own_property<'js>(
        &self,
        object: &Object<'js>,
        key: &Value<'js>,
    ) -> JsResult<Option<PropertyDescriptor<'js>>> {
        let Some(option) = array_index(key).and_then(|index| self.option(index)) else {
            return Ok(None);
        };
        let targets = targets_of(object.ctx(), &[EventTargetId::Node(option)])?;
        Ok(targets
            .into_iter()
            .next()
            .map(|value| PropertyDescriptor::new_value(value, true, true, true)))
    }

    fn own_property_names<'js>(&self, object: &Object<'js>) -> JsResult<Vec<Atom<'js>>> {
        let length = self.host.document.with(
            |document, node| indexed_options(document.tree(), node).len(),
            self.node,
        );
        (0..saturated(length))
            .map(|index| Atom::from_u32(object.ctx().clone(), index))
            .collect()
    }

    fn define_own_property<'js>(
        &self,
        object: &Object<'js>,
        key: &Value<'js>,
        data: Option<Value<'js>>,
    ) -> JsResult<Option<bool>> {
        let Some(index) = array_index(key) else {
            return Ok(None);
        };
        let Some(value) = data else {
            return Ok(Some(false));
        };
        if let Ok(hook) = object.ctx().globals().get::<_, Function>(SET_OPTION) {
            hook.call::<_, ()>((self.node, index, value))?;
        }
        Ok(Some(true))
    }

    fn delete_property<'js>(&self, _: &Object<'js>, key: &Value<'js>) -> JsResult<bool> {
        Ok(array_index(key).is_none_or(|index| self.option(index).is_none()))
    }
}

/// Defines the members of `HTMLSelectElement` on its prototype.
pub(crate) fn install_select_members(ctx: &Ctx<'_>, host: &Rc<Host>) -> JsResult<()> {
    let proto = required_prototype(ctx, "HTMLSelectElement")?;
    getter(
        ctx,
        &proto,
        host,
        "type",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            if !is_live(ctx, host, node, &SELECT)? {
                return Ok("");
            }
            let multiple = host.document.with(
                |document, node| {
                    document
                        .tree()
                        .get(node)
                        .is_some_and(|select| select.attributes().contains_key("multiple"))
                },
                node,
            );
            Ok(if multiple {
                "select-multiple"
            } else {
                "select-one"
            })
        },
    )?;
    install_selection_accessors(ctx, host, &proto)?;
    getter(
        ctx,
        &proto,
        host,
        "length",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            if !is_live(ctx, host, node, &SELECT)? {
                return Ok(0);
            }
            Ok(saturated(host.document.with(
                |document, node| indexed_options(document.tree(), node).len(),
                node,
            )))
        },
    )?;
    install_reflections(ctx, host, &proto, &SELECT_REFLECTIONS, &SELECT)?;
    install_validation_members(ctx, host, &proto, &SELECT)
}

/// Defines `selectedIndex` and `value` on `proto`.
fn install_selection_accessors<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    proto: &Object<'js>,
) -> JsResult<()> {
    accessor(
        ctx,
        proto,
        host,
        "selectedIndex",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            if !is_live(ctx, host, node, &SELECT)? {
                return Ok(0);
            }
            Ok(host.document.with(selected_index, node))
        },
        |ctx, host, node, _, value| {
            is_live(ctx, host, node, &SELECT)?;
            let index = Coerced::<i32>::from_js(ctx, value)?.0;
            host.document.with_mut(
                |document, (node, index)| document.set_selected_index(node, index),
                (node, usize::try_from(index).ok()),
            );
            Ok(())
        },
    )?;
    accessor(
        ctx,
        proto,
        host,
        "value",
        &HTML_ELEMENT,
        |ctx, host, node, _| {
            if !is_live(ctx, host, node, &SELECT)? {
                return Ok(String::new());
            }
            Ok(host.document.with(
                |document, node| {
                    let tree = document.tree();
                    selected_options(tree, node)
                        .first()
                        .map_or_else(String::new, |&option| option_value(tree, option))
                },
                node,
            ))
        },
        |ctx, host, node, _, value| {
            let live = is_live(ctx, host, node, &SELECT)?;
            let value = Coerced::<String>::from_js(ctx, value)?.0;
            if live {
                host.document.with_mut(
                    |document, (node, value): (_, String)| {
                        document.set_select_value(node, &value);
                    },
                    (node, value),
                );
            }
            Ok(())
        },
    )
}

/// The position of the first selected option of `select`, -1 with none.
fn selected_index(document: &DocumentState, select: NodeId) -> i32 {
    let tree = document.tree();
    options(tree, select)
        .into_iter()
        .position(|option| tree.selectedness(option))
        .and_then(|index| i32::try_from(index).ok())
        .unwrap_or(-1)
}

/// `selectOptions`, `selectedOptions`, `selectedOptionCount`, `selectedOptionAt`, `optionAt`, `namedOption`, `setOptionsLength`,
/// `setOptionAt`, `addOption`, `removeOptionAt`, `selectForm` and `selectLabels`.
pub(crate) fn install(n: &Natives<'_, '_>) -> JsResult<()> {
    n.set("selectOptions", select_options)?;
    n.set("selectedOptions", selected_option_ids)?;
    n.set("selectedOptionCount", selected_option_count)?;
    n.set("selectedOptionAt", selected_option_at)?;
    n.set("optionAt", option_at)?;
    n.set("namedOption", named_option)?;
    n.set("setOptionsLength", set_options_length)?;
    n.set("setOptionAt", set_option_at)?;
    n.set("addOption", add_option)?;
    n.set("removeOptionAt", remove_option_at)?;
    n.set("selectForm", select_form)?;
    n.set("selectLabels", select_labels)
}

/// The ids of `list` of the `select` `node`, none for a freed node.
fn ids_of<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    node: NodeId,
    list: fn(&DocumentState, NodeId) -> Vec<NodeId>,
) -> JsResult<Array<'js>> {
    let ids = if is_live(ctx, host, node, &SELECT)? {
        host.document.with(list, node)
    } else {
        Vec::new()
    };
    array_of(ctx, ids)
}

fn select_options<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Array<'js>> {
    move |ctx, JsNodeId(node)| {
        ids_of(&ctx, &host, node, |document, node| {
            options(document.tree(), node)
        })
    }
}

fn selected_option_ids<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Array<'js>> {
    move |ctx, JsNodeId(node)| {
        ids_of(&ctx, &host, node, |document, node| {
            selected_options(document.tree(), node)
        })
    }
}

fn select_labels<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Array<'js>> {
    move |ctx, JsNodeId(node)| ids_of(&ctx, &host, node, DocumentState::labels)
}

fn option_at<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, Coerced<i32>) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node), index| {
        let index = unsigned(index) as usize;
        let found = if is_live(&ctx, &host, node, &SELECT)? {
            host.document.with(
                |document, (node, index)| document.option_at(node, index),
                (node, index),
            )
        } else {
            None
        };
        or_null(&ctx, found)
    }
}

fn selected_option_count<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<usize> {
    move |ctx, JsNodeId(node)| {
        Ok(if is_live(&ctx, &host, node, &SELECT)? {
            host.document.with(
                |document, node| indexed_selected_options(document.tree(), node).len(),
                node,
            )
        } else {
            0
        })
    }
}

fn selected_option_at<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, Coerced<i32>) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node), index| {
        let index = unsigned(index) as usize;
        let found = if is_live(&ctx, &host, node, &SELECT)? {
            host.document.with(
                |document, (node, index)| {
                    indexed_selected_options(document.tree(), node)
                        .get(index)
                        .copied()
                },
                (node, index),
            )
        } else {
            None
        };
        or_null(&ctx, found)
    }
}

fn named_option<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, Coerced<String>) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node), Coerced(name)| {
        let found = if is_live(&ctx, &host, node, &SELECT)? {
            host.document.with(
                |document, (node, name): (_, String)| document.named_option(node, &name),
                (node, name),
            )
        } else {
            None
        };
        or_null(&ctx, found)
    }
}

/// An edit of the options of a `select`.
type Edit<A> = fn(&mut DocumentState, &dyn View, NodeId, A) -> Result<OptionsEdit, SelectError>;

/// Runs `edit` on the live `select` `node` and returns `[placed | null, removedSubtrees]`. A freed
/// `select` is not edited.
fn edit_options<'js, A: Send + 'static>(
    ctx: &Ctx<'js>,
    host: &Shared,
    node: NodeId,
    args: A,
    edit: Edit<A>,
) -> JsResult<Array<'js>> {
    let edited = if is_live(ctx, host, node, &SELECT)? {
        host.document
            .with_mut_viewing(
                &host.window,
                |document, view, (node, args, edit): (_, _, Edit<A>)| {
                    edit(document, view, node, args)
                },
                (node, args, edit),
            )
            .map_err(|error| throw_select_error(ctx, error))?
    } else {
        OptionsEdit::default()
    };
    let placed = match &edited.placed {
        Some(placed) => placed_array(ctx, placed)?.into_value(),
        None => Value::new_null(ctx.clone()),
    };
    array_of(
        ctx,
        [placed, removed_array(ctx, &edited.removed)?.into_value()],
    )
}

fn throw_select_error(ctx: &Ctx<'_>, error: SelectError) -> rquickjs::Error {
    match error {
        SelectError::NotOptionOrGroup => Exception::throw_type(
            ctx,
            "the element is not an option or an optgroup. pass one of them",
        ),
        SelectError::Hierarchy => Exception::throw_dom(
            ctx,
            "HierarchyRequestError",
            "the element contains the select. pass an element outside its ancestors",
        ),
        SelectError::NotFound => Exception::throw_dom(
            ctx,
            "NotFoundError",
            "the reference element is not in the select. pass one of its descendants",
        ),
    }
}

fn set_options_length<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, Coerced<i32>) -> JsResult<Array<'js>> {
    move |ctx, JsNodeId(node), length| {
        let length = unsigned(length) as usize;
        edit_options(&ctx, &host, node, length, |document, view, node, length| {
            Ok(document.set_options_length(view, node, length))
        })
    }
}

/// `setOptionAt(select, index, option | null)`.
fn set_option_at<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, Coerced<i32>, Option<JsNodeId>) -> JsResult<Array<'js>> {
    move |ctx, JsNodeId(node), index, option| {
        let args = (unsigned(index) as usize, option.map(|JsNodeId(id)| id));
        edit_options(&ctx, &host, node, args, |document, view, node, args| {
            document.set_option_at(view, node, args.0, args.1)
        })
    }
}

/// `addOption(select, element, before)`, where `before` is an element handle, an index, `null` or
/// `undefined`.
fn add_option<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, JsNodeId, Value<'js>) -> JsResult<Array<'js>> {
    move |ctx, JsNodeId(node), JsNodeId(element), before| {
        let before = if before.is_null() || before.is_undefined() {
            OptionBefore::None
        } else if let Ok((reference, ..)) = receiver_of(&ctx, &before, &HTML_ELEMENT) {
            OptionBefore::Node(reference)
        } else {
            // The failed probe leaves its `TypeError` pending.
            ctx.catch();
            OptionBefore::Index(Coerced::<i32>::from_js(&ctx, before)?.0.into())
        };
        let args = (element, before);
        edit_options(&ctx, &host, node, args, |document, view, node, args| {
            document.add_option(view, node, args.0, args.1)
        })
    }
}

fn remove_option_at<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, Coerced<i32>) -> JsResult<Array<'js>> {
    move |ctx, JsNodeId(node), Coerced(index)| {
        let index = i64::from(index);
        edit_options(&ctx, &host, node, index, |document, view, node, index| {
            Ok(document.remove_option_at(view, node, index))
        })
    }
}

fn select_form<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node)| {
        let owner = if is_live(&ctx, &host, node, &SELECT)? {
            host.document
                .with(|document, node| form_owner(document.tree(), node), node)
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

    use crate::test_support::{engine_with_bindings, member_error, member_json};

    /// `el(tag, parent, attributes)`, a `select` named `s` in the body and its options `a` and `b`.
    const MOUNT: &str = r"
        const el = (tag, parent, attributes = {}) => {
            const child = loose(tag);
            n.appendChild(parent.__node_id, child.__node_id);
            for (const [name, value] of Object.entries(attributes)) {
                child.setAttribute(name, value);
            }
            return child;
        };
        const s = mk('select');
        const a = el('option', s, { value: 'a' });
        const b = el('option', s, { value: 'b' });
        const ids = () => n.selectOptions(s.__node_id);
    ";

    fn mounted(body: &str) -> serde_json::Value {
        member_json(&format!("{MOUNT}\n{body}")).0
    }

    /// The core hooks the indexed properties call, and what the write hook got.
    const HOOKS: &str = r"
        globalThis.__inca_targets__ = (ids) => ids.map((id) => ({ id }));
        const written = [];
        globalThis.__inca_set_option__ = (select, index, value) => {
            written.push([select === s.__node_id, index, value]);
        };
    ";

    fn indexed(body: &str) -> serde_json::Value {
        mounted(&format!("{HOOKS}\n{body}"))
    }

    #[rstest]
    #[case::has("return [0 in s, 1 in s, 2 in s];", json!([true, true, false]))]
    #[case::own_keys("return Object.keys(s);", json!(["0", "1"]))]
    #[case::read("return [s[0].id === a.__node_id, s[1].id === b.__node_id, s[2] === undefined];", json!([true, true, true]))]
    #[case::no_index("s['01'] = 'x'; return [s['01'], Object.keys(s)];", json!(["x", ["01", "0", "1"]]))]
    #[case::write("s[0] = 'x'; s[7] = null; return written;", json!([[true, 0, "x"], [true, 7, null]]))]
    #[case::define("Object.defineProperty(s, '1', { value: 'y' }); return written;", json!([[true, 1, "y"]]))]
    #[case::define_accessor("return [Reflect.defineProperty(s, '0', { get: () => 1 }), written];", json!([false, []]))]
    #[case::delete("return [Reflect.deleteProperty(s, '1'), Reflect.deleteProperty(s, '2')];", json!([false, true]))]
    #[case::freed("free(s); return [0 in s, Object.keys(s)];", json!([false, []]))]
    #[case::freeze("try { Object.freeze(s); } catch (e) { return [e.name, written]; }", json!(["TypeError", []]))]
    #[case::seal("try { Object.seal(s); } catch (e) { return [e.name, written]; }", json!(["TypeError", []]))]
    #[case::missing_write_hook("delete globalThis.__inca_set_option__; s[0] = 'x'; return written;", json!([]))]
    #[case::throwing_write_hook("globalThis.__inca_set_option__ = () => { throw new RangeError(); }; try { s[0] = 'x'; } catch (e) { return e.name; }", json!("RangeError"))]
    #[case::past_the_array_indices("s[4294967295] = 'x'; return [s[4294967295], written];", json!(["x", []]))]
    #[case::prototype("const p = n.interfacePrototypes(); return Object.getPrototypeOf(p.HTMLSelectElement) === p.HTMLElement;", json!(true))]
    #[case::inherited_member("return Object.getOwnPropertyDescriptor(n.interfacePrototypes().Element, 'tagName').get.call(s);", json!("SELECT"))]
    fn the_options_are_indexed_properties_of_a_select(
        #[case] body: &str,
        #[case] want: serde_json::Value,
    ) {
        assert_eq!(indexed(body), want);
    }

    #[rstest]
    #[case::type_single("s.type", json!("select-one"))]
    #[case::type_multiple("(s.setAttribute('multiple', ''), s.type)", json!("select-multiple"))]
    #[case::length("s.length", json!(2))]
    #[case::selected_index("s.selectedIndex", json!(0))]
    #[case::selected_index_write("(s.selectedIndex = 1, [s.selectedIndex, s.value])", json!([1, "b"]))]
    #[case::selected_index_past_end("(s.selectedIndex = 9, [s.selectedIndex, s.value])", json!([-1, ""]))]
    #[case::selected_index_negative("(s.selectedIndex = -5, s.selectedIndex)", json!(-1))]
    #[case::value_write("(s.value = 'b', [s.value, s.selectedIndex])", json!(["b", 1]))]
    #[case::value_write_no_match("(s.value = 'z', [s.value, s.selectedIndex])", json!(["", -1]))]
    #[case::autocomplete("(s.setAttribute('autocomplete', 'ON'), s.autocomplete)", json!("on"))]
    #[case::disabled("(s.disabled = true, s.getAttribute('disabled'))", json!(""))]
    #[case::multiple("(s.multiple = true, [s.multiple, s.getAttribute('multiple')])", json!([true, ""]))]
    #[case::name("(s.name = 'n', s.getAttribute('name'))", json!("n"))]
    #[case::required("(s.required = true, s.getAttribute('required'))", json!(""))]
    #[case::size_missing("s.size", json!(0))]
    #[case::size_negative("(s.setAttribute('size', '-1'), s.size)", json!(0))]
    #[case::size_not_a_number("(s.setAttribute('size', 'abc'), s.size)", json!(0))]
    #[case::size_write("(s.size = 3, [s.size, s.getAttribute('size')])", json!([3, "3"]))]
    #[case::size_write_negative("(s.size = -1, s.getAttribute('size'))", json!("0"))]
    #[case::validation("(s.setCustomValidity('x'), [s.willValidate, s.validationMessage, s.checkValidity()])", json!([true, "x", false]))]
    fn a_select_member_reads_and_writes(#[case] expression: &str, #[case] want: serde_json::Value) {
        assert_eq!(mounted(&format!("return {expression};")), want);
    }

    #[rstest]
    #[case::options("[ids(), [a.__node_id, b.__node_id]]")]
    #[case::selected_options("[n.selectedOptions(s.__node_id), [a.__node_id]]")]
    #[case::selected_option_count("[n.selectedOptionCount(s.__node_id), 1]")]
    #[case::selected_option_at("[n.selectedOptionAt(s.__node_id, 0), a.__node_id]")]
    #[case::selected_option_at_past_end("[n.selectedOptionAt(s.__node_id, 9), null]")]
    #[case::option_at("[n.optionAt(s.__node_id, 1), b.__node_id]")]
    #[case::option_at_past_end("[n.optionAt(s.__node_id, 9), null]")]
    #[case::named_option(
        "(b.setAttribute('name', 'x'), [n.namedOption(s.__node_id, 'x'), b.__node_id])"
    )]
    #[case::named_option_missing("[n.namedOption(s.__node_id, 'x'), null]")]
    #[case::form(
        "(() => { const f = mk('form'); n.appendChild(f.__node_id, s.__node_id); return [n.selectForm(s.__node_id), f.__node_id]; })()"
    )]
    #[case::form_missing("[n.selectForm(s.__node_id), null]")]
    #[case::labels(
        "(() => { const l = mk('label'); s.setAttribute('id', 's'); l.setAttribute('for', 's'); return [n.selectLabels(s.__node_id), [l.__node_id]]; })()"
    )]
    fn a_select_native_returns_ids(#[case] pair: &str) {
        let got = mounted(&format!("return {pair};"));

        assert_eq!(got[0], got[1]);
    }

    #[rstest]
    #[case::no_before("undefined", json!([0, 1, 2]))]
    #[case::null("null", json!([0, 1, 2]))]
    #[case::element("b", json!([0, 2, 1]))]
    #[case::index("0", json!([2, 0, 1]))]
    #[case::negative_index("-1", json!([0, 1, 2]))]
    fn add_option_takes_an_element_or_an_index_before(
        #[case] before: &str,
        #[case] order: serde_json::Value,
    ) {
        let got = mounted(&format!(
            r"
            const c = loose('option');
            n.addOption(s.__node_id, c.__node_id, {before});
            const all = [a, b, c].map((o) => o.__node_id);
            return ids().map((id) => all.indexOf(id));
            "
        ));

        assert_eq!(got, order);
    }

    #[test]
    fn add_option_with_an_index_before_leaves_no_exception_pending() {
        let (engine, _host) = engine_with_bindings();

        engine
            .eval::<()>(
                r"
                const n = __inca_native__;
                const [s] = n.createNode('select');
                const [o] = n.createNode('option');
                n.addOption(s.__node_id, o.__node_id, 0);
                ",
            )
            .unwrap();

        engine.with(|ctx| assert!(!ctx.catch().is_error()));
    }

    #[rstest]
    #[case::not_an_option("n.addOption(s.__node_id, loose('div').__node_id, null)", "TypeError")]
    #[case::hierarchy(
        "(() => { const g = mk('optgroup'); n.appendChild(g.__node_id, s.__node_id); n.addOption(s.__node_id, g.__node_id, null); })()",
        "HierarchyRequestError"
    )]
    #[case::not_found(
        "n.addOption(s.__node_id, loose('option').__node_id, loose('option'))",
        "NotFoundError"
    )]
    #[case::not_an_option_at_index(
        "n.setOptionAt(s.__node_id, 0, loose('div').__node_id)",
        "TypeError"
    )]
    fn a_refused_edit_throws(#[case] call: &str, #[case] name: &str) {
        assert_eq!(member_error(&format!("{MOUNT}\n{call};")), name);
    }

    #[rstest]
    #[case::set_length("n.setOptionsLength(s.__node_id, 1)", json!([null, [["b"]]]))]
    #[case::remove("n.removeOptionAt(s.__node_id, 0)", json!([null, [["a"]]]))]
    #[case::remove_negative("n.removeOptionAt(s.__node_id, -1)", json!([null, []]))]
    #[case::remove_at_index_with_null("n.setOptionAt(s.__node_id, 1, null)", json!([null, [["b"]]]))]
    #[case::replace("n.setOptionAt(s.__node_id, 0, loose('option').__node_id)", json!([["new"], [["a"]]]))]
    fn an_edit_returns_the_placed_and_the_removed_nodes(
        #[case] call: &str,
        #[case] want: serde_json::Value,
    ) {
        let got = mounted(&format!(
            r"
            const names = new Map([[a.__node_id, 'a'], [b.__node_id, 'b']]);
            const named = (list) => list.map((id) => names.get(id) ?? 'new');
            const [placed, removed] = {call};
            return [placed && named(placed[1]), removed.map(named)];
            "
        ));

        assert_eq!(got, want);
    }

    #[rstest]
    #[case::type_("s.type", json!(""))]
    #[case::selected_index("s.selectedIndex", json!(0))]
    #[case::value("(s.value = 'b', s.value)", json!(""))]
    #[case::length("s.length", json!(0))]
    #[case::size("s.size", json!(0))]
    #[case::options("n.selectOptions(s.__node_id)", json!([]))]
    #[case::selected_option_count("n.selectedOptionCount(s.__node_id)", json!(0))]
    #[case::selected_option_at("n.selectedOptionAt(s.__node_id, 0)", json!(null))]
    #[case::option_at("n.optionAt(s.__node_id, 0)", json!(null))]
    #[case::named_option("n.namedOption(s.__node_id, 'x')", json!(null))]
    #[case::form("n.selectForm(s.__node_id)", json!(null))]
    #[case::edit("n.setOptionsLength(s.__node_id, 3)", json!([null, []]))]
    fn a_member_of_a_freed_select_reads_the_default(
        #[case] expression: &str,
        #[case] want: serde_json::Value,
    ) {
        assert_eq!(mounted(&format!("free(s); return {expression};")), want);
    }

    #[rstest]
    #[case::getter(
        "Object.getOwnPropertyDescriptor(Object.getPrototypeOf(s), 'value').get.call(a)"
    )]
    #[case::reflection(
        "Object.getOwnPropertyDescriptor(Object.getPrototypeOf(s), 'name').get.call(a)"
    )]
    #[case::native("n.selectOptions(a.__node_id)")]
    #[case::edit("n.removeOptionAt(a.__node_id, 0)")]
    fn a_select_member_on_another_tag_throws_a_type_error(#[case] call: &str) {
        assert_eq!(member_error(&format!("{MOUNT}\n{call};")), "TypeError");
    }
}
