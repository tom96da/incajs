// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The class `NodeHandle`, whose instances are the node handles of core, the rules that check the
//! receiver of a host member, and the native `nodeHandle`.
//!
//! An instance holds the node id, the kind and the space of the node. It has the stored prototype
//! of its interface and the own property `__node_id`. The handle of an HTML `select` is a
//! [`SelectHandle`], whose options are own indexed properties. The natives that make a node
//! (`createNode`, `createElement`, `createElementNS`, `cloneNode` and `splitText`) build the handle
//! of the new node with the steps of `nodeHandle`: [`HandleParts`], [`prototype_of`] and
//! [`handle_result`].

use std::rc::Rc;

use rquickjs::JsLifetime;
use rquickjs::object::Property;
use rquickjs::{Class, Ctx, IntoJs, Object, Result as JsResult, Value};

use inca_jsenv::class::{plain_class, wrong_receiver};
use inca_jsenv::{exotic_data, exotic_object, required_prototype};
use inca_node::{NodeId, NodeKind, VirtualNode};

use crate::bindings::convert::{JsNodeId, or_null};
use crate::bindings::{Host, Natives};
use crate::event::array_of;

/// The HTML namespace.
pub const HTML: &str = "http://www.w3.org/1999/xhtml";
/// The SVG namespace.
pub const SVG: &str = "http://www.w3.org/2000/svg";
/// The `MathML` namespace.
pub const MATHML: &str = "http://www.w3.org/1998/Math/MathML";

/// Which namespace class an element is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Space {
    /// The HTML namespace.
    Html,
    /// The SVG or `MathML` namespace.
    Foreign,
    /// Any other namespace, or none. Every node that is no element has it.
    Other,
}

impl Space {
    /// The space of an element in `namespace`.
    fn of_namespace(namespace: Option<&str>) -> Self {
        match namespace {
            Some(HTML) => Self::Html,
            Some(SVG | MATHML) => Self::Foreign,
            _ => Self::Other,
        }
    }

    fn bit(self) -> u8 {
        match self {
            Self::Html => 1,
            Self::Foreign => 2,
            Self::Other => 4,
        }
    }
}

/// The instance of `NodeHandle`. It holds the node id and no JS value.
// `NodeHandle` holds plain data and no JS value, so the derive is sound.
#[allow(clippy::disallowed_macros)]
#[derive(JsLifetime)]
pub(crate) struct NodeHandle {
    node: NodeId,
    kind: NodeKind,
    space: Space,
}

plain_class!(NodeHandle, "NodeHandle");

/// The data of the handle of an HTML `select`: that of a `NodeHandle`, and the host its options
/// are read from.
pub(crate) struct SelectHandle {
    pub(crate) node: NodeId,
    kind: NodeKind,
    space: Space,
    pub(crate) host: Rc<Host>,
}

/// What a member needs of its receiver: the kinds and, for an element, the spaces it takes.
pub(crate) struct Rule {
    kinds: u8,
    spaces: u8,
    /// The interface name of the error message.
    name: &'static str,
}

fn kind_bit(kind: NodeKind) -> u8 {
    match kind {
        NodeKind::Element => 1,
        NodeKind::Text => 2,
        NodeKind::Comment => 4,
        NodeKind::Fragment => 8,
        NodeKind::Document => 16,
    }
}

const fn rule(kinds: u8, spaces: u8, name: &'static str) -> Rule {
    Rule {
        kinds,
        spaces,
        name,
    }
}

/// The receiver of a `Node` member: any node.
pub(crate) const NODE: Rule = rule(31, 7, "a Node");
/// The receiver of a `CharacterData` member: a text node or a comment.
pub(crate) const CHARACTER_DATA: Rule = rule(6, 7, "a CharacterData");
/// The receiver of a `Text` member: a text node.
pub(crate) const TEXT: Rule = rule(2, 7, "a Text");
/// The receiver of an `Element` member: an element of any namespace.
pub(crate) const ELEMENT: Rule = rule(1, 7, "an Element");
/// The receiver of an `HTMLElement` member: an element of the HTML namespace.
pub(crate) const HTML_ELEMENT: Rule = rule(1, 1, "an HTMLElement");
/// The receiver of a shared element member: an HTML, SVG or `MathML` element.
pub(crate) const HTML_OR_SVG: Rule = rule(1, 3, "an HTML, SVG or MathML element");
/// The receiver of a `ParentNode` member: an element, a fragment or the document.
pub(crate) const PARENT_NODE: Rule = rule(25, 7, "an Element, Document or DocumentFragment");

