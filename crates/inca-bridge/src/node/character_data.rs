// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `CharacterData` and `Text` interfaces: the natives that write and split the data of a node,
//! and the members of `CharacterData` and `Text`. A freed node reads `""` and ignores a write.

use std::rc::Rc;

use rquickjs::convert::Coerced;
use rquickjs::{Ctx, FromJs, Result as JsResult, Value};

use inca_jsenv::class::{require, text, text_or_empty};
use inca_jsenv::required_prototype;
use inca_node::{NodeId, NodeKind};

use crate::bindings::Host;
use crate::bindings::convert::{JsNodeId, saturated, throw_tree_error, unsigned};
use crate::bindings::members::{Shared, accessor, getter, method};
use crate::node::handle::{CHARACTER_DATA, HandleParts, TEXT, handle_result, prototype_of};
use inca_document::DocumentState;

/// Replaces the data of the text node or comment `id`. A node that holds no data throws a
/// `TypeError`.
pub(super) fn set_character_data<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, String) -> JsResult<()> {
    move |ctx, JsNodeId(node_id), data| {
        host.document
            .with_mut(
                |document, (node_id, data)| document.set_data(node_id, data),
                (node_id, data),
            )
            .map_err(|err| throw_tree_error(&ctx, err))
    }
}

/// Cuts the data of the text node `id` at `offset` and gives the handle of the new text node that
/// holds the tail, as `nodeHandle` gives it.
pub(super) fn split_text<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsNodeId, Coerced<i32>) -> JsResult<Value<'js>> {
    move |ctx, JsNodeId(node_id), offset| {
        let parts = HandleParts::created(NodeKind::Text, None, "#text");
        let proto = prototype_of(&ctx, &parts)?;
        let (tail, top) = host
            .document
            .with_mut(
                |document, (node_id, offset)| {
                    let tail = document.split_text(node_id, offset)?;
                    Ok((tail, document.tree().top_of(tail)))
                },
                (node_id, unsigned(offset)),
            )
            .map_err(|err| throw_tree_error(&ctx, err))?;
        handle_result(&ctx, &host, proto, &parts, tail, top)
    }
}

/// The data of the node `id`, `""` for a freed node.
pub(super) fn data_of(host: &Shared, id: NodeId) -> String {
    host.document.with(
        |document, id| document.tree().text_content(id).unwrap_or_default(),
        id,
    )
}

/// The length of the data of the node `id` in UTF-16 code units.
fn data_len(host: &Shared, id: NodeId) -> u32 {
    saturated(data_of(host, id).encode_utf16().count())
}

/// Whether the host has the node `id`.
pub(super) fn has(host: &DocumentState, id: NodeId) -> bool {
    host.tree().get(id).is_some()
}

/// Writes the data of the node `id`; a freed node ignores it.
pub(super) fn write_data(ctx: &Ctx<'_>, host: &Shared, id: NodeId, data: String) -> JsResult<()> {
    host.document
        .with_mut(
            |document, (id, data)| {
                if !has(document, id) {
                    return Ok(());
                }
                document.set_data(id, data)
            },
            (id, data),
        )
        .map_err(|err| throw_tree_error(ctx, err))
}

/// Replaces `count` units of the data from `offset` with `data`; a freed node ignores the call.
fn replace(
    ctx: &Ctx<'_>,
    host: &Shared,
    id: NodeId,
    (offset, count): (u32, u32),
    data: &str,
) -> JsResult<()> {
    host.document
        .with_mut(
            |document, (id, offset, count, data): (_, _, _, String)| {
                if !has(document, id) {
                    return Ok(());
                }
                document.replace_data(id, offset, count, &data)
            },
            (id, offset, count, data.to_owned()),
        )
        .map_err(|err| throw_tree_error(ctx, err))
}

/// The argument at `index` as an unsigned 32-bit integer.
fn unsigned_at<'js>(ctx: &Ctx<'js>, args: &[Value<'js>], index: usize) -> JsResult<u32> {
    let value = args
        .get(index)
        .cloned()
        .unwrap_or_else(|| Value::new_undefined(ctx.clone()));
    Ok(unsigned(Coerced::<i32>::from_js(ctx, value)?))
}

/// The text of the argument at `index`.
fn text_at<'js>(ctx: &Ctx<'js>, args: &[Value<'js>], index: usize) -> JsResult<String> {
    text(ctx, &args[index])
}

