// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The markup of an element: the natives behind `innerHTML`, `outerHTML` and `insertAdjacentHTML`
//! and the `innerHTML` and `outerHTML` getters. A write parses the markup in the tree and puts the
//! nodes in place. `setInnerHtml` and `setOuterHtml` return the removed subtrees, and
//! `insertAdjacentHtml` returns nothing. A freed element reads `""` from a getter.

use std::rc::Rc;

use rquickjs::{Array, Ctx, Exception, Result as JsResult};

use inca_document::{Position, children_of};
use inca_jsenv::required_prototype;
use inca_node::{HtmlScope, NodeId};

use crate::bindings::convert::{JsNodeId, throw_tree_error};
use crate::bindings::members::{Shared, getter};
use crate::bindings::{Host, Natives};
use crate::node::handle::ELEMENT;
use crate::node::{removed_array, removed_lists};

pub(crate) fn install_html(n: &Natives<'_, '_>) -> JsResult<()> {
    n.set("setInnerHtml", set_inner_html)?;
    n.set("setOuterHtml", set_outer_html)?;
    n.set("insertAdjacentHtml", insert_adjacent_html)
}

/// Reads `text` as a position, ignoring ASCII case. Any other string throws a `SyntaxError`.
fn parse_position(ctx: &Ctx<'_>, text: &str) -> JsResult<Position> {
    Position::from_name(text).ok_or_else(|| {
        Exception::throw_dom(
            ctx,
            "SyntaxError",
            &format!(
                "unknown position: {text}. use beforebegin, afterbegin, beforeend or afterend"
            ),
        )
    })
}

/// Replaces all children of `node_id`, or of its content for a template, with the nodes `markup`
/// parses to in the context of the node. Returns the removed subtrees.
fn set_inner_html<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, String) -> JsResult<Array<'js>> {
    move |ctx, JsNodeId(node_id), markup| {
        let (container, parsed) = host
            .document
            .with_mut(
                |document, (node_id, markup): (_, String)| document.parse_inner(node_id, &markup),
                (node_id, markup),
            )
            .map_err(|err| throw_tree_error(&ctx, err))?;
        let old = host.document.with(
            |document, container| children_of(document.tree(), container),
            container,
        );
        lose_focus_in(&ctx, &host, &old);
        let removed = host
            .document
            .with_mut_viewing(
                &host.window,
                |document, view, (container, parsed)| {
                    let old = document.replace_children(view, container, &parsed)?;
                    Ok(removed_lists(document.tree(), &old))
                },
                (container, parsed),
            )
            .map_err(|err| throw_tree_error(&ctx, err))?;
        removed_array(&ctx, &removed)
    }
}

/// Replaces `node_id` with the nodes `markup` parses to in the context of its parent and returns
/// the removed subtrees. A node without a parent changes nothing and gives none. A node whose
/// parent is a document throws.
fn set_outer_html<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, String) -> JsResult<Array<'js>> {
    move |ctx, JsNodeId(node_id), markup| {
        let Some(parsed) = host
            .document
            .with_mut(
                |document, (node_id, markup): (_, String)| document.parse_outer(node_id, &markup),
                (node_id, markup),
            )
            .map_err(|err| throw_tree_error(&ctx, err))?
        else {
            return Array::new(ctx.clone());
        };
        lose_focus_in(&ctx, &host, &[node_id]);
        let removed = host
            .document
            .with_mut_viewing(
                &host.window,
                |document, view, (node_id, parsed)| {
                    let replaced = document.replace_with(view, node_id, &parsed)?;
                    let gone: &[NodeId] = if replaced { &[node_id] } else { &[] };
                    Ok(removed_lists(document.tree(), gone))
                },
                (node_id, parsed),
            )
            .map_err(|err| throw_tree_error(&ctx, err))?;
        removed_array(&ctx, &removed)
    }
}