/// The node, kind and space of the instance `this`, which has to fit `rule`.
///
/// A node of another kind than an element passes every space.
///
/// # Errors
///
/// Returns a `TypeError` if `this` is no `NodeHandle` or `SelectHandle`, or its kind or space does
/// not fit `rule`.
pub(crate) fn receiver_of<'js>(
    ctx: &Ctx<'js>,
    this: &Value<'js>,
    rule: &Rule,
) -> JsResult<(NodeId, NodeKind, Space)> {
    let wrong = || wrong_receiver(ctx, rule.name);
    let (node, kind, space) = if let Some(select) = exotic_data::<SelectHandle>(this) {
        (select.node, select.kind, select.space)
    } else {
        let handle = Class::<NodeHandle>::from_value(this).map_err(|_| wrong())?;
        let handle = handle.borrow();
        (handle.node, handle.kind, handle.space)
    };
    let space_fits = kind != NodeKind::Element || rule.spaces & space.bit() != 0;
    if rule.kinds & kind_bit(kind) == 0 || !space_fits {
        return Err(wrong());
    }
    Ok((node, kind, space))
}

/// The name of the stored prototype a node takes.
fn prototype_name(kind: NodeKind, space: Space, local_name: &str) -> &'static str {
    match (kind, space) {
        (NodeKind::Element, Space::Html) if local_name == "input" => "HTMLInputElement",
        (NodeKind::Element, Space::Html) if local_name == "textarea" => "HTMLTextAreaElement",
        (NodeKind::Element, Space::Html) if local_name == "form" => "HTMLFormElement",
        (NodeKind::Element, Space::Html) if local_name == "select" => "HTMLSelectElement",
        (NodeKind::Element, Space::Html) if local_name == "option" => "HTMLOptionElement",
        (NodeKind::Element, Space::Html) if local_name == "optgroup" => "HTMLOptGroupElement",
        (NodeKind::Element, Space::Html) => "HTMLElement",
        (NodeKind::Element, Space::Foreign) => "ForeignElement",
        (NodeKind::Element, Space::Other) => "Element",
        (NodeKind::Text, _) => "Text",
        (NodeKind::Comment, _) => "Comment",
        (NodeKind::Fragment, _) => "DocumentFragment",
        (NodeKind::Document, _) => "HTMLDocument",
    }
}

/// What the handle of a node is built from: plain data of the node, read before or after the node
/// exists.
pub(crate) struct HandleParts {
    kind: NodeKind,
    space: Space,
    /// The name of the stored prototype of the node.
    prototype: &'static str,
    /// `"template"` for an HTML `template`, `None` for any other node.
    special: Option<&'static str>,
}

impl HandleParts {
    /// The parts of the existing node `node`.
    pub(crate) fn of(node: &VirtualNode) -> Self {
        Self::created(node.kind(), node.namespace_uri(), node.local_name())
    }

    /// The parts of a node of `kind` named `local_name` in `namespace`, before it is made.
    pub(crate) fn created(kind: NodeKind, namespace: Option<&str>, local_name: &str) -> Self {
        let space = match kind {
            NodeKind::Element => Space::of_namespace(namespace),
            _ => Space::Other,
        };
        let special = match (space, local_name) {
            (Space::Html, "template") => Some("template"),
            _ => None,
        };
        Self {
            kind,
            space,
            prototype: prototype_name(kind, space, local_name),
            special,
        }
    }
}

/// The stored prototype of the interface of a node with `parts`.
///
/// # Errors
///
/// Returns the `TypeError` of [`required_prototype`] when no prototype is stored for it.
pub(crate) fn prototype_of<'js>(ctx: &Ctx<'js>, parts: &HandleParts) -> JsResult<Object<'js>> {
    required_prototype(ctx, parts.prototype)
}

