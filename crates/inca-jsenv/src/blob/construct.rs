// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The definition of `Blob`: its constructor, the getters `size` and `type` and `slice`.

use rquickjs::convert::Coerced;
use rquickjs::function::{IntoJsFunc, ParamRequirement, Params};
use rquickjs::{Class, Ctx, Exception, FromJs, Object, Result as JsResult, Value};

use super::data::{BlobData, BlobInstance, normalized_type};
use super::read;
use crate::buffer_source::{Source, bytes_of, is_buffer_source, source_of, store};
use crate::class::{
    Method, define_class, define_global, define_this_getter, define_this_method, given, iterate,
    method_of, needs_new, new_target_prototype, options_of, receiver, text,
};
use crate::encoding::encode;
use crate::quickjs::string_wtf8;
use crate::vault::{required_prototype, store_prototype};

const NOT_A_SEQUENCE: &str = "the blob parts are not a sequence. pass an array or another iterable";

/// One item of `blobParts`, kept for the length of the constructor call.
enum Part<'js> {
    /// A string in WTF-8.
    Text(Vec<u8>),
    Blob(BlobData),
    Buffer(Source<'js>),
}

/// Defines the global `Blob` and keeps its prototype in the vault.
///
/// # Errors
///
/// Returns an error if the realm has no vault or a property cannot be defined.
pub(super) fn define_blob(ctx: &Ctx<'_>) -> JsResult<()> {
    let proto = Object::new(ctx.clone())?;
    store_prototype(ctx, "Blob", &proto)?;
    let class = define_class(ctx, &proto, "Blob", 0, Construct)?;
    define_this_getter(ctx, &proto, "size", |ctx, this| {
        Ok(receiver::<BlobInstance>(ctx, &this)?.borrow().0.len())
    })?;
    define_this_getter(ctx, &proto, "type", |ctx, this| {
        Ok(receiver::<BlobInstance>(ctx, &this)?
            .borrow()
            .0
            .content_type()
            .to_owned())
    })?;
    define_this_method(ctx, &proto, "slice", 0, |ctx, this, args| {
        let data = receiver::<BlobInstance>(ctx, &this)?.borrow().0.clone();
        let start = given(args, 0).map_or(Ok(0), clamp_long_long)?;
        let end = given(args, 1).map_or(Ok(i64::MAX), clamp_long_long)?;
        let kind = given(args, 2).map_or(Ok(String::new()), kind_of)?;
        Ok(Class::instance_proto(
            BlobInstance(data.slice(start, end, &kind)),
            required_prototype(ctx, "Blob")?,
        )?
        .into_value())
    })?;
    read::define(ctx, &proto)?;
    define_global(ctx, "Blob", class)
}

/// `value` as a `[Clamp] long long`: `NaN` is 0, the rest is clamped to the range and rounded
/// half to even.
fn clamp_long_long(value: &Value<'_>) -> JsResult<i64> {
    let number = Coerced::<f64>::from_js(value.ctx(), value.clone())?.0;
    // The cast saturates at the range of `i64` and maps `NaN` to 0.
    #[allow(clippy::cast_possible_truncation)]
    Ok(number.round_ties_even() as i64)
}

/// The body of the constructor.
struct Construct;

impl<'js> IntoJsFunc<'js, ()> for Construct {
    fn param_requirements() -> ParamRequirement {
        ParamRequirement::any()
    }

    fn call<'a>(&self, params: Params<'a, 'js>) -> JsResult<Value<'js>> {
        let ctx = params.ctx();
        if !params.is_constructor() {
            return Err(needs_new(ctx, "Blob"));
        }
        let store = store(ctx)?;
        let parts = parts_of(ctx, &store, params.arg(0))?;
        let options = options_of(ctx, params.arg(1))?;
        let native = native_endings(ctx, options.as_ref())?;
        let kind = type_of(options.as_ref())?;
        let mut bytes = Vec::new();
        for part in &parts {
            match part {
                Part::Text(wtf8) => push_text(&mut bytes, &encode(wtf8), native),
                Part::Blob(data) => bytes.extend_from_slice(data.bytes()),
                Part::Buffer(source) => bytes.extend(bytes_of(&store, source)?),
            }
        }
        let proto = new_target_prototype(&params, required_prototype(ctx, "Blob")?)?;
        Ok(Class::instance_proto(BlobInstance(BlobData::new(bytes, &kind)), proto)?.into_value())
    }
}