/// Parses `markup` and inserts the nodes at `position` relative to `node_id`. Nothing leaves the
/// tree.
fn insert_adjacent_html<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, String, String) -> JsResult<()> {
    move |ctx, JsNodeId(node_id), position, markup| {
        let position = parse_position(&ctx, &position)?;
        host.document
            .with_mut_viewing(
                &host.window,
                |document, view, (node_id, position, markup): (_, _, String)| {
                    let (container, reference, parsed) =
                        document.parse_adjacent(node_id, position, &markup)?;
                    document
                        .insert_parsed(view, &parsed, container, reference)
                        .map(drop)
                },
                (node_id, position, markup),
            )
            .map_err(|err| throw_tree_error(&ctx, err))
    }
}

/// Fires `blur` and `focusout` at the focused node when it sits in a subtree of `roots`. A
/// listener may change the tree, so the caller resolves its nodes again afterwards.
fn lose_focus_in(ctx: &Ctx<'_>, host: &Rc<Host>, roots: &[NodeId]) {
    let focused = host.document.with(
        |document, roots: Vec<NodeId>| {
            document
                .focus()
                .visual_focus(document.tree(), document.style())
                .filter(|&focused| {
                    document
                        .tree()
                        .ancestors(focused)
                        .any(|ancestor| roots.contains(&ancestor))
                })
        },
        roots.to_vec(),
    );
    if let Some(focused) = focused {
        crate::event::lose_focus(ctx, host, focused);
    }
}

/// The markup of the node `id`, `""` for a freed node.
fn markup(ctx: &Ctx<'_>, host: &Shared, id: NodeId, scope: HtmlScope) -> JsResult<String> {
    host.document
        .with(
            |document, (id, scope)| {
                if document.tree().get(id).is_none() {
                    return Ok(String::new());
                }
                document.tree().serialize_html(id, scope)
            },
            (id, scope),
        )
        .map_err(|err| throw_tree_error(ctx, err))
}