/// A new handle of the node `id` on `proto`: `[handle, top, special]`. `top` is `null` for a
/// connected node and otherwise the id of the top of its tree. Each entry is defined, so no index
/// setter of a prototype runs.
pub(crate) fn handle_result<'js>(
    ctx: &Ctx<'js>,
    host: &Rc<Host>,
    proto: Object<'js>,
    parts: &HandleParts,
    id: NodeId,
    top: Option<NodeId>,
) -> JsResult<Value<'js>> {
    let (node, kind, space) = (id, parts.kind, parts.space);
    let object: Object = if parts.prototype == "HTMLSelectElement" {
        let host = Rc::clone(host);
        exotic_object(
            &proto,
            SelectHandle {
                node,
                kind,
                space,
                host,
            },
        )?
    } else {
        Class::instance_proto(NodeHandle { node, kind, space }, proto)?.into_inner()
    };
    object.prop("__node_id", Property::from(id))?;
    let entries = [
        object.into_value(),
        or_null(ctx, top)?,
        or_null(ctx, parts.special)?,
    ];
    array_of(ctx, entries)?.into_js(ctx)
}

/// `nodeHandle`.
pub(crate) fn install_handle(n: &Natives<'_, '_>) -> JsResult<()> {
    n.set("nodeHandle", node_handle)
}