/// The items of `blobParts`, each converted as a `BlobPart`. The iterator is not closed when an
/// item fails.
fn parts_of<'js>(
    ctx: &Ctx<'js>,
    store: &Object<'js>,
    blob_parts: Option<Value<'js>>,
) -> JsResult<Vec<Part<'js>>> {
    let mut parts = Vec::new();
    let Some(sequence) = blob_parts.filter(|value| !value.is_undefined()) else {
        return Ok(parts);
    };
    let wrong = || Exception::throw_type(ctx, NOT_A_SEQUENCE);
    let object = sequence.as_object().ok_or_else(wrong)?;
    let Method::Function(method) = method_of(object)? else {
        return Err(wrong());
    };
    iterate(ctx, &sequence, &method, false, |item| {
        parts.push(part_of(ctx, store, item)?);
        Ok(())
    })?;
    Ok(parts)
}

/// `item` as a part: a `Blob`, else a buffer source, else its string.
fn part_of<'js>(ctx: &Ctx<'js>, store: &Object<'js>, item: Value<'js>) -> JsResult<Part<'js>> {
    if let Ok(blob) = Class::<BlobInstance>::from_value(&item) {
        return Ok(Part::Blob(blob.borrow().0.clone()));
    }
    if is_buffer_source(store, &item)? {
        let pass = "an ArrayBuffer or a view of one";
        return Ok(Part::Buffer(source_of(
            ctx,
            store,
            Some(item),
            "part",
            pass,
            false,
        )?));
    }
    Ok(Part::Text(string_wtf8(&item)?))
}

/// Whether the member `endings` of `options` is `"native"`.
fn native_endings<'js>(ctx: &Ctx<'js>, options: Option<&Object<'js>>) -> JsResult<bool> {
    let Some(value) = member(options, "endings")? else {
        return Ok(false);
    };
    match text(ctx, &value)?.as_str() {
        "transparent" => Ok(false),
        "native" => Ok(true),
        other => Err(Exception::throw_type(
            ctx,
            &format!(
                "the endings value \"{other}\" is not known. use \"transparent\" or \"native\""
            ),
        )),
    }
}

/// The member `type` of `options` as a `Blob` stores it.
fn type_of(options: Option<&Object<'_>>) -> JsResult<String> {
    member(options, "type")?.map_or(Ok(String::new()), |kind| kind_of(&kind))
}

/// `kind` converted with `ToString` and stored as a `Blob` type. A lone surrogate is a character
/// outside U+0020..U+007E, so it empties the type.
fn kind_of(kind: &Value<'_>) -> JsResult<String> {
    let bytes = string_wtf8(kind)?;
    Ok(normalized_type(&String::from_utf8_lossy(&bytes)))
}

/// The member `key` of `options`, `None` when it is absent or `undefined`.
fn member<'js>(options: Option<&Object<'js>>, key: &str) -> JsResult<Option<Value<'js>>> {
    let Some(options) = options else {
        return Ok(None);
    };
    Ok(Some(options.get::<_, Value>(key)?).filter(|value| !value.is_undefined()))
}

