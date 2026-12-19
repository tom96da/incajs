// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The natives that insert parsed markup, or copies of a run of siblings, and return their range.

use std::rc::Rc;

use rquickjs::{Array, Ctx, Result as JsResult, Value};

use inca_node::NodeId;

use crate::bindings::convert::{JsNamespace, JsNodeId, or_null, throw_tree_error};
use crate::bindings::{Host, Natives};

/// `insertMarkup` and `insertCopies`. Each returns `[first, last]` of the inserted nodes, so the
/// call builds no handle.
pub(crate) fn install_insert_markup(n: &Natives<'_, '_>) -> JsResult<()> {
    n.set("insertMarkup", insert_markup)?;
    n.set("insertCopies", insert_copies)
}

/// `[first, last]`, or `null` for no range.
fn range_value<'js>(ctx: &Ctx<'js>, range: Option<(NodeId, NodeId)>) -> JsResult<Value<'js>> {
    or_null(
        ctx,
        range
            .map(|(first, last)| {
                let array = Array::new(ctx.clone())?;
                array.set(0, first)?;
                array.set(1, last)?;
                Ok::<_, rquickjs::Error>(array)
            })
            .transpose()?,
    )
}

/// Parses `markup` as content of `namespace` and inserts the nodes into `parent` before `ref`, or
/// last for `null`. Returns `[first, last]` of the inserted nodes, or `null` for empty markup.
fn insert_markup<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, Option<JsNodeId>, String, JsNamespace) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(parent), reference, markup, JsNamespace(namespace)| {
        let range = host
            .document
            .with_mut_viewing(
                &host.window,
                |document, view, (parent, reference, namespace, markup): (_, _, _, String)| {
                    document.insert_markup(view, parent, reference, namespace, &markup)
                },
                (parent, reference.map(|JsNodeId(id)| id), namespace, markup),
            )
            .map_err(|err| throw_tree_error(&ctx, err))?;
        range_value(&ctx, range)
    }
}

/// Copies the run of siblings from `first` to `last` deep and inserts the copies into `parent`
/// before `ref`, or last for `null`. Returns `[first, last]` of the copies, or `null` without a
/// change when the run is not intact.
fn insert_copies<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, Option<JsNodeId>, JsNodeId, JsNodeId) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(parent), reference, JsNodeId(first), JsNodeId(last)| {
        let range = host
            .document
            .with_mut_viewing(
                &host.window,
                |document, view, (parent, reference, first, last)| {
                    document.insert_copies(view, parent, reference, first, last)
                },
                (parent, reference.map(|JsNodeId(id)| id), first, last),
            )
            .map_err(|err| throw_tree_error(&ctx, err))?;
        range_value(&ctx, range)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use crate::test_support::error_name;
    use crate::tests::engine_with_setup;

    /// `p > (a, b)`, a text node `t` and `loose` without a parent. `names` lists the node names
    /// of the children of `p`, and `range` the names of a `[first, last]` result.
    const SETUP: &str = r"
        globalThis.n = __inca_native__;
        const make = (tag) => n.createNode(tag)[0].__node_id;
        globalThis.p = make('div');
        globalThis.a = make('span');
        globalThis.b = make('i');
        globalThis.t = make('#text');
        globalThis.loose = make('span');
        n.appendChild(p, a);
        n.appendChild(p, b);
        const name = (id) => n.nodeHandle(id)[0].nodeName;
        globalThis.names = () => n.childNodeIds(p).map(name);
        globalThis.range = (r) => r && r.map(name);
        ";

    #[rstest]
    #[case::append("null", r#"["SPAN","I","P","B"]"#)]
    #[case::before_the_reference("b", r#"["SPAN","P","B","I"]"#)]
    fn insert_markup_puts_the_nodes_at_the_reference(
        #[case] reference: &str,
        #[case] expected: &str,
    ) {
        let (engine, _host) = engine_with_setup(SETUP);

        let order: String = engine
            .eval(&format!(
                r"
                n.insertMarkup(p, {reference}, '<p></p><b></b>', null);
                JSON.stringify(names());
                "
            ))
            .unwrap();

        assert_eq!(order, expected);
    }

    #[test]
    fn insert_markup_returns_the_first_and_last_node_inserted() {
        let (engine, _host) = engine_with_setup(SETUP);

        let result: String = engine
            .eval("JSON.stringify(range(n.insertMarkup(p, null, '<p></p>x<b></b>', null)))")
            .unwrap();

        assert_eq!(result, r#"["P","B"]"#);
    }

    #[test]
    fn insert_markup_returns_null_for_empty_markup() {
        let (engine, _host) = engine_with_setup(SETUP);

        let result: String = engine
            .eval("JSON.stringify(n.insertMarkup(p, null, '', null))")
            .unwrap();

        assert_eq!(result, "null");
    }

    #[rstest]
    #[case::svg("'svg'", "circle", "http://www.w3.org/2000/svg")]
    #[case::mathml("'mathml'", "mi", "http://www.w3.org/1998/Math/MathML")]
    fn insert_markup_parses_in_the_namespace_it_names(
        #[case] namespace: &str,
        #[case] tag: &str,
        #[case] expected: &str,
    ) {
        let (engine, _host) = engine_with_setup(SETUP);

        let uri: String = engine
            .eval(&format!(
                r"
                const [first] = n.insertMarkup(p, null, '<{tag}></{tag}>', {namespace});
                n.nodeHandle(first)[0].namespaceURI;
                "
            ))
            .unwrap();

        assert_eq!(uri, expected);
    }

    #[test]
    fn insert_markup_throws_a_type_error_for_an_unknown_namespace() {
        let (engine, _host) = engine_with_setup(SETUP);

        assert_eq!(
            error_name(&engine, "n.insertMarkup(p, null, '', 'html')"),
            "TypeError"
        );
    }

    #[rstest]
    #[case::not_a_child("insertMarkup(p, loose, '<p></p>', null)", "NotFoundError")]
    #[case::unknown_parent("insertMarkup(99999, null, '<p></p>', null)", "TypeError")]
    #[case::text_parent("insertMarkup(t, null, '<p></p>', null)", "HierarchyRequestError")]
    fn insert_markup_throws_the_dom_error_of_a_failed_check(
        #[case] call: &str,
        #[case] expected: &str,
    ) {
        let (engine, _host) = engine_with_setup(SETUP);

        assert_eq!(error_name(&engine, &format!("n.{call}")), expected);
    }

    #[test]
    fn insert_copies_returns_the_range_of_the_copies() {
        let (engine, _host) = engine_with_setup(SETUP);

        let result: String = engine
            .eval(
                r"
                JSON.stringify(range(n.insertCopies(p, null, a, b)));
                ",
            )
            .unwrap();

        assert_eq!(result, r#"["SPAN","I"]"#);
    }

    #[rstest]
    #[case::no_next_sibling("insertCopies(p, null, b, a)")]
    #[case::freed_first("insertCopies(p, null, 99999, 99999)")]
    fn insert_copies_returns_null_for_a_run_that_is_not_intact(#[case] call: &str) {
        let (engine, _host) = engine_with_setup(SETUP);

        let result: String = engine
            .eval(&format!("JSON.stringify([n.{call}, names()])"))
            .unwrap();

        assert_eq!(result, r#"[null,["SPAN","I"]]"#);
    }

    #[test]
    fn insert_copies_throws_not_found_for_a_reference_that_is_no_child() {
        let (engine, _host) = engine_with_setup(SETUP);

        assert_eq!(
            error_name(&engine, "n.insertCopies(p, loose, a, b)"),
            "NotFoundError"
        );
    }
}
