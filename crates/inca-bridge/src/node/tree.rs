// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::rc::Rc;

use rquickjs::convert::Coerced;
use rquickjs::function::Opt;
use rquickjs::{Ctx, Exception, Result as JsResult, Value};

use inca_document::DocumentState;
use inca_node::{NodeId, NodeKind, TreeError};

use crate::bindings::convert::{Flag, JsNodeId, or_null, saturated, throw_tree_error, unsigned};
use crate::bindings::{Host, Natives};
use crate::node::handle::{HTML, HandleParts, handle_result, prototype_of};

/// The retained tree itself: the document and its `head` and `body`, allocating nodes, plus the
/// collection reads `childCount`, `childAt`, `namedChild` and `childNames` (a freed node has no
/// children), `templateContent`, `holdNode` and `releaseNode`, and with the `test-support` feature
/// `destroyNode`. Freeing a subtree is a tree operation first, even though it also releases the
/// listener/focus state that named its nodes.
pub(crate) fn install_tree(n: &Natives<'_, '_>) -> JsResult<()> {
    n.set("documentNodeId", document_node_id)?;
    n.set("headElement", head_element)?;
    n.set("bodyElement", body_element)?;
    n.set("createNode", create_node)?;
    n.set("childCount", child_count)?;
    n.set("childAt", child_at)?;
    n.set("namedChild", named_child)?;
    n.set("childNames", child_names)?;
    n.set("templateContent", template_content)?;
    // A free without the release hook leaves core with handles that look alive.
    #[cfg(any(test, feature = "test-support"))]
    n.set("destroyNode", destroy_node)?;
    n.set("holdNode", hold_node)?;
    n.set("releaseNode", release_node)
}

fn document_node_id(host: Rc<Host>) -> impl Fn() -> NodeId {
    move || host.document.with(|document, ()| document.document(), ())
}

/// The id of the head element of the document `id`; `null` for a node that is no document or a
/// document without one.
fn head_element<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node_id)| {
        host.require_node(&ctx, node_id)?;
        let head = host.document.with(
            |document, node_id| document.tree().head_element(node_id),
            node_id,
        );
        or_null(&ctx, head)
    }
}

/// The id of the body element of the document `id`; `null` for a node that is no document or a
/// document without one.
fn body_element<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node_id)| {
        host.require_node(&ctx, node_id)?;
        let body = host.document.with(
            |document, node_id| document.tree().body_element(node_id),
            node_id,
        );
        or_null(&ctx, body)
    }
}

/// Creates the node `tag` names, with `data` when it is a text node or comment, and gives its
/// handle as `nodeHandle` does. `data` for any other tag throws a `TypeError` and creates no node.
fn create_node<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, String, Opt<Option<String>>) -> JsResult<Value<'js>> {
    move |ctx, tag, data| {
        let kind =
            NodeKind::of_tag(&tag).ok_or_else(|| throw_tree_error(&ctx, TreeError::UnknownTag))?;
        let data = data.0.flatten();
        if data.is_some() && !matches!(kind, NodeKind::Text | NodeKind::Comment) {
            return Err(Exception::throw_type(
                &ctx,
                "only a #text or #comment node takes data. pass no data for this tag",
            ));
        }
        let parts = HandleParts::created(kind, Some(HTML), &tag);
        let proto = prototype_of(&ctx, &parts)?;
        let id = host
            .document
            .with_mut(
                |document, (tag, data): (String, Option<String>)| {
                    let id = document.create_node(tag);
                    match (id, data) {
                        (Ok(id), Some(data)) => document.set_data(id, data).map(|()| id),
                        (id, _) => id,
                    }
                },
                (tag, data),
            )
            .map_err(|err| throw_tree_error(&ctx, err))?;
        handle_result(&ctx, &host, proto, &parts, id, Some(id))
    }
}

/// The number of children of the node `id`, only the elements with `elementOnly`.
fn child_count(host: Rc<Host>) -> impl Fn(JsNodeId, Flag) -> u32 {
    move |JsNodeId(node_id), element_only| {
        saturated(host.document.with(
            |document, (node_id, element_only)| document.tree().child_count(node_id, element_only),
            (node_id, element_only.0.flatten() == Some(true)),
        ))
    }
}