/// Defines the members of `CharacterData` and `Text`.
pub(super) fn install_character_data(ctx: &Ctx<'_>, host: &Rc<Host>) -> JsResult<()> {
    let proto = required_prototype(ctx, "CharacterData")?;
    accessor(
        ctx,
        &proto,
        host,
        "data",
        &CHARACTER_DATA,
        |_, host, id, _| Ok(data_of(host, id)),
        |ctx, host, id, _, value| {
            let data = text_or_empty(ctx, &value)?;
            write_data(ctx, host, id, data)
        },
    )?;
    getter(
        ctx,
        &proto,
        host,
        "length",
        &CHARACTER_DATA,
        |_, host, id, _| Ok(data_len(host, id)),
    )?;
    method(
        ctx,
        &proto,
        host,
        "substringData",
        2,
        &CHARACTER_DATA,
        |ctx, host, id, _, args| {
            require(ctx, "substringData", args, 2)?;
            let (offset, count) = (unsigned_at(ctx, args, 0)?, unsigned_at(ctx, args, 1)?);
            host.document
                .with(
                    |document, (id, offset, count)| {
                        if !has(document, id) {
                            return Ok(String::new());
                        }
                        document.tree().substring_data(id, offset, count)
                    },
                    (id, offset, count),
                )
                .map_err(|err| throw_tree_error(ctx, err))
        },
    )?;
    install_edits(ctx, &proto, host)
}

/// Defines the members of `CharacterData` that change the data.
fn install_edits<'js>(
    ctx: &Ctx<'js>,
    proto: &rquickjs::Object<'js>,
    host: &Rc<Host>,
) -> JsResult<()> {
    method(
        ctx,
        proto,
        host,
        "appendData",
        1,
        &CHARACTER_DATA,
        |ctx, host, id, _, args| {
            require(ctx, "appendData", args, 1)?;
            let data = text_at(ctx, args, 0)?;
            replace(ctx, host, id, (data_len(host, id), 0), &data)
        },
    )?;
    method(
        ctx,
        proto,
        host,
        "insertData",
        2,
        &CHARACTER_DATA,
        |ctx, host, id, _, args| {
            require(ctx, "insertData", args, 2)?;
            let offset = unsigned_at(ctx, args, 0)?;
            let data = text_at(ctx, args, 1)?;
            replace(ctx, host, id, (offset, 0), &data)
        },
    )?;
    method(
        ctx,
        proto,
        host,
        "deleteData",
        2,
        &CHARACTER_DATA,
        |ctx, host, id, _, args| {
            require(ctx, "deleteData", args, 2)?;
            let range = (unsigned_at(ctx, args, 0)?, unsigned_at(ctx, args, 1)?);
            replace(ctx, host, id, range, "")
        },
    )?;
    method(
        ctx,
        proto,
        host,
        "replaceData",
        3,
        &CHARACTER_DATA,
        |ctx, host, id, _, args| {
            require(ctx, "replaceData", args, 3)?;
            let range = (unsigned_at(ctx, args, 0)?, unsigned_at(ctx, args, 1)?);
            let data = text_at(ctx, args, 2)?;
            replace(ctx, host, id, range, &data)
        },
    )?;
    Ok(())
}

