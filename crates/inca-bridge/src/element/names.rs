// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The names of an element: the natives `createElement`, `createElementNS` and `attributeKey`, the
//! name members `tagName`, `localName`, `namespaceURI` and `prefix`, and the install of the element
//! natives that allocate an element and write its attributes and style props. An element the host
//! has freed reads `""` for the first two names and `null` for the others.

use std::rc::Rc;

use rquickjs::{Ctx, Exception, Result as JsResult, Value};

use inca_document::{NameError, is_element_local_name, validate_and_extract};
use inca_jsenv::class::define_this_getter;
use inca_node::{NodeKind, VirtualNode};

use super::attributes::folded_key;
use crate::bindings::Host;
use crate::bindings::Natives;
use crate::bindings::convert::{JsNodeId, or_null, throw_tree_error};
use crate::node::handle::{ELEMENT, HTML, HandleParts, handle_result, prototype_of, receiver_of};

/// The element natives that allocate an element, read and write its attributes and write its
/// style props.
pub(crate) fn install_tree(n: &Natives<'_, '_>) -> JsResult<()> {
    n.set("createElement", super::names::create_element)?;
    n.set("createElementNS", super::names::create_element_ns)?;
    n.set("attributeKey", super::names::attribute_key)?;
    n.set("setAttribute", super::attributes::set_attribute)?;
    n.set("getAttribute", super::attributes::get_attribute)?;
    n.set("removeAttribute", super::attributes::remove_attribute)?;
    n.set("attributeNames", super::attributes::attribute_names)?;
    n.set("setStyle", super::style_props::set_style)?;
    n.set("removeStyle", super::style_props::remove_style)
}

/// Creates the element `local_name` names, lowered in ASCII, and gives its handle as `nodeHandle`
/// does. A name that is no valid element local name throws `InvalidCharacterError`.
fn create_element<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, String) -> JsResult<Value<'js>> {
    move |ctx, local_name| {
        if !is_element_local_name(&local_name) {
            return Err(Exception::throw_dom(
                &ctx,
                "InvalidCharacterError",
                "the element name is not valid. pass a name such as div",
            ));
        }
        let tag = local_name.to_ascii_lowercase();
        let parts = HandleParts::created(NodeKind::Element, Some(HTML), &tag);
        let proto = prototype_of(&ctx, &parts)?;
        let id = host
            .document
            .with_mut(|document, tag: String| document.create_node(tag), tag)
            .map_err(|err| throw_tree_error(&ctx, err))?;
        handle_result(&ctx, &host, proto, &parts, id, Some(id))
    }
}

/// Creates the element `qualified_name` names in `namespace` and gives its handle as `nodeHandle`
/// does. The name keeps the case it has. An empty `namespace` reads as none. A bad name throws
/// `InvalidCharacterError` and a prefix the namespace does not allow throws `NamespaceError`.
fn create_element_ns<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, Option<String>, String) -> JsResult<Value<'js>> {
    move |ctx, namespace, qualified_name| {
        let namespace = namespace.filter(|text| !text.is_empty());
        let (prefix, local_name) = validate_and_extract(namespace.as_deref(), &qualified_name)
            .map_err(|err| throw_name_error(&ctx, err))?;
        let parts = HandleParts::created(NodeKind::Element, namespace.as_deref(), local_name);
        let proto = prototype_of(&ctx, &parts)?;
        let id = host
            .document
            .with_mut(
                |document, (namespace, prefix, local_name): (Option<String>, Option<String>, String)| {
                    document.create_element_ns(
                        namespace.as_deref(),
                        prefix.as_deref(),
                        &local_name,
                    )
                },
                (
                    namespace.clone(),
                    prefix.map(str::to_owned),
                    local_name.to_owned(),
                ),
            )
            .map_err(|err| throw_tree_error(&ctx, err))?;
        handle_result(&ctx, &host, proto, &parts, id, Some(id))
    }
}

/// The key an attribute called `name` has on the node `node_id`.
fn attribute_key<'js>(host: Rc<Host>) -> impl Fn(Ctx<'js>, JsNodeId, String) -> JsResult<String> {
    move |ctx, JsNodeId(node_id), name| folded_key(&ctx, &host, node_id, &name)
}

fn throw_name_error(ctx: &Ctx<'_>, err: NameError) -> rquickjs::Error {
    let (name, message) = match err {
        NameError::InvalidCharacter => (
            "InvalidCharacterError",
            "the element name is not valid. pass a name such as div or svg:g",
        ),
        NameError::Namespace => (
            "NamespaceError",
            "the prefix does not fit the namespace. pass the namespace the prefix belongs to",
        ),
    };
    Exception::throw_dom(ctx, name, message)
}