/// A new handle of the node `id`, on the stored prototype of the node's interface:
/// `[handle, top, special]`, where `top` is `null` for a connected node and otherwise the id of
/// the top of its tree, the node's own id when it has no parent, and `special` is `"template"` or
/// `null`. An id the tree does not have gives `null`.
fn node_handle<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node_id)| {
        let found = host.document.with(
            |document, node_id| {
                document
                    .tree()
                    .get(node_id)
                    .map(|node| (HandleParts::of(node), document.tree().top_of(node_id)))
            },
            node_id,
        );
        let Some((parts, top)) = found else {
            return Ok(Value::new_null(ctx));
        };
        let proto = prototype_of(&ctx, &parts)?;
        handle_result(&ctx, &host, proto, &parts, node_id, top)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use serde_json::json;

    use crate::test_support::{
        HTML, MATHML, SVG, engine_with_bindings, error_name, member_error, member_json,
    };
    use crate::tests::result_past_index_setters;

    /// The name of the interface of the prototype of the handle `handle`.
    fn interface_of(handle: &str) -> String {
        let (engine, _host) = engine_with_bindings();
        engine
            .eval(&format!(
                r"
                const n = __inca_native__;
                const handle = {handle};
                const protos = n.interfacePrototypes();
                Object.keys(protos).find((name) => protos[name] === Object.getPrototypeOf(handle));
                "
            ))
            .unwrap()
    }

    #[rstest]
    #[case::html("n.createNode('div')[0]", "HTMLElement")]
    #[case::html_namespace(&format!("n.createElementNS('{HTML}', 'a')[0]"), "HTMLElement")]
    #[case::input("n.createNode('input')[0]", "HTMLInputElement")]
    #[case::textarea("n.createNode('textarea')[0]", "HTMLTextAreaElement")]
    #[case::textarea_of_a_node(
        "n.nodeHandle(n.createNode('textarea')[0].__node_id)[0]",
        "HTMLTextAreaElement"
    )]
    #[case::svg_textarea(&format!("n.createElementNS('{SVG}', 'textarea')[0]"), "ForeignElement")]
    #[case::svg_input(&format!("n.createElementNS('{SVG}', 'input')[0]"), "ForeignElement")]
    #[case::svg(&format!("n.createElementNS('{SVG}', 'g')[0]"), "ForeignElement")]
    #[case::mathml(&format!("n.createElementNS('{MATHML}', 'mi')[0]"), "ForeignElement")]
    #[case::other_namespace("n.createElementNS('urn:x', 'a')[0]", "Element")]
    #[case::no_namespace("n.createElementNS(null, 'a')[0]", "Element")]
    #[case::text("n.createNode('#text')[0]", "Text")]
    #[case::comment("n.createNode('#comment')[0]", "Comment")]
    #[case::fragment("n.createNode('#fragment')[0]", "DocumentFragment")]
    #[case::document("n.nodeHandle(n.documentNodeId())[0]", "HTMLDocument")]
    #[case::document_copy("n.cloneNode(n.documentNodeId(), false)[0]", "HTMLDocument")]
    fn a_handle_takes_the_prototype_of_its_kind_and_space(
        #[case] handle: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(interface_of(handle), expected);
    }

    #[test]
    fn node_handle_of_a_created_node_is_another_handle_on_the_same_prototype() {
        let (engine, _host) = engine_with_bindings();

        let got: String = engine
            .eval(
                r"
                const n = __inca_native__;
                const made = n.createNode('div')[0];
                const again = n.nodeHandle(made.__node_id)[0];
                const proto = Object.getPrototypeOf(made) === Object.getPrototypeOf(again);
                [made !== again, proto, made.__node_id === again.__node_id].join();
                ",
            )
            .unwrap();

        assert_eq!(got, "true,true,true");
    }

    #[test]
    fn node_handle_defines_its_result_past_an_index_setter() {
        assert_eq!(
            result_past_index_setters(
                r"
                const id = n.createNode('input')[0].__node_id;
                n.appendChild(n.bodyElement(n.documentNodeId()), id);
                ",
                "n.nodeHandle(id)",
                "id"
            ),
            json!([0, "INPUT", null, null])
        );
    }

    #[test]
    fn the_node_id_of_a_handle_is_read_only_hidden_and_fixed() {
        let (engine, _host) = engine_with_bindings();

        let got: String = engine
            .eval(
                r"
                const n = __inca_native__;
                const id = n.createNode('div')[0].__node_id;
                const d = Object.getOwnPropertyDescriptor(n.nodeHandle(id)[0], '__node_id');
                [d.value === id, d.writable, d.enumerable, d.configurable].join();
                ",
            )
            .unwrap();

        assert_eq!(got, "true,false,false,false");
    }

    #[test]
    fn a_handle_of_an_unknown_id_is_null() {
        let (engine, _host) = engine_with_bindings();

        let got: bool = engine
            .eval("__inca_native__.nodeHandle(999) === null")
            .unwrap();

        assert!(got);
    }

    #[rstest]
    #[case::created(
        r"
        const id = n.createNode('div')[0].__node_id;
        ",
        "own"
    )]
    #[case::child_of_the_body(
        r"
        const id = n.createNode('div')[0].__node_id;
        n.appendChild(n.bodyElement(n.documentNodeId()), id);
        ",
        "null"
    )]
    #[case::removed(
        r"
        const id = n.createNode('div')[0].__node_id;
        n.appendChild(n.bodyElement(n.documentNodeId()), id);
        n.removeChild(n.bodyElement(n.documentNodeId()), id);
        ",
        "own"
    )]
    #[case::below_a_detached_node(
        r"
        top = n.createNode('div')[0].__node_id;
        const mid = n.createNode('div')[0].__node_id;
        const id = n.createNode('div')[0].__node_id;
        n.appendChild(top, mid);
        n.appendChild(mid, id);
        ",
        "top"
    )]
    #[case::in_the_content_of_a_template(
        r"
        const template = n.createNode('template')[0].__node_id;
        top = n.templateContent(template);
        const id = n.createNode('div')[0].__node_id;
        n.appendChild(top, id);
        ",
        "top"
    )]
    fn a_handle_gives_the_top_of_its_tree(#[case] setup: &str, #[case] expected: &str) {
        let (engine, _host) = engine_with_bindings();

        let got: String = engine
            .eval(&format!(
                r"
                const n = __inca_native__;
                let top = -1;
                {setup}
                const top_id = n.nodeHandle(id)[1];
                top_id === null ? 'null' : top_id === id ? 'own' : top_id === top ? 'top' : 'other';
                "
            ))
            .unwrap();

        assert_eq!(got, expected);
    }

    #[test]
    fn a_created_handle_result_gives_its_own_id_as_top() {
        let (engine, _host) = engine_with_bindings();

        let got: bool = engine
            .eval(
                r"
                const n = __inca_native__;
                const [handle, top] = n.createNode('div');
                top === handle.__node_id;
                ",
            )
            .unwrap();

        assert!(got);
    }

    #[rstest]
    #[case::input("n.createNode('input')", "null")]
    #[case::template("n.createNode('template')", r#""template""#)]
    #[case::html_namespace_input(&format!("n.createElementNS('{HTML}', 'input')"), "null")]
    #[case::svg_template(&format!("n.createElementNS('{SVG}', 'template')"), "null")]
    #[case::div("n.createNode('div')", "null")]
    fn a_created_handle_result_names_the_special_element(
        #[case] create: &str,
        #[case] expected: &str,
    ) {
        let (engine, _host) = engine_with_bindings();

        let got: String = engine
            .eval(&format!(
                r"
                const n = __inca_native__;
                const [, , special] = {create};
                JSON.stringify(special);
                "
            ))
            .unwrap();

        assert_eq!(got, expected);
    }

    #[test]
    fn structured_clone_refuses_a_handle() {
        let (engine, _host) = engine_with_bindings();

        let got = error_name(
            &engine,
            r"
            const n = __inca_native__;
            structuredClone(n.createNode('div')[0]);
            ",
        );

        assert_eq!(got, "DataCloneError");
    }

    #[test]
    fn structured_clone_copies_a_plain_object_of_the_shape_of_a_handle() {
        let (engine, _host) = engine_with_bindings();

        let got: String = engine
            .eval(
                r"
                const n = __inca_native__;
                const handle = n.createNode('div')[0];
                const plain = Object.create(Object.getPrototypeOf(handle));
                Object.defineProperty(plain, '__node_id', { value: 1, enumerable: true });
                typeof structuredClone(plain);
                ",
            )
            .unwrap();

        assert_eq!(got, "object");
    }

    #[rstest]
    #[case::comment("n.createNode('#comment')[0].__node_id")]
    #[case::fragment("n.createNode('#fragment')[0].__node_id")]
    #[case::document("n.documentNodeId()")]
    fn an_element_member_called_on_a_handle_of_another_kind_throws_the_receiver_error(
        #[case] make: &str,
    ) {
        let (engine, _host) = engine_with_bindings();

        let got = error_name(
            &engine,
            &format!(
                r"
                const n = __inca_native__;
                const handle = n.nodeHandle({make})[0];
                const element = n.interfacePrototypes().Element;
                Object.getOwnPropertyDescriptor(element, 'tagName').get.call(handle);
                "
            ),
        );

        assert_eq!(got, "TypeError");
    }

    #[rstest]
    #[case::plain_object("({})")]
    #[case::inheriting_object("Object.create(mk('div'))")]
    #[case::forged(
        "Object.defineProperty(Object.create(Element.prototype), '__node_id', { value: 1 })"
    )]
    fn a_member_throws_for_a_receiver_that_is_no_instance(#[case] receiver: &str) {
        assert_eq!(
            member_error(&format!(
                r"
                const get = Object.getOwnPropertyDescriptor(n.interfacePrototypes().Element, 'tagName').get;
                get.call({receiver});
                "
            )),
            "TypeError"
        );
    }

    #[rstest]
    #[case::element_member_on_text("Element", "tagName", "txt('a')", "an Element")]
    #[case::click_on_svg(
        "HTMLElement",
        "click",
        "h(n.createElementNS('http://www.w3.org/2000/svg', 'g')[0].__node_id)",
        "an HTMLElement"
    )]
    #[case::focus_on_null_namespace(
        "HTMLElement",
        "focus",
        "h(n.createElementNS(null, 'a')[0].__node_id)",
        "an HTML, SVG or MathML element"
    )]
    #[case::data_on_element("CharacterData", "data", "mk('div')", "a CharacterData")]
    fn a_member_names_the_interface_of_a_wrong_receiver(
        #[case] proto: &str,
        #[case] key: &str,
        #[case] receiver: &str,
        #[case] name: &str,
    ) {
        let (got, _host) = member_json(&format!(
            r"
            const d = Object.getOwnPropertyDescriptor(n.interfacePrototypes().{proto}, '{key}');
            const f = d.get ?? d.value;
            try {{
                f.call({receiver});
            }} catch (e) {{
                return e.message;
            }}
            "
        ));

        assert_eq!(
            got,
            serde_json::json!(format!(
                "the receiver is not {name}. call the method on an instance"
            ))
        );
    }

    #[rstest]
    #[case::text("txt('a')")]
    #[case::comment("h(n.createNode('#comment')[0].__node_id)")]
    #[case::fragment("h(n.createNode('#fragment')[0].__node_id)")]
    #[case::document("h(n.documentNodeId())")]
    fn a_kind_other_than_an_element_passes_the_node_receiver_in_every_space(#[case] make: &str) {
        let (got, _host) = member_json(&format!("return typeof ({make}).nodeType;"));

        assert_eq!(got, serde_json::json!("number"));
    }
}