/// Defines `wholeText` of `Text`.
pub(super) fn install_text(ctx: &Ctx<'_>, host: &Rc<Host>) -> JsResult<()> {
    let proto = required_prototype(ctx, "Text")?;
    getter(ctx, &proto, host, "wholeText", &TEXT, |_, host, id, _| {
        Ok(host.document.with(
            |document, id| document.tree().whole_text(id).unwrap_or_default(),
            id,
        ))
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;
    use serde_json::json;

    use rquickjs::Function;

    use super::split_text;
    use crate::test_support::{
        engine_with_bindings, error_name, json_of, member_error, member_json,
    };
    use crate::tests::{NO_PROTOTYPE, bare_engine, result_past_index_setters, thrown_and_made};

    #[test]
    fn a_split_offset_beyond_the_data_throws_index_size_error_and_makes_no_node() {
        let (engine, host) = engine_with_bindings();
        engine
            .eval::<()>("globalThis.t = __inca_native__.createNode('#text', 'abc')[0].__node_id;")
            .unwrap();

        let (thrown, made) = thrown_and_made(&engine, &host, "__inca_native__.splitText(t, 9)");

        assert!(thrown.starts_with("IndexSizeError: "), "{thrown}");
        assert_eq!(made, 0);
    }

    #[rstest]
    #[case::text_content("n.textContent(parent)", "abcd")]
    #[case::split_text("n.textContent(n.splitText(t, 3)[0].__node_id)", "d")]
    fn a_text_native_reads_or_edits_the_data(#[case] call: &str, #[case] want: &str) {
        let (engine, _host) = engine_with_bindings();

        let got: String = engine
            .eval(&format!(
                r"
                const n = __inca_native__;
                const parent = n.createNode('div')[0].__node_id;
                const t = n.createNode('#text')[0].__node_id;
                n.setCharacterData(t, 'abcd');
                n.appendChild(parent, t);
                {call};
                "
            ))
            .unwrap();

        assert_eq!(got, want);
    }

    #[rstest]
    #[case::text("#text")]
    #[case::comment("#comment")]
    fn set_character_data_writes_the_data(#[case] tag: &str) {
        let (engine, _host) = engine_with_bindings();

        let read: String = engine
            .eval(&format!(
                r"
                const n = __inca_native__;
                const node = n.createNode('{tag}')[0].__node_id;
                n.setCharacterData(node, 'note');
                n.textContent(node);
                "
            ))
            .unwrap();

        assert_eq!(read, "note");
    }

    #[test]
    fn set_character_data_throws_type_error_for_an_element() {
        let (engine, _host) = engine_with_bindings();

        let name = error_name(
            &engine,
            "__inca_native__.setCharacterData(__inca_native__.createNode('div')[0].__node_id, 'x')",
        );

        assert_eq!(name, "TypeError");
    }

    #[test]
    fn set_character_data_keeps_the_data_when_it_is_given_a_non_string() {
        let (engine, _host) = engine_with_bindings();

        let got: String = engine
            .eval(
                r"
                const n = __inca_native__;
                const node = n.createNode('#text')[0].__node_id;
                n.setCharacterData(node, 'a');
                let name = '';
                try {
                    n.setCharacterData(node, 1);
                } catch (error) {
                    name = error.name;
                }
                [name, n.textContent(node)].join(',');
                ",
            )
            .unwrap();

        assert_eq!(got, "TypeError,a");
    }

    #[test]
    fn split_text_throws_type_error_for_a_comment_and_makes_no_node() {
        let (engine, host) = engine_with_bindings();
        engine
            .eval::<()>("globalThis.c = __inca_native__.createNode('#comment')[0].__node_id;")
            .unwrap();

        let (thrown, made) = thrown_and_made(&engine, &host, "__inca_native__.splitText(c, 0)");

        assert!(thrown.starts_with("TypeError: "), "{thrown}");
        assert_eq!(made, 0);
    }

    #[test]
    fn split_text_puts_the_new_node_after_the_old_one() {
        let (engine, _host) = engine_with_bindings();

        let after: bool = engine
            .eval(
                r"
                const n = __inca_native__;
                const parent = n.createNode('div')[0].__node_id;
                const t = n.createNode('#text')[0].__node_id;
                n.setCharacterData(t, 'abcd');
                n.appendChild(parent, t);
                const tail = n.splitText(t, 2)[0].__node_id;
                n.linkedNode(t, 'next') === tail;
                ",
            )
            .unwrap();

        assert!(after);
    }

    #[rstest]
    #[case::data("t.data = 'x'")]
    #[case::node_value("t.nodeValue = 'y'")]
    #[case::append_data("t.appendData('z')")]
    #[case::delete_data("t.deleteData(0, 1)")]
    fn a_write_to_a_freed_text_node_is_ignored(#[case] write: &str) {
        let (got, _host) = member_json(&format!(
            r"
            const t = txt('ab');
            free(t);
            {write};
            return t.data;
            "
        ));

        assert_eq!(got, json!(""));
    }

    #[rstest]
    #[case::null("null", json!(""))]
    #[case::undefined("undefined", json!("undefined"))]
    fn a_data_write_reads_back_as_the_text_of_the_value(
        #[case] value: &str,
        #[case] expected: serde_json::Value,
    ) {
        let (got, _host) = member_json(&format!(
            r"
            const t = txt('a');
            t.data = {value};
            return t.data;
            "
        ));

        assert_eq!(got, expected);
    }

    #[rstest]
    #[case::append("t.appendData('X')", json!("abcdX"))]
    #[case::insert("t.insertData(1, 'X')", json!("aXbcd"))]
    #[case::delete("t.deleteData(1, 2)", json!("ad"))]
    #[case::replace("t.replaceData(1, 2, 'XY')", json!("aXYd"))]
    fn the_character_data_methods_edit_the_data(
        #[case] edit: &str,
        #[case] expected: serde_json::Value,
    ) {
        let (got, _host) = member_json(&format!(
            r"
            const t = txt('abcd');
            {edit};
            return t.data;
            "
        ));

        assert_eq!(got, expected);
    }

    #[rstest]
    #[case::substring("t.substringData(1, 2)", json!("bc"))]
    #[case::offset_as_unsigned("t.substringData(2 ** 32 + 1, 1)", json!("b"))]
    fn the_character_data_reads_follow_the_data(
        #[case] read: &str,
        #[case] expected: serde_json::Value,
    ) {
        let (got, _host) = member_json(&format!(
            r"
            const t = txt('abcd');
            return {read};
            "
        ));

        assert_eq!(got, expected);
    }

    #[test]
    fn the_length_counts_utf16_units() {
        let (got, _host) = member_json(
            r"
            const t = txt('a\u{1F600}');
            return t.length;
            ",
        );

        assert_eq!(got, json!(3));
    }

    #[test]
    fn the_whole_text_joins_the_adjacent_text_nodes() {
        let (got, _host) = member_json(
            r"
            const a = txt('ab');
            txt('cd');
            return a.wholeText;
            ",
        );

        assert_eq!(got, json!("abcd"));
    }

    #[rstest]
    #[case::substring("t.substringData(9, 0)")]
    #[case::replace("t.replaceData(9, 0, '')")]
    fn an_offset_beyond_the_data_throws_index_size_error(#[case] call: &str) {
        assert_eq!(
            member_error(&format!(
                r"
                const t = txt('abc');
                {call};
                "
            )),
            "IndexSizeError"
        );
    }

    #[test]
    fn a_missing_argument_throws_the_host_message() {
        let (got, _host) = member_json(
            r"
            try {
                txt('a').insertData(0);
            } catch (e) {
                return e.message;
            }
            ",
        );

        assert_eq!(
            got,
            json!("too few arguments for insertData. pass at least 2")
        );
    }

    #[rstest]
    #[case::under_a_connected_parent(
        "const parent = n.bodyElement(n.documentNodeId()); n.appendChild(parent, t);",
        "null"
    )]
    #[case::under_a_detached_parent(
        "const parent = n.createNode('div')[0].__node_id; n.appendChild(parent, t);",
        "parent"
    )]
    #[case::without_a_parent("const parent = -1;", "tail")]
    fn split_text_returns_a_text_handle_of_the_tail_with_the_top_of_its_tree(
        #[case] setup: &str,
        #[case] expected: &str,
    ) {
        let (engine, _host) = engine_with_bindings();

        let got = json_of(
            &engine,
            &format!(
                r"
                (() => {{
                    const n = __inca_native__;
                    const t = n.createNode('#text', 'abcd')[0].__node_id;
                    {setup}
                    const [tail, top, special] = n.splitText(t, 2);
                    const text = Object.getPrototypeOf(tail) === n.interfacePrototypes().Text;
                    const name = top === null ? 'null' : top === tail.__node_id ? 'tail' : top === parent ? 'parent' : 'other';
                    return [text, name, special];
                }})()
                "
            ),
        );

        assert_eq!(got, json!([true, expected, null]));
    }

    #[test]
    fn split_text_without_a_stored_prototype_throws_and_changes_nothing() {
        let (engine, host) = bare_engine(|ctx, host| Function::new(ctx, split_text(host)));
        let parent = host.create("div");
        let text = host.create("#text");
        host.document.with_mut(
            |document, text| document.set_data(text, "abcd").unwrap(),
            text,
        );
        host.append(parent, text);

        let (thrown, made) = thrown_and_made(&engine, &host, &format!("native({text}, 2)"));

        assert!(
            thrown.starts_with(&format!("TypeError: {NO_PROTOTYPE}")),
            "{thrown}"
        );
        assert_eq!(made, 0);
        host.document.with(
            |document, (parent, text)| {
                assert_eq!(document.tree().text_content(text).unwrap(), "abcd");
                assert_eq!(document.tree().get(parent).unwrap().children(), [text]);
            },
            (parent, text),
        );
    }

    #[test]
    fn split_text_defines_its_result_past_an_index_setter() {
        assert_eq!(
            result_past_index_setters(
                r"
                const t = n.createNode('#text', 'abcd')[0].__node_id;
                n.appendChild(n.createNode('div')[0].__node_id, t);
                ",
                "n.splitText(t, 2)",
                "next"
            ),
            json!([0, "#text", "other", null])
        );
    }
}