/// The id of the child of the node `id` at `index`, counting only the elements with
/// `elementOnly`; `null` past the last child.
fn child_at<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, Coerced<i32>, Flag) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node_id), index, element_only| {
        let found = host.document.with(
            |document, (node_id, index, element_only)| {
                document.tree().child_at(node_id, index, element_only)
            },
            (
                node_id,
                unsigned(index) as usize,
                element_only.0.flatten() == Some(true),
            ),
        );
        or_null(&ctx, found)
    }
}

/// The id of the first element child of the node `id` that `HTMLCollection.namedItem` finds for
/// `name`, or `null`.
fn named_child<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId, String) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node_id), name| {
        let found = host.document.with(
            |document, (node_id, name): (_, String)| document.tree().named_child(node_id, &name),
            (node_id, name),
        );
        or_null(&ctx, found)
    }
}

/// The supported property names of the element children of the node `id`.
fn child_names(host: Rc<Host>) -> impl Fn(JsNodeId) -> Vec<String> {
    move |JsNodeId(node_id)| {
        host.document.with(
            |document, node_id| document.tree().child_names(node_id),
            node_id,
        )
    }
}

/// The id of the content fragment of the template `node_id`, `null` for a node that is no template.
fn template_content<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node_id)| {
        host.require_node(&ctx, node_id)?;
        let content = host.document.with(
            |document, node_id| document.tree().template_content(node_id),
            node_id,
        );
        or_null(&ctx, content)
    }
}

#[cfg(any(test, feature = "test-support"))]
fn destroy_node<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<Vec<u32>> {
    move |ctx, JsNodeId(node_id)| {
        if node_id == host.document.with(|document, ()| document.document(), ()) {
            return Err(Exception::throw_type(
                &ctx,
                "the document cannot be destroyed because it belongs to the host",
            ));
        }
        // The method path does not coerce, since its view takes the lifetime of the borrow.
        #[allow(clippy::redundant_closure_for_method_calls)]
        let released = host.document.with_mut_both(
            &host.window,
            |document, view, node_id| document.destroy_node(view, node_id),
            node_id,
        );
        crate::abort::unpin(&ctx, &released.unpin)?;
        inca_jsenv::callbacks::release(&ctx, &released.callbacks)?;
        Ok(released.callbacks)
    }
}

fn hold_node<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId) -> JsResult<()> {
    move |ctx, JsNodeId(node_id)| {
        host.document
            .with_mut(DocumentState::hold, node_id)
            .map_err(|err| throw_tree_error(&ctx, err))
    }
}