/// Defines the name getters `tagName`, `localName`, `namespaceURI` and `prefix` on `proto`.
pub(super) fn install_names<'js>(
    ctx: &Ctx<'js>,
    proto: &rquickjs::Object<'js>,
    host: &Rc<Host>,
) -> JsResult<()> {
    define_name(ctx, proto, host, "tagName", |node| {
        Some(node.map_or_else(String::new, |node| node.tag_name().into_owned()))
    })?;
    define_name(ctx, proto, host, "localName", |node| {
        Some(node.map_or_else(String::new, |node| node.local_name().to_owned()))
    })?;
    define_name(ctx, proto, host, "namespaceURI", |node| {
        node.and_then(|node| node.namespace_uri())
            .map(str::to_owned)
    })?;
    define_name(ctx, proto, host, "prefix", |node| {
        node.and_then(|node| node.prefix()).map(str::to_owned)
    })?;
    Ok(())
}

/// One name of an element, `None` for a name that reads `null`.
type NameRead = fn(Option<&VirtualNode>) -> Option<String>;

/// Defines the getter `key`, which reads `read` over the node of the receiver, `None` when the
/// host has freed it. A `None` from `read` gives `null`.
fn define_name<'js>(
    ctx: &Ctx<'js>,
    proto: &rquickjs::Object<'js>,
    host: &Rc<Host>,
    key: &str,
    read: NameRead,
) -> JsResult<()> {
    let host = Rc::clone(host);
    define_this_getter(ctx, proto, key, move |ctx, this: Value<'js>| {
        let (node, _, _) = receiver_of(ctx, &this, &ELEMENT)?;
        let name = host.document.with(
            |document, (node, read): (_, NameRead)| read(document.tree().get(node)),
            (node, read),
        );
        or_null(ctx, name)
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use serde_json::json;

    use rquickjs::Function;

    use super::{create_element, create_element_ns};
    use crate::test_support::{HTML, MATHML, SVG, engine_with_bindings, error_name, member_json};
    use crate::tests::{NO_PROTOTYPE, bare_engine, result_past_index_setters, thrown_and_made};

    const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

    fn local_name(host: &crate::Host, id: u32) -> String {
        host.document.with(
            |document, id| document.tree().get(id).unwrap().local_name().to_owned(),
            id,
        )
    }

    #[rstest]
    #[case::upper("DIV", "div")]
    #[case::colon_first(":a", ":a")]
    #[case::underscore_first("_a", "_a")]
    #[case::colon_inside("a:b", "a:b")]
    #[case::non_ascii_stays("\u{c9}", "\u{c9}")]
    #[case::underscore_then_name_characters("_a-1.b", "_a-1.b")]
    #[case::underscore_then_a_non_xml_character("_\u{d7}", "_\u{d7}")]
    fn create_element_returns_an_html_element_handle_with_the_lowered_tag(
        #[case] name: &str,
        #[case] tag: &str,
    ) {
        let (engine, host) = engine_with_bindings();

        engine
            .eval::<()>(&format!(
                "globalThis.e = __inca_native__.createElement('{name}')[0];"
            ))
            .unwrap();
        let id: u32 = engine.eval("e.__node_id").unwrap();
        let html: bool = engine
            .eval("Object.getPrototypeOf(e) === __inca_native__.interfacePrototypes().HTMLElement")
            .unwrap();

        assert_eq!(local_name(&host, id), tag);
        assert!(html);
    }

    #[rstest]
    #[case::empty("")]
    #[case::hash("#document")]
    #[case::space("a b")]
    #[case::greater_than("a>")]
    #[case::slash("a/")]
    #[case::nul("a\\u0000")]
    #[case::colon_first_then_a_space(":a b")]
    fn an_invalid_name_throws_invalid_character_error_and_makes_no_node(#[case] name: &str) {
        let (engine, host) = engine_with_bindings();

        let (thrown, made) = thrown_and_made(
            &engine,
            &host,
            &format!("__inca_native__.createElement('{name}')"),
        );

        assert!(thrown.starts_with("InvalidCharacterError: "), "{thrown}");
        assert_eq!(made, 0);
    }

    #[rstest]
    #[case::case_given(
        &format!("'{SVG}', 's:Foo'"),
        format!(r#"["s:Foo","Foo","{SVG}","s"]"#)
    )]
    #[case::xml_prefix(
        &format!("'{XML_NS}', 'xml:a'"),
        format!(r#"["xml:a","a","{XML_NS}","xml"]"#)
    )]
    #[case::text_after_the_first_colon("'urn:x', 'a:b:c'", r#"["a:b:c","b:c","urn:x","a"]"#.to_owned())]
    #[case::undefined_namespace("undefined, 'a'", r#"["a","a",null,null]"#.to_owned())]
    #[case::null_namespace("null, 'a'", r#"["a","a",null,null]"#.to_owned())]
    #[case::empty_namespace("'', 'a'", r#"["a","a",null,null]"#.to_owned())]
    fn create_element_ns_returns_a_handle_with_the_name_parts(
        #[case] args: &str,
        #[case] expected: String,
    ) {
        assert_eq!(names_of(&format!("n.createElementNS({args})[0]")), expected);
    }

    #[test]
    fn create_element_ns_creates_the_node_of_its_handle() {
        let (engine, host) = engine_with_bindings();

        let id: u32 = engine
            .eval("__inca_native__.createElementNS(null, 'a')[0].__node_id")
            .unwrap();

        assert_eq!(local_name(&host, id), "a");
    }

    #[rstest]
    #[case::bad_name("'urn:x'", "a:1", "InvalidCharacterError")]
    #[case::prefix_without_namespace("null", "p:q", "NamespaceError")]
    #[case::prefix_with_empty_namespace("''", "p:q", "NamespaceError")]
    fn create_element_ns_throws_the_error_of_the_name_check_and_makes_no_node(
        #[case] namespace: &str,
        #[case] name: &str,
        #[case] error: &str,
    ) {
        let (engine, host) = engine_with_bindings();

        let (thrown, made) = thrown_and_made(
            &engine,
            &host,
            &format!("__inca_native__.createElementNS({namespace}, '{name}')"),
        );

        assert!(thrown.starts_with(&format!("{error}: ")), "{thrown}");
        assert_eq!(made, 0);
    }

    #[test]
    fn create_element_keeps_a_colon_name_whole() {
        assert_eq!(
            names_of("n.createElement('A:1')[0]"),
            format!(r#"["A:1","a:1","{HTML}",null]"#)
        );
    }

    #[test]
    fn attribute_key_follows_the_namespace_of_the_node() {
        let (engine, _host) = engine_with_bindings();

        let given: String = engine
            .eval(&format!(
                "__inca_native__.attributeKey(__inca_native__.createElementNS('{HTML}', 'e')[0].__node_id, 'viewBox')"
            ))
            .unwrap();

        assert_eq!(given, "viewbox");
    }

    #[test]
    fn attribute_key_of_a_freed_id_throws() {
        let (engine, _host) = engine_with_bindings();

        assert_eq!(
            error_name(&engine, "__inca_native__.attributeKey(987654, 'a')"),
            "TypeError"
        );
    }

    /// `[tagName, localName, namespaceURI, prefix]` of the handle `handle`.
    fn names_of(handle: &str) -> String {
        let (engine, _host) = engine_with_bindings();
        engine
            .eval(&format!(
                r"
                const n = __inca_native__;
                const el = {handle};
                JSON.stringify([el.tagName, el.localName, el.namespaceURI, el.prefix]);
                "
            ))
            .unwrap()
    }

    #[rstest]
    #[case::html("n.createNode('div')[0]", format!(r#"["DIV","div","{HTML}",null]"#))]
    #[case::svg(
        &format!("n.createElementNS('{SVG}', 'foreignObject')[0]"),
        format!(r#"["foreignObject","foreignObject","{SVG}",null]"#)
    )]
    #[case::mathml(
        &format!("n.createElementNS('{MATHML}', 'mi')[0]"),
        format!(r#"["mi","mi","{MATHML}",null]"#)
    )]
    #[case::html_ascii_upper_case(
        "n.createNode('straße')[0]",
        format!(r#"["STRAßE","straße","{HTML}",null]"#)
    )]
    fn the_name_members_read_the_name_of_the_element(#[case] make: &str, #[case] expected: String) {
        assert_eq!(names_of(make), expected);
    }

    #[rstest]
    #[case::tag_name("e.tagName", json!(""))]
    #[case::local_name("e.localName", json!(""))]
    #[case::namespace_uri("e.namespaceURI", json!(null))]
    #[case::prefix("e.prefix", json!(null))]
    fn a_name_member_of_a_freed_element_reads_the_default(
        #[case] read: &str,
        #[case] expected: serde_json::Value,
    ) {
        let (got, _host) = member_json(&format!(
            r"
            const e = mk('div');
            free(e);
            return {read};
            "
        ));

        assert_eq!(got, expected);
    }

    #[test]
    fn create_element_without_a_stored_prototype_throws_and_makes_no_node() {
        let (engine, host) = bare_engine(|ctx, host| Function::new(ctx, create_element(host)));

        let (thrown, made) = thrown_and_made(&engine, &host, "native('div')");

        assert!(
            thrown.starts_with(&format!("TypeError: {NO_PROTOTYPE}")),
            "{thrown}"
        );
        assert_eq!(made, 0);
    }

    #[test]
    fn create_element_ns_without_a_stored_prototype_throws_and_makes_no_node() {
        let (engine, host) = bare_engine(|ctx, host| Function::new(ctx, create_element_ns(host)));

        let (thrown, made) = thrown_and_made(&engine, &host, "native(null, 'a')");

        assert!(
            thrown.starts_with(&format!("TypeError: {NO_PROTOTYPE}")),
            "{thrown}"
        );
        assert_eq!(made, 0);
    }

    #[rstest]
    #[case::create_element("n.createElement('INPUT')", json!([0, "INPUT", "own", null]))]
    #[case::create_element_ns(
        &format!("n.createElementNS('{HTML}', 'template')"),
        json!([0, "TEMPLATE", "own", "template"])
    )]
    fn a_create_native_defines_its_result_past_an_index_setter(
        #[case] call: &str,
        #[case] expected: serde_json::Value,
    ) {
        assert_eq!(result_past_index_setters("", call, "next"), expected);
    }
}