/// Appends `utf8` to `out`. With `native` each CR, CRLF and LF becomes the native line ending,
/// which is LF.
fn push_text(out: &mut Vec<u8>, utf8: &[u8], native: bool) {
    if !native {
        out.extend_from_slice(utf8);
        return;
    }
    let mut bytes = utf8.iter().copied().peekable();
    while let Some(byte) = bytes.next() {
        if byte == b'\r' {
            bytes.next_if_eq(&b'\n');
            out.push(b'\n');
        } else {
            out.push(byte);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::Engine;
    use crate::tests::{around, run, run_async, thrown};

    /// The bytes of the `Blob` that `blob` evaluates to, as decimal numbers joined by commas.
    fn bytes(blob: &str) -> String {
        run_async(&format!(
            "return Array.from(await ({blob}).bytes()).join();"
        ))
    }

    const NOT_A_BLOB: &str =
        "TypeError: the receiver is not a Blob. call the method on an instance";

    #[test]
    fn a_blob_made_without_arguments_is_empty() {
        assert_eq!(
            run("const b = new Blob(); `${b.size}|${JSON.stringify(b.type)}`"),
            "0|\"\""
        );
    }

    #[rstest]
    #[case::string("new Blob(['ab'])", "97,98")]
    #[case::typed_array("new Blob([new Uint8Array([1, 2])])", "1,2")]
    #[case::array_buffer("new Blob([new Uint8Array([3]).buffer])", "3")]
    #[case::data_view("new Blob([new DataView(new Uint8Array([4, 5]).buffer)])", "4,5")]
    #[case::blob("new Blob([new Blob(['a'])])", "97")]
    #[case::in_order("new Blob(['a', new Uint8Array([1]), new Blob(['b'])])", "97,1,98")]
    fn parts_add_their_bytes_in_order(#[case] blob: &str, #[case] expected: &str) {
        assert_eq!(bytes(blob), expected);
    }

    #[rstest]
    #[case::undefined("new Blob([undefined])", "117,110,100,101,102,105,110,101,100")]
    #[case::prototype_only(
        "new Blob([Object.create(Blob.prototype)])",
        "91,111,98,106,101,99,116,32,66,108,111,98,93"
    )]
    #[case::null("new Blob([null])", "110,117,108,108")]
    #[case::object(
        "new Blob([{}])",
        "91,111,98,106,101,99,116,32,79,98,106,101,99,116,93"
    )]
    #[case::number("new Blob([12])", "49,50")]
    fn a_part_that_is_no_blob_or_buffer_adds_its_string(
        #[case] blob: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(bytes(blob), expected);
    }

    #[test]
    fn a_blob_part_adds_its_bytes_and_ignores_its_type() {
        assert_eq!(
            run(r"
                const b = new Blob([new Blob(['ab'], { type: 'text/x' })]);
                `${b.size}|${JSON.stringify(b.type)}`;
                "),
            "2|\"\""
        );
    }

    #[test]
    fn a_view_part_adds_only_the_bytes_it_covers() {
        assert_eq!(
            bytes("new Blob([new Uint8Array([1, 2, 3, 4]).subarray(1, 3)])"),
            "2,3"
        );
    }

    #[test]
    fn a_detached_buffer_part_adds_nothing() {
        assert_eq!(
            run(r"
                const buffer = new ArrayBuffer(4);
                buffer.transfer();
                String(new Blob([buffer]).size);
                "),
            "0"
        );
    }

    #[rstest]
    #[case::shared("new SharedArrayBuffer(1)", "shared memory")]
    #[case::view_over_shared("new Uint8Array(new SharedArrayBuffer(1))", "shared memory")]
    #[case::resizable("new ArrayBuffer(1, { maxByteLength: 4 })", "resizable memory")]
    fn a_shared_or_resizable_buffer_part_throws(#[case] part: &str, #[case] what: &str) {
        let message = thrown(&format!("new Blob([{part}])"));

        assert!(
            message.starts_with(&format!("TypeError: the part is {what}.")),
            "{message}"
        );
    }

    #[test]
    fn a_symbol_part_throws_the_type_error_of_to_string() {
        assert!(thrown("new Blob([Symbol()])").starts_with("TypeError: "));
    }

    #[test]
    fn a_lone_surrogate_in_a_string_part_becomes_the_replacement_character() {
        assert_eq!(bytes(r"new Blob(['\ud800'])"), "239,191,189");
    }

    #[rstest]
    #[case::null("null")]
    #[case::string("'ab'")]
    #[case::number("1")]
    #[case::plain_object("{}")]
    #[case::not_callable("({ [Symbol.iterator]: 1 })")]
    fn blob_parts_that_are_no_sequence_throw(#[case] parts: &str) {
        assert_eq!(
            thrown(&format!("new Blob({parts})")),
            format!("TypeError: {NOT_A_SEQUENCE}")
        );
    }

    #[rstest]
    #[case::set("new Blob(new Set(['a', 'b']))", "97,98")]
    #[case::generator("new Blob((function* () { yield 'a'; yield 'b'; })())", "97,98")]
    #[case::undefined("new Blob(undefined)", "")]
    fn blob_parts_may_be_any_iterable(#[case] blob: &str, #[case] expected: &str) {
        assert_eq!(bytes(blob), expected);
    }

    #[rstest]
    #[case::next_throws(r"{ next() { throw new RangeError('boom'); } }", "RangeError|0")]
    #[case::item_is_a_symbol(
        r"{ next() { return { done: false, value: Symbol() }; } }",
        "TypeError|0"
    )]
    fn a_failing_iterator_propagates_its_error_and_is_not_closed(
        #[case] iterator: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(
            run(&format!(
                r"
                let closed = 0;
                const parts = {{
                    [Symbol.iterator]() {{
                        const it = {iterator};
                        it.return = () => {{
                            closed += 1;
                            return {{}};
                        }};
                        return it;
                    }},
                }};
                try {{
                    new Blob(parts);
                }} catch (e) {{
                    `${{e.name}}|${{closed}}`;
                }}
                "
            )),
            expected
        );
    }

    #[test]
    fn the_bytes_are_read_after_the_options() {
        assert_eq!(
            bytes(
                r"
                (() => {
                    const buffer = new Uint8Array([1, 2]);
                    const options = {
                        get type() {
                            buffer[0] = 9;
                            return '';
                        },
                    };
                    return new Blob([buffer], options);
                })()
                "
            ),
            "9,2"
        );
    }

    #[rstest]
    #[case::number("1")]
    fn options_that_are_no_object_throw(#[case] options: &str) {
        assert_eq!(
            thrown(&format!("new Blob([], {options})")),
            format!("TypeError: {}", crate::class::NOT_AN_OBJECT)
        );
    }

    #[rstest]
    #[case::null("null")]
    #[case::undefined("undefined")]
    fn null_and_undefined_options_pass(#[case] options: &str) {
        assert_eq!(thrown(&format!("new Blob([], {options})")), "no throw");
    }

    #[rstest]
    #[case::cr("'a\\rb'")]
    #[case::crlf("'a\\r\\nb'")]
    #[case::lf("'a\\nb'")]
    fn native_endings_turn_each_line_ending_of_a_string_into_lf(#[case] part: &str) {
        assert_eq!(
            bytes(&format!("new Blob([{part}], {{ endings: 'native' }})")),
            "97,10,98"
        );
    }

    #[test]
    fn native_endings_leave_a_buffer_part_alone() {
        assert_eq!(
            bytes("new Blob([new Uint8Array([13, 10])], { endings: 'native' })"),
            "13,10"
        );
    }

    #[test]
    fn transparent_endings_keep_the_line_endings() {
        assert_eq!(
            bytes("new Blob(['a\\r\\nb'], { endings: 'transparent' })"),
            "97,13,10,98"
        );
    }

    #[test]
    fn an_endings_value_that_is_not_known_throws_with_the_value() {
        assert_eq!(
            thrown("new Blob([], { endings: 'x' })"),
            concat!(
                "TypeError: the endings value \"x\" is not known. ",
                "use \"transparent\" or \"native\""
            )
        );
    }

    #[rstest]
    #[case::lowered("'Text/HTML'", "text/html")]
    #[case::outside_the_range("'text/\\u00e9'", "")]
    #[case::control("'a\\u0001'", "")]
    #[case::lone_surrogate("'\\ud800'", "")]
    #[case::missing("undefined", "")]
    fn type_is_lowercased_or_empty(#[case] kind: &str, #[case] expected: &str) {
        assert_eq!(
            run(&format!("new Blob([], {{ type: {kind} }}).type")),
            expected
        );
    }

    #[test]
    fn calling_the_constructor_without_new_throws() {
        assert_eq!(
            thrown("Blob()"),
            "TypeError: the Blob constructor needs new. write new Blob(...)"
        );
    }

    #[test]
    fn the_interface_has_length_zero_and_the_string_tag_blob() {
        assert_eq!(
            run("`${Blob.length}|${Object.prototype.toString.call(new Blob())}|${Blob.name}`"),
            "0|[object Blob]|Blob"
        );
    }

    #[test]
    fn a_subclass_instance_keeps_its_own_prototype() {
        assert_eq!(
            run(r"
                class Sub extends Blob {
                    hello() {
                        return 'hi';
                    }
                }
                const s = new Sub(['ab']);
                `${s instanceof Sub}|${s.size}|${s.hello()}`;
                "),
            "true|2|hi"
        );
    }

    #[test]
    fn size_and_type_are_enumerable_configurable_accessors() {
        assert_eq!(
            run(r"
                ['size', 'type'].map((key) => {
                    const d = Object.getOwnPropertyDescriptor(Blob.prototype, key);
                    return [!!d.get, !d.set, d.enumerable, d.configurable].join();
                }).join('|');
                "),
            "true,true,true,true|true,true,true,true"
        );
    }

    #[test]
    fn the_methods_are_writable_enumerable_configurable_data_properties() {
        assert_eq!(
            run(r"
                ['text', 'slice', 'arrayBuffer', 'bytes'].map((key) => {
                    const d = Object.getOwnPropertyDescriptor(Blob.prototype, key);
                    return [d.writable, d.enumerable, d.configurable].join();
                }).join('|');
                "),
            "true,true,true|true,true,true|true,true,true|true,true,true"
        );
    }

    #[rstest]
    #[case::size_of_object("get('size').call({})")]
    #[case::size_of_undefined("get('size').call(undefined)")]
    #[case::size_of_prototype_only("get('size').call(Object.create(Blob.prototype))")]
    #[case::type_of_object("get('type').call({})")]
    #[case::slice_of_object("Blob.prototype.slice.call({})")]
    fn a_member_called_on_a_receiver_that_is_no_blob_throws(#[case] call: &str) {
        assert_eq!(
            thrown(&format!(
                r"
                const get = (key) => Object.getOwnPropertyDescriptor(Blob.prototype, key).get;
                {call}
                "
            )),
            NOT_A_BLOB
        );
    }

    #[test]
    fn slice_without_arguments_copies_the_bytes_and_has_an_empty_type() {
        assert_eq!(
            run(r"
                const b = new Blob(['abc'], { type: 'a/b' });
                const s = b.slice();
                `${s !== b}|${s.size}|${JSON.stringify(s.type)}`;
                "),
            "true|3|\"\""
        );
    }

    #[rstest]
    #[case::nan("slice(NaN, 3)", "97,98,99")]
    #[case::half_to_even_low("slice(1.5, 3.5)", "99,100")]
    #[case::half_to_even_high("slice(2.5, 4.5)", "99,100")]
    #[case::negative_infinity("slice(-Infinity)", "97,98,99,100,101")]
    #[case::infinity("slice(Infinity)", "")]
    #[case::huge("slice(1e30)", "")]
    #[case::string("slice('2')", "99,100,101")]
    #[case::null_start("slice(null, null)", "")]
    #[case::undefined_end("slice(NaN, undefined)", "97,98,99,100,101")]
    fn slice_converts_its_bounds_as_clamped_long_long(#[case] call: &str, #[case] expected: &str) {
        assert_eq!(bytes(&format!("new Blob(['abcde']).{call}")), expected);
    }

    #[test]
    fn slice_has_length_zero() {
        assert_eq!(run("String(Blob.prototype.slice.length)"), "0");
    }

    #[rstest]
    #[case::lowered("'A/B'", "a/b")]
    #[case::null("null", "null")]
    #[case::number("1", "1")]
    #[case::outside_the_range("'\\u00e9'", "")]
    #[case::lone_surrogate("'\\ud800'", "")]
    fn slice_normalizes_its_content_type(#[case] kind: &str, #[case] expected: &str) {
        assert_eq!(
            run(&format!("new Blob(['a']).slice(0, 1, {kind}).type")),
            expected
        );
    }

    #[test]
    fn slice_with_a_symbol_content_type_throws() {
        assert!(thrown("new Blob(['a']).slice(0, 1, Symbol())").starts_with("TypeError: "));
    }

    #[test]
    fn making_and_dropping_blobs_leaves_the_counters_at_the_baseline() {
        let engine = Engine::new().unwrap();
        let (before, after) = around(&engine, |ctx| {
            ctx.eval::<(), _>(
                r"
                {
                    const b = new Blob(['ab', new Uint8Array([1])], { type: 'a/b' });
                    b.slice(1).slice(0, 1);
                    new Blob([b, b]);
                }
                ",
            )
            .unwrap();
        });

        assert_eq!(before, after);
    }
}