fn release_node(host: Rc<Host>) -> impl Fn(JsNodeId) {
    move |JsNodeId(node_id)| {
        host.document.with_mut(DocumentState::release, node_id);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use rstest::rstest;

    use rquickjs::Function;

    use super::create_node;
    use crate::test_support::{engine_with_bindings, engine_with_view, error_name, set_offset};
    use crate::tests::{
        NO_PROTOTYPE, bare_engine, callback_stored, clocked_with_signal_option,
        result_past_index_setters, thrown_and_made,
    };
    use inca_node::NodeId;
    use serde_json::json;

    /// Builds `parent` with the children `a` (div, id `x`), a text node and `b` (span, name `y`).
    const COLLECTION: &str = r"
        const n = __inca_native__;
        const parent = n.createNode('div')[0].__node_id;
        const a = n.createNode('div')[0].__node_id;
        const text = n.createNode('#text')[0].__node_id;
        const b = n.createNode('span')[0].__node_id;
        n.setAttribute(a, 'id', 'x');
        n.setAttribute(b, 'name', 'y');
        n.appendChild(parent, a);
        n.appendChild(parent, text);
        n.appendChild(parent, b);
        ";

    #[rstest]
    #[case::count_of_all("n.childCount(parent)", "3")]
    #[case::count_of_elements("n.childCount(parent, true)", "2")]
    #[case::at_of_all("n.childAt(parent, 1) === text", "true")]
    #[case::at_of_elements("n.childAt(parent, 1, true) === b", "true")]
    #[case::at_past_the_end("n.childAt(parent, 2, true)", "null")]
    #[case::named_by_id("n.namedChild(parent, 'x') === a", "true")]
    #[case::named_by_name("n.namedChild(parent, 'y') === b", "true")]
    #[case::named_no_match("n.namedChild(parent, 'z')", "null")]
    #[case::names("n.childNames(parent).join()", "x,y")]
    fn a_collection_native_reads_the_children(#[case] call: &str, #[case] want: &str) {
        let (engine, _host) = engine_with_bindings();

        let got: String = engine
            .eval(&format!("{COLLECTION} String({call});"))
            .unwrap();

        assert_eq!(got, want);
    }

    #[rstest]
    #[case::count("childCount(999)", "0")]
    #[case::count_of_elements("childCount(999, true)", "0")]
    #[case::at("childAt(999, 0)", "null")]
    #[case::at_of_elements("childAt(999, 0, true)", "null")]
    #[case::named("namedChild(999, 'x')", "null")]
    #[case::names("childNames(999).length", "0")]
    fn a_collection_native_reads_a_freed_node_as_empty(#[case] call: &str, #[case] want: &str) {
        let (engine, _host) = engine_with_bindings();

        let got: String = engine
            .eval(&format!("String(__inca_native__.{call});"))
            .unwrap();

        assert_eq!(got, want);
    }

    #[test]
    fn destroy_node_hands_back_the_callback_ids_of_its_subtree() {
        let (engine, _host) = engine_with_bindings();

        let released: Vec<u32> = engine
            .eval(
                r"
                const body = __inca_native__.bodyElement(__inca_native__.documentNodeId());
                const branch = __inca_native__.createNode('div')[0].__node_id;
                const leaf = __inca_native__.createNode('#text')[0].__node_id;
                __inca_native__.appendChild(body, branch);
                __inca_native__.appendChild(branch, leaf);
                __inca_test_add__(branch, 'click', () => {});
                __inca_test_add__(leaf, 'click', () => {});

                __inca_native__.destroyNode(branch);
                ",
            )
            .unwrap();
        let mut released = released;
        released.sort_unstable();

        assert_eq!(
            released,
            vec![1, 2],
            "a descendant's callback is unreachable from JS once its root is gone"
        );
    }

    /// Builds `body > branch > leaf` with a click listener on each of the two lower nodes.
    const BRANCH_WITH_LISTENERS: &str = r"
        const body = __inca_native__.bodyElement(__inca_native__.documentNodeId());
        const branch = __inca_native__.createNode('div')[0].__node_id;
        const leaf = __inca_native__.createNode('div')[0].__node_id;
        __inca_native__.appendChild(body, branch);
        __inca_native__.appendChild(branch, leaf);
        __inca_test_add__(branch, 'click', () => {});
        __inca_test_add__(leaf, 'click', () => {});
        ";

    #[test]
    fn destroy_node_releases_the_table_entries_of_its_subtree() {
        let (engine, _host) = engine_with_bindings();

        engine
            .eval::<()>(&format!(
                r"
                {BRANCH_WITH_LISTENERS}
                __inca_native__.destroyNode(branch);
                "
            ))
            .unwrap();

        assert!(!callback_stored(&engine, 1));
        assert!(!callback_stored(&engine, 2));
    }

    #[test]
    fn destroy_node_frees_its_subtree() {
        let (engine, host) = engine_with_bindings();

        let branch: NodeId = engine
            .eval(
                r"
                const body = __inca_native__.bodyElement(__inca_native__.documentNodeId());
                const branch = __inca_native__.createNode('div')[0].__node_id;
                const leaf = __inca_native__.createNode('#text')[0].__node_id;
                __inca_native__.appendChild(body, branch);
                __inca_native__.appendChild(branch, leaf);
                __inca_test_add__(branch, 'click', () => {});
                __inca_test_add__(leaf, 'click', () => {});

                __inca_native__.destroyNode(branch);
                branch;
                ",
            )
            .unwrap();

        let children = host.document.with(
            |document, ()| {
                let body = document.tree().body_element(document.document()).unwrap();
                document.tree().get(body).unwrap().children().to_vec()
            },
            (),
        );
        assert_eq!(children, Vec::<u32>::new());
        assert_eq!(
            host.callback_ids(inca_document::EventTargetId::Node(branch), "click"),
            Vec::<u32>::new()
        );
    }

    #[test]
    fn destroy_node_frees_the_scroll_handles_of_the_subtree_only() {
        let (engine, _host, view) = engine_with_view();
        let ids: Vec<NodeId> = engine
            .eval(
                r"
                const body = __inca_native__.bodyElement(__inca_native__.documentNodeId());
                const branch = __inca_native__.createNode('div')[0].__node_id;
                const leaf = __inca_native__.createNode('div')[0].__node_id;
                const kept = __inca_native__.createNode('div')[0].__node_id;
                __inca_native__.appendChild(body, branch);
                __inca_native__.appendChild(branch, leaf);
                __inca_native__.appendChild(body, kept);
                [branch, leaf, kept]
                ",
            )
            .unwrap();
        let (branch, leaf, kept) = (ids[0], ids[1], ids[2]);
        for id in [branch, leaf, kept] {
            set_offset(&view, id, (1.0, 1.0));
        }

        engine
            .eval::<()>(&format!("__inca_native__.destroyNode({branch})"))
            .unwrap();

        let handle = |id| {
            view.with(
                |view, id| {
                    view.offsets
                        .with(|offsets, id| offsets.contains_key(&id), id)
                },
                id,
            )
        };
        assert!(!handle(branch));
        assert!(
            !handle(leaf),
            "a descendant's handle goes with its ancestor"
        );
        assert!(handle(kept), "a surviving node keeps its handle");
    }

    #[test]
    fn destroy_node_is_idempotent() {
        let (engine, _host) = engine_with_bindings();

        let second_pass: Vec<u32> = engine
            .eval(
                r"
                const node = __inca_native__.createNode('div')[0].__node_id;
                __inca_native__.destroyNode(node);
                __inca_native__.destroyNode(node);
                ",
            )
            .unwrap();

        assert_eq!(second_pass, Vec::<u32>::new());
    }

    #[test]
    fn destroying_body_frees_it() {
        let (engine, host) = engine_with_bindings();

        let freed: Vec<u32> = engine
            .eval(
                r"
                const n = __inca_native__;
                const body = n.bodyElement(n.documentNodeId());
                n.destroyNode(body);
                [body];
                ",
            )
            .unwrap();

        assert!(!host.exists(freed[0]));
    }

    #[test]
    fn destroying_the_document_throws_a_type_error() {
        let (engine, host) = engine_with_bindings();

        let (error, _made) = thrown_and_made(
            &engine,
            &host,
            "__inca_native__.destroyNode(__inca_native__.documentNodeId())",
        );

        assert_eq!(
            error,
            "TypeError: the document cannot be destroyed because it belongs to the host"
        );
        assert!(host.exists(host.document_node()));
    }

    #[rstest]
    #[case::head("headElement", "head")]
    #[case::body("bodyElement", "body")]
    fn a_document_native_gives_the_child_of_html(#[case] native: &str, #[case] tag: &str) {
        let (engine, host) = engine_with_bindings();

        let id: NodeId = engine
            .eval(&format!(
                "__inca_native__.{native}(__inca_native__.documentNodeId())"
            ))
            .unwrap();

        host.document.with(
            |document, (id, tag): (_, String)| {
                let node = document.tree().get(id).unwrap();
                assert_eq!(node.local_name(), tag);
                assert_eq!(
                    node.parent(),
                    document.tree().html_element(document.document())
                );
            },
            (id, tag.to_owned()),
        );
    }

    #[rstest]
    #[case::head_of_an_unknown_id("headElement(999)")]
    #[case::body_of_an_unknown_id("bodyElement(999)")]
    fn a_document_native_throws_for_an_unknown_id(#[case] call: &str) {
        let (engine, _host) = engine_with_bindings();

        assert_eq!(
            error_name(&engine, &format!("__inca_native__.{call}")),
            "TypeError"
        );
    }

    #[rstest]
    #[case::head("headElement")]
    #[case::body("bodyElement")]
    fn a_document_native_of_an_element_id_is_null(#[case] native: &str) {
        let (engine, _host) = engine_with_bindings();

        let is_null: bool = engine
            .eval(&format!(
                r"
                const n = __inca_native__;
                n.{native}(n.bodyElement(n.documentNodeId())) === null;
                "
            ))
            .unwrap();

        assert!(is_null);
    }

    #[rstest]
    #[case::head("headElement", 2)]
    #[case::body("bodyElement", 3)]
    fn a_document_native_of_a_copied_document_gives_its_own_child(
        #[case] native: &str,
        #[case] at: usize,
    ) {
        let (engine, host) = engine_with_bindings();

        let ids: Vec<NodeId> = engine
            .eval(&format!(
                r"
                const n = __inca_native__;
                const button = n.createNode('button')[0].__node_id;
                n.appendChild(n.bodyElement(n.documentNodeId()), button);
                n.focusNode(button);
                const copy = n.cloneNode(n.documentNodeId(), true)[0].__node_id;
                [copy, n.{native}(copy)];
                "
            ))
            .unwrap();

        let subtree = host.document.with(
            |document, root| document.tree().subtree_with_content(root),
            ids[0],
        );
        assert_eq!(ids[1], subtree[at]);
    }

    #[test]
    fn template_content_is_the_same_fragment_on_each_read() {
        let (engine, _host) = engine_with_bindings();

        let same: bool = engine
            .eval(
                r"
                const n = __inca_native__;
                const template = n.createNode('template')[0].__node_id;
                const content = n.templateContent(template);
                content !== template && content === n.templateContent(template);
                ",
            )
            .unwrap();

        assert!(same);
    }

    #[test]
    fn template_content_of_a_div_is_null() {
        let (engine, _host) = engine_with_bindings();

        let is_null: bool = engine
            .eval("__inca_native__.templateContent(__inca_native__.createNode('div')[0].__node_id) === null;")
            .unwrap();

        assert!(is_null);
    }

    #[test]
    fn template_content_of_an_unknown_node_throws_type_error() {
        let (engine, _host) = engine_with_bindings();

        let caught: bool = engine
            .eval(
                r"
                let caught = false;
                try {
                    __inca_native__.templateContent(999);
                } catch (e) {
                    caught = e instanceof TypeError;
                }
                caught;
                ",
            )
            .unwrap();

        assert!(caught);
    }

    #[test]
    fn hold_node_throws_type_error_for_an_unknown_id() {
        let (engine, _host) = engine_with_bindings();

        let type_error: bool = engine
            .eval(
                r"
                let type_error = false;
                try {
                    __inca_native__.holdNode(999);
                } catch (e) {
                    type_error = e instanceof TypeError;
                }
                type_error;
                ",
            )
            .unwrap();

        assert!(type_error);
    }

    #[test]
    fn release_node_ignores_an_unknown_id() {
        let (engine, _host) = engine_with_bindings();

        let threw: bool = engine
            .eval(
                r"
                let threw = false;
                try {
                    __inca_native__.releaseNode(999);
                } catch (e) {
                    threw = true;
                }
                threw;
                ",
            )
            .unwrap();

        assert!(!threw);
    }

    #[test]
    fn a_held_node_survives_a_sweep_until_it_is_released() {
        let (engine, host) = engine_with_bindings();
        let node: NodeId = engine
            .eval("const n = __inca_native__.createNode('div')[0].__node_id; __inca_native__.holdNode(n); n;")
            .unwrap();

        assert!(host.sweep_orphans().is_none());
        assert!(host.exists(node));

        engine
            .eval::<()>(&format!("__inca_native__.releaseNode({node})"))
            .unwrap();
        let released = host.sweep_orphans().unwrap();
        assert_eq!(released.nodes, [node]);
    }

    #[test]
    fn the_free_of_a_node_unlinks_its_listeners() {
        let f = clocked_with_signal_option();
        f.engine
            .eval::<()>("add(node, () => {}, s); n.destroyNode(node);")
            .unwrap();

        assert_eq!(f.host.link_count(), 0);
    }

    #[test]
    fn freeing_a_node_unpins_the_dependent_its_listener_names() {
        let f = clocked_with_signal_option();
        f.engine
            .eval::<()>(
                r"
                (() => {
                    const dependent = AbortSignal.any([s]);
                    add(node, () => {}, dependent);
                    globalThis.w = new WeakRef(dependent);
                })();
                n.destroyNode(node);
                ",
            )
            .unwrap();

        for _ in 0..2 {
            f.engine.with(|ctx| ctx.run_gc());
            drop(f.engine.run_jobs());
        }

        assert_eq!(f.json("w.deref() === undefined"), json!(true));
    }

    #[rstest]
    #[case::text("#text")]
    #[case::comment("#comment")]
    fn create_node_with_data_makes_a_node_that_holds_it(#[case] tag: &str) {
        let (engine, _host) = engine_with_bindings();

        let got: String = engine
            .eval(&format!(
                "__inca_native__.createNode('{tag}', 'abc')[0].nodeValue"
            ))
            .unwrap();

        assert_eq!(got, "abc");
    }

    #[rstest]
    #[case::absent("")]
    #[case::undefined(", undefined")]
    #[case::null(", null")]
    fn create_node_without_data_makes_an_empty_text_node(#[case] data: &str) {
        let (engine, _host) = engine_with_bindings();

        let got: String = engine
            .eval(&format!(
                r"
                const t = __inca_native__.createNode('#text'{data})[0];
                JSON.stringify([t.nodeName, t.nodeValue]);
                "
            ))
            .unwrap();

        assert_eq!(got, r##"["#text",""]"##);
    }

    #[test]
    fn create_node_with_data_for_an_element_throws_type_error_and_makes_no_node() {
        let (engine, host) = engine_with_bindings();

        let got = thrown_and_made(&engine, &host, "__inca_native__.createNode('div', 'abc')");

        assert_eq!(
            got,
            (
                "TypeError: only a #text or #comment node takes data. pass no data for this tag"
                    .to_owned(),
                0
            )
        );
    }

    #[test]
    fn create_node_with_data_that_is_no_string_throws_type_error_and_makes_no_node() {
        let (engine, host) = engine_with_bindings();

        let (thrown, made) =
            thrown_and_made(&engine, &host, "__inca_native__.createNode('#text', 1)");

        assert!(thrown.starts_with("TypeError: "), "{thrown}");
        assert_eq!(made, 0);
    }

    #[test]
    fn create_node_without_a_stored_prototype_throws_and_makes_no_node() {
        let (engine, host) = bare_engine(|ctx, host| Function::new(ctx, create_node(host)));

        let (thrown, made) = thrown_and_made(&engine, &host, "native('div')");

        assert!(
            thrown.starts_with(&format!("TypeError: {NO_PROTOTYPE}")),
            "{thrown}"
        );
        assert_eq!(made, 0);
    }

    #[test]
    fn create_node_of_an_unknown_tag_throws_before_it_reads_a_prototype() {
        let (engine, host) = bare_engine(|ctx, host| Function::new(ctx, create_node(host)));

        let (thrown, _) = thrown_and_made(&engine, &host, "native('#bogus')");

        assert_eq!(
            thrown,
            concat!(
                "TypeError: the tag starts with # but names no kind of node. ",
                "use #text, #comment, #document or #fragment"
            )
        );
    }

    #[test]
    fn create_node_defines_its_result_past_an_index_setter() {
        assert_eq!(
            result_past_index_setters("", "n.createNode('input')", "next"),
            json!([0, "INPUT", "own", null])
        );
    }
}
