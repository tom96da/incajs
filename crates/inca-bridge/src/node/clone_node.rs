// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `cloneNode` native.

use std::rc::Rc;

use rquickjs::convert::Coerced;
use rquickjs::{Ctx, Result as JsResult, Value};

use inca_node::TreeError;

use crate::bindings::Host;
use crate::bindings::convert::{JsNodeId, throw_tree_error};
use crate::node::handle::{HandleParts, handle_result, prototype_of};

/// Copies the node `node_id`, with its descendants when `deep` is true, and returns the handle of
/// the copy as `nodeHandle` gives it. The copies include the content of a template. An HTML
/// `input` copy gets the typed text of its original.
pub(super) fn clone_node<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, Coerced<bool>) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node_id), Coerced(deep)| {
        let parts = host
            .document
            .with(
                |document, node_id| document.tree().get(node_id).map(HandleParts::of),
                node_id,
            )
            .ok_or_else(|| throw_tree_error(&ctx, TreeError::NodeNotFound(node_id)))?;
        let proto = prototype_of(&ctx, &parts)?;
        let copy = host
            .document
            .with_mut(
                |document, (node_id, deep)| document.clone_node(node_id, deep),
                (node_id, deep),
            )
            .map_err(|err| throw_tree_error(&ctx, err))?;
        handle_result(&ctx, &host, proto, &parts, copy, Some(copy))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rquickjs::Function;
    use serde_json::json;

    use super::clone_node;
    use crate::test_support::engine_with_bindings;
    use crate::tests::{
        NO_PROTOTYPE, bare_engine, engine_with_family, result_past_index_setters, thrown_and_made,
    };

    #[test]
    fn clone_node_returns_a_copy_handle_with_its_own_id_as_top() {
        let (engine, _host) = engine_with_family();

        let got: String = engine
            .eval(
                r"
                n.appendChild(a, t);
                const [handle, top, special] = n.cloneNode(a, true);
                const copy = handle.__node_id;
                JSON.stringify([![p, a, b, t].includes(copy), top === copy, special]);
                ",
            )
            .unwrap();

        assert_eq!(got, "[true,true,null]");
    }

    #[test]
    fn clone_node_copy_keeps_the_attributes_of_the_original() {
        let (engine, _host) = engine_with_family();

        let got: String = engine
            .eval(
                r"
                const [handle] = n.cloneNode(a, true);
                n.attributeKey(handle.__node_id, 'X');
                ",
            )
            .unwrap();

        assert_eq!(got, "x");
    }

    #[test]
    fn a_deep_clone_node_copies_the_descendants() {
        let (engine, _host) = engine_with_family();

        let count: u32 = engine
            .eval(
                r"
                n.appendChild(a, t);
                n.appendChild(a, c);
                n.childNodeIds(n.cloneNode(a, true)[0].__node_id).length;
                ",
            )
            .unwrap();

        assert_eq!(count, 2);
    }

    #[test]
    fn a_shallow_clone_node_copies_no_descendant() {
        let (engine, _host) = engine_with_family();

        let count: u32 = engine
            .eval(
                r"
                n.appendChild(a, t);
                n.appendChild(a, c);
                n.childNodeIds(n.cloneNode(a, false)[0].__node_id).length;
                ",
            )
            .unwrap();

        assert_eq!(count, 0);
    }

    #[test]
    fn a_deep_clone_node_copies_the_data_of_a_text_descendant() {
        let (engine, _host) = engine_with_family();

        let data: String = engine
            .eval(
                r"
                n.setCharacterData(t, 'abc');
                n.appendChild(a, t);
                n.textContent(n.cloneNode(a, true)[0].__node_id);
                ",
            )
            .unwrap();

        assert_eq!(data, "abc");
    }

    #[test]
    fn a_clone_node_of_the_document_is_a_document_copy() {
        let (engine, _host) = engine_with_family();

        let got: bool = engine
            .eval(
                r"
                const copy = n.cloneNode(n.documentNodeId(), true)[0].__node_id;
                copy !== n.documentNodeId() && n.childNodeIds(copy).length === 1;
                ",
            )
            .unwrap();

        assert!(got);
    }

    #[test]
    fn a_cloned_input_has_the_typed_text_of_its_original() {
        let (engine, _host) = engine_with_family();

        let texts: Vec<String> = engine
            .eval(
                r"
                const field = n.createNode('input')[0];
                field.value = 'typed';
                const copy = n.cloneNode(field.__node_id, false)[0];
                [copy.value, field.value];
                ",
            )
            .unwrap();

        assert_eq!(texts, ["typed", "typed"]);
    }

    #[test]
    fn a_deep_cloned_input_keeps_its_own_typed_text() {
        let (engine, _host) = engine_with_family();

        let texts: Vec<String> = engine
            .eval(
                r"
                const box = n.createNode('div')[0].__node_id;
                const one = n.createNode('input')[0];
                const two = n.createNode('input')[0];
                n.appendChild(box, one.__node_id);
                n.appendChild(box, two.__node_id);
                one.value = 'first';
                two.value = 'second';
                n.childNodeIds(n.cloneNode(box, true)[0].__node_id).map((id) => n.nodeHandle(id)[0].value);
                ",
            )
            .unwrap();

        assert_eq!(texts, ["first", "second"]);
    }

    #[test]
    fn clone_node_of_an_unknown_id_throws_type_error_and_makes_no_node() {
        let (engine, host) = engine_with_family();

        let (thrown, made) = thrown_and_made(&engine, &host, "n.cloneNode(999, true)");

        assert_eq!(
            (thrown, made),
            ("TypeError: unknown node id: 999".to_owned(), 0)
        );
    }

    #[test]
    fn clone_node_copies_the_content_fragment_of_a_template() {
        let (engine, _host) = engine_with_bindings();

        let got: bool = engine
            .eval(
                r"
                const n = __inca_native__;
                const template = n.createNode('template')[0].__node_id;
                const copy = n.cloneNode(template, false)[0].__node_id;
                const content = n.templateContent(copy);
                content !== null && content !== n.templateContent(template);
                ",
            )
            .unwrap();

        assert!(got);
    }

    #[test]
    fn clone_node_without_a_stored_prototype_throws_and_makes_no_node() {
        let (engine, host) = bare_engine(|ctx, host| Function::new(ctx, clone_node(host)));
        let source = host.create("div");

        let (thrown, made) = thrown_and_made(&engine, &host, &format!("native({source}, true)"));

        assert!(
            thrown.starts_with(&format!("TypeError: {NO_PROTOTYPE}")),
            "{thrown}"
        );
        assert_eq!(made, 0);
    }

    #[test]
    fn clone_node_defines_its_result_past_an_index_setter() {
        assert_eq!(
            result_past_index_setters(
                "const field = n.createNode('input')[0].__node_id;",
                "n.cloneNode(field, false)",
                "next"
            ),
            json!([0, "INPUT", "own", null])
        );
    }
}