/// Defines the `innerHTML` and `outerHTML` getters on `Element.prototype`.
pub(super) fn install_getters(ctx: &Ctx<'_>, host: &Rc<Host>) -> JsResult<()> {
    let proto = required_prototype(ctx, "Element")?;
    getter(
        ctx,
        &proto,
        host,
        "innerHTML",
        &ELEMENT,
        |ctx, host, id, _| markup(ctx, host, id, HtmlScope::Inner),
    )?;
    getter(
        ctx,
        &proto,
        host,
        "outerHTML",
        &ELEMENT,
        |ctx, host, id, _| markup(ctx, host, id, HtmlScope::Outer),
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::rc::Rc;

    use inca_document::DocumentState;
    use inca_jsenv::Engine;
    use rstest::rstest;
    use serde_json::json;

    use crate::Host;
    use crate::test_support::{HTML, MATHML, SVG, engine_with_bindings, error_name, member_json};

    /// `host` is a `div` under `body`. `rows(id)` lists the descendants of `id` in pre-order as
    /// `[tag, index of the parent row or -1, namespace, data]`.
    const SETUP: &str = r"
        const n = __inca_native__;
        const host = n.createNode('div')[0].__node_id;
        n.appendChild(n.bodyElement(n.documentNodeId()), host);
        const protos = n.interfacePrototypes();
        const rows = (root) => {
            const out = [];
            const walk = (id, parent) => {
                for (const child of n.childNodeIds(id)) {
                    const handle = n.nodeHandle(child)[0];
                    const proto = Object.getPrototypeOf(handle);
                    let leaf = null;
                    if (proto === protos.Text) {
                        leaf = '#text';
                    } else if (proto === protos.Comment) {
                        leaf = '#comment';
                    }
                    const at = out.length;
                    out.push([
                        leaf ?? handle.localName,
                        parent,
                        leaf ? null : handle.namespaceURI,
                        leaf ? n.textContent(child) : null,
                    ]);
                    walk(child, at);
                }
            };
            walk(root, -1);
            return out;
        };
        const html = (id) => n.nodeHandle(id)[0].innerHTML;
        ";

    fn engine() -> (Engine, Rc<Host>) {
        let (engine, host) = engine_with_bindings();
        engine.eval::<()>(SETUP).unwrap();
        (engine, host)
    }

    fn eval(engine: &Engine, js: &str) -> String {
        engine
            .eval(&format!("JSON.stringify((() => {{ {js} }})())"))
            .unwrap()
    }

    #[test]
    fn set_inner_html_puts_the_parsed_nodes_in_place_with_their_namespaces_and_data() {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            r"
            const markup = '<p>a</p>b<!--c--><svg><foreignObject></foreignObject></svg><math><mi>x</mi></math>';
            n.setInnerHtml(host, markup);
            return rows(host);
            ",
        );

        assert_eq!(
            got,
            format!(
                r##"[["p",-1,"{HTML}",null],["#text",0,null,"a"],["#text",-1,null,"b"],["#comment",-1,null,"c"],["svg",-1,"{SVG}",null],["foreignObject",4,"{SVG}",null],["math",-1,"{MATHML}",null],["mi",6,"{MATHML}",null],["#text",7,null,"x"]]"##
            )
        );
    }

    #[test]
    fn set_outer_html_parses_in_the_namespace_of_the_parent() {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            r"
            n.setInnerHtml(host, '<svg><foreignObject></foreignObject></svg>');
            const svg = n.childNodeIds(host)[0];
            n.setOuterHtml(n.childNodeIds(svg)[0], '<title>');
            return rows(svg);
            ",
        );

        assert_eq!(got, format!(r#"[["title",-1,"{SVG}",null]]"#));
    }

    #[test]
    fn set_inner_html_replaces_all_old_children() {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            r"
            n.setInnerHtml(host, '<b></b><i></i>');
            n.setInnerHtml(host, '<u></u>');
            return html(host);
            ",
        );

        assert_eq!(got, r#""<u></u>""#);
    }

    #[test]
    fn an_old_child_keeps_its_listener_after_set_inner_html() {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            r"
            const old = n.createNode('i')[0].__node_id;
            n.appendChild(host, old);
            globalThis.count = 0;
            __inca_test_listen__(old, 'ping', () => {
                count += 1;
            });
            n.setInnerHtml(host, '');
            n.dispatchEvent(old, new Event('ping'));
            return count;
            ",
        );

        assert_eq!(got, "1");
    }

    #[test]
    fn set_inner_html_on_a_template_fills_its_content_and_no_own_child() {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            r"
            const t = n.createNode('template')[0].__node_id;
            n.appendChild(host, t);
            n.setInnerHtml(t, '<b>x</b>');
            const content = n.templateContent(t);
            return [n.childNodeIds(t).length, n.childNodeIds(content).length, html(t)];
            ",
        );

        assert_eq!(got, r#"[0,1,"<b>x</b>"]"#);
    }

    #[test]
    fn insert_adjacent_before_end_on_a_template_adds_an_own_child() {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            r"
            const t = n.createNode('template')[0].__node_id;
            n.appendChild(host, t);
            n.setInnerHtml(t, '<b>x</b>');
            n.insertAdjacentHtml(t, 'beforeend', '<u>y</u>');
            return [n.childNodeIds(t).length, n.childNodeIds(n.templateContent(t)).length];
            ",
        );

        assert_eq!(got, "[1,1]");
    }

    #[test]
    fn set_outer_html_replaces_the_node_and_returns_its_subtree() {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            r"
            n.setInnerHtml(host, '<a></a><b><s></s></b>');
            const b = n.childNodeIds(host)[1];
            const s = n.childNodeIds(b)[0];
            const removed = n.setOuterHtml(b, '<i></i><u></u>');
            return [removed.map((ids) => ids.map((id) => [b, s].indexOf(id))), html(host)];
            ",
        );

        assert_eq!(got, r#"[[[0,1]],"<a></a><i></i><u></u>"]"#);
    }

    #[test]
    fn set_inner_html_returns_the_subtree_of_each_old_child() {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            r"
            n.setInnerHtml(host, '<a><s></s></a><b></b>');
            const [a, b] = n.childNodeIds(host);
            const s = n.childNodeIds(a)[0];
            const removed = n.setInnerHtml(host, '<i></i>');
            return removed.map((ids) => ids.map((id) => [a, s, b].indexOf(id)));
            ",
        );

        assert_eq!(got, "[[0,1],[2]]");
    }

    #[test]
    fn set_inner_html_on_a_template_returns_the_subtrees_of_its_content_children() {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            r"
            const t = n.createNode('template')[0].__node_id;
            n.appendChild(host, t);
            n.setInnerHtml(t, '<b>x</b>');
            const b = n.childNodeIds(n.templateContent(t))[0];
            const removed = n.setInnerHtml(t, '');
            return removed.map((ids) => ids.map((id) => id === b ? 'b' : 'text'));
            ",
        );

        assert_eq!(got, r#"[["b","text"]]"#);
    }

    #[test]
    fn set_outer_html_on_a_parentless_node_returns_no_subtree_and_changes_nothing() {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            r"
            const loose = n.createNode('p')[0].__node_id;
            return [n.setOuterHtml(loose, '<i></i>'), n.nodeHandle(loose)[0].outerHTML];
            ",
        );

        assert_eq!(got, r#"[[],"<p></p>"]"#);
    }

    /// The error name of `call` and how many ids the next `createNode` skips after it.
    fn name_and_skipped_ids(engine: &Engine, call: &str) -> String {
        eval(
            engine,
            &format!(
                r"
                const before = n.createNode('p')[0].__node_id;
                let name = 'none';
                try {{
                    {call};
                }} catch (e) {{
                    name = e.name;
                }}
                return [name, n.createNode('p')[0].__node_id - before - 1];
                "
            ),
        )
    }

    #[test]
    fn set_outer_html_on_the_element_of_the_document_throws_before_parsing() {
        let (engine, _host) = engine();

        assert_eq!(
            name_and_skipped_ids(
                &engine,
                "n.setOuterHtml(n.linkedNode(n.documentNodeId(), 'first', true), '<i></i>')"
            ),
            r#"["NoModificationAllowedError",0]"#
        );
    }

    #[rstest]
    #[case::set_outer_html("n.setOuterHtml(copy, '<i></i>')")]
    #[case::insert_adjacent_html_after_end("n.insertAdjacentHtml(copy, 'afterend', '<i></i>')")]
    fn markup_beside_the_element_of_a_copied_document_throws(#[case] call: &str) {
        let (engine, _host) = engine();

        assert_eq!(
            error_name(
                &engine,
                &format!(
                    r"
                    const copy = n.childNodeIds(n.cloneNode(n.documentNodeId(), true)[0].__node_id)[0];
                    {call};
                    "
                )
            ),
            "NoModificationAllowedError"
        );
    }

    const PLACED: &str = r"
        n.setInnerHtml(host, '<p></p><m><i></i></m><q></q>');
        const m = n.childNodeIds(host)[1];
        n.insertAdjacentHtml(m, POSITION, '<x></x>');
        return html(host);
        ";

    #[rstest]
    #[case::before_begin("beforebegin", r#""<p></p><x></x><m><i></i></m><q></q>""#)]
    #[case::after_begin("afterbegin", r#""<p></p><m><x></x><i></i></m><q></q>""#)]
    #[case::before_end("beforeend", r#""<p></p><m><i></i><x></x></m><q></q>""#)]
    #[case::after_end("afterend", r#""<p></p><m><i></i></m><x></x><q></q>""#)]
    fn insert_adjacent_html_places_the_nodes_at_the_position(
        #[case] position: &str,
        #[case] expected: &str,
    ) {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            &PLACED.replace("POSITION", &format!("'{position}'")),
        );

        assert_eq!(got, expected);
    }

    #[rstest]
    #[case::any_case("BeforeEnd", "none")]
    #[case::unknown("inside", "SyntaxError")]
    fn insert_adjacent_html_reads_a_position_ignoring_case(
        #[case] position: &str,
        #[case] expected: &str,
    ) {
        let (engine, _host) = engine();

        assert_eq!(
            error_name(
                &engine,
                &format!("n.insertAdjacentHtml(host, '{position}', '<i></i>')")
            ),
            expected
        );
    }

    #[rstest]
    #[case::before_begin("beforebegin")]
    #[case::after_end("afterend")]
    fn a_sibling_position_on_a_parentless_node_throws_no_modification_allowed(
        #[case] position: &str,
    ) {
        let (engine, _host) = engine();

        assert_eq!(
            error_name(
                &engine,
                &format!("n.insertAdjacentHtml(n.createNode('p')[0].__node_id, '{position}', 'x')")
            ),
            "NoModificationAllowedError"
        );
    }

    #[rstest]
    #[case::after_end("afterend")]
    #[case::before_begin("beforebegin")]
    fn a_sibling_position_on_html_throws_before_parsing(#[case] position: &str) {
        let (engine, _host) = engine();

        assert_eq!(
            name_and_skipped_ids(
                &engine,
                &format!(
                    "n.insertAdjacentHtml(n.linkedNode(n.documentNodeId(), 'first', true), '{position}', 'x')"
                )
            ),
            r#"["NoModificationAllowedError",0]"#
        );
    }

    #[rstest]
    #[case::before_begin_of_a_child("beforebegin", "child", "x<body></body>")]
    #[case::after_begin_of_html("afterbegin", "root", "x<body></body>")]
    fn an_html_context_parses_in_the_body_context(
        #[case] position: &str,
        #[case] target: &str,
        #[case] expected: &str,
    ) {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            &format!(
                r"
                const root = n.createNode('html')[0].__node_id;
                const child = n.createNode('body')[0].__node_id;
                n.appendChild(root, child);
                n.insertAdjacentHtml({target}, '{position}', '<td>x</td>');
                return html(root);
                "
            ),
        );

        assert_eq!(got, format!("\"{expected}\""));
    }

    const FOCUSED: &str = r"
        const btn = n.createNode('button')[0].__node_id;
        n.appendChild(host, btn);
        n.focusNode(btn);
        globalThis.out = [];
        for (const type of ['blur', 'focusout']) {
            __inca_test_listen__(btn, type, (e) => {
                out.push(e.type);
            });
        }
        ";

    #[test]
    fn a_refused_set_outer_html_fires_no_focus_event() {
        let (engine, _host) = engine();
        engine.eval::<()>(FOCUSED).unwrap();

        let _ = error_name(
            &engine,
            "n.setOuterHtml(n.linkedNode(n.documentNodeId(), 'first', true), '<i></i>')",
        );

        assert_eq!(eval(&engine, "return out;"), "[]");
    }

    #[test]
    fn an_unknown_position_leaves_no_orphan() {
        let (engine, host) = engine();

        let _ = error_name(&engine, "n.insertAdjacentHtml(host, 'inside', '<i></i>')");

        assert!(
            !host
                .document
                .with(|document, ()| document.tree().has_orphans(), ())
        );
    }

    #[test]
    fn nothing_fires_in_an_inactive_window() {
        let (engine, host) = engine();
        engine.eval::<()>(FOCUSED).unwrap();
        host.document
            .with_mut(|document, ()| document.set_window_blurred(true), ());

        let got = eval(&engine, "n.setInnerHtml(host, ''); return out;");

        assert_eq!(got, "[]");
    }

    #[rstest]
    #[case::inner("n.setInnerHtml(host, '')")]
    #[case::outer("n.setOuterHtml(btn, '')")]
    fn a_replacement_fires_the_focus_events_and_drops_the_focus(#[case] call: &str) {
        let (engine, _host) = engine();
        engine.eval::<()>(FOCUSED).unwrap();

        let got = eval(
            &engine,
            &format!(
                r"
                {call};
                const doc = n.documentNodeId();
                return [out, n.activeElement(doc) === n.bodyElement(doc)];
                "
            ),
        );

        assert_eq!(got, r#"[["blur","focusout"],true]"#);
    }

    #[test]
    fn nothing_fires_when_the_focused_node_stays() {
        let (engine, _host) = engine();

        let got = eval(
            &engine,
            &format!(
                r"
                {FOCUSED}
                const other = n.createNode('div')[0].__node_id;
                n.appendChild(host, other);
                n.setInnerHtml(other, '<i></i>');
                n.insertAdjacentHtml(host, 'beforeend', '<u></u>');
                return [out, n.activeElement(n.documentNodeId()) === btn];
                "
            ),
        );

        assert_eq!(got, "[[],true]");
    }

    #[test]
    fn insert_adjacent_html_returns_undefined() {
        let (engine, _host) = engine();

        let got: bool = engine
            .eval("n.insertAdjacentHtml(host, 'beforeend', '<i></i>') === undefined")
            .unwrap();

        assert!(got);
    }

    #[test]
    fn an_unknown_node_throws_type_error() {
        let (engine, _host) = engine();

        assert_eq!(error_name(&engine, "n.setInnerHtml(999, '')"), "TypeError");
    }

    /// Parses `markup` into `host` and returns the id of its first child.
    fn parse_first(engine: &Engine, markup: &str) -> u32 {
        engine
            .eval(&format!(
                r"
                n.setInnerHtml(host, '{markup}');
                n.childNodeIds(host)[0];
                "
            ))
            .unwrap()
    }

    #[rstest]
    #[case::html("<input value=a>", "n.childNodeIds(host)[0]", true)]
    #[case::svg(
        "<svg><input value=a></svg>",
        "n.childNodeIds(n.childNodeIds(host)[0])[0]",
        false
    )]
    fn a_parsed_input_takes_the_value_attribute_as_typed_text_in_html_only(
        #[case] markup: &str,
        #[case] input: &str,
        #[case] typed: bool,
    ) {
        let (engine, host) = engine();

        let id: u32 = engine
            .eval(&format!(
                r"
                n.setInnerHtml(host, '{markup}');
                {input};
                "
            ))
            .unwrap();

        let found = |d: &DocumentState, id| d.text_control(id).is_some();
        assert_eq!(host.document.with(found, id), typed);
    }

    #[rstest]
    #[case::empty(r#"<div style="">"#)]
    #[case::blank(r#"<div style="  ">"#)]
    #[case::valueless("<div style>")]
    fn an_empty_parsed_style_attribute_sets_no_style_props(#[case] markup: &str) {
        let (engine, host) = engine();

        let id = parse_first(&engine, markup);

        assert!(host.document.with(
            |document, id| document.tree().get(id).unwrap().style_props().is_empty(),
            id,
        ));
    }

    #[rstest]
    #[case::empty(r#"<div style="">"#)]
    #[case::blank(r#"<div style="  ">"#)]
    #[case::valueless("<div style>")]
    fn an_empty_parsed_style_attribute_warns_nothing(#[case] markup: &str) {
        let (engine, host) = engine();
        let lines = host
            .document
            .with_mut(|document, ()| document.record_warnings(), ());

        parse_first(&engine, markup);

        assert!(lines.borrow().is_empty());
    }

    #[rstest]
    #[case::inner_html("e.innerHTML")]
    #[case::outer_html("e.outerHTML")]
    fn a_freed_node_reads_the_empty_markup(#[case] read: &str) {
        let (got, _host) = member_json(&format!(
            r"
            const e = mk('div');
            n.appendChild(e.__node_id, n.createNode('span')[0].__node_id);
            free(e);
            return {read};
            "
        ));

        assert_eq!(got, json!(""));
    }

    #[test]
    fn the_markup_getters_serialize_the_node() {
        let (got, _host) = member_json(
            r"
            const e = mk('div');
            e.setAttribute('a', 'b');
            n.appendChild(e.__node_id, n.createNode('span')[0].__node_id);
            return [e.innerHTML, e.outerHTML];
            ",
        );

        assert_eq!(
            got,
            json!(["<span></span>", "<div a=\"b\"><span></span></div>"])
        );
    }
}
