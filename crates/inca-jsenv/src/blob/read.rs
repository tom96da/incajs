// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The methods of `Blob` that return its bytes: `text()`, `arrayBuffer()` and `bytes()`.

use rquickjs::{ArrayBuffer, Ctx, Object, Result as JsResult, String as JsString, TypedArray};

use super::data::BlobInstance;
use crate::class::{define_this_method, receiver};
use crate::encoding::decode_utf8;
use crate::settle;

/// Defines `text`, `arrayBuffer` and `bytes` on `proto`. Each returns a settled promise, and a
/// receiver that is no `Blob` rejects it.
///
/// # Errors
///
/// Returns an error if a method cannot be defined.
pub(super) fn define<'js>(ctx: &Ctx<'js>, proto: &Object<'js>) -> JsResult<()> {
    define_this_method(ctx, proto, "text", 0, |ctx, this, _| {
        settle(ctx, || {
            let blob = receiver::<BlobInstance>(ctx, &this)?;
            JsString::from_str(ctx.clone(), &decode_utf8(blob.borrow().0.bytes()))
        })
    })?;
    define_this_method(ctx, proto, "arrayBuffer", 0, |ctx, this, _| {
        settle(ctx, || {
            let blob = receiver::<BlobInstance>(ctx, &this)?;
            let bytes = blob.borrow().0.bytes().to_vec();
            ArrayBuffer::new(ctx.clone(), bytes)
        })
    })?;
    define_this_method(ctx, proto, "bytes", 0, |ctx, this, _| {
        settle(ctx, || {
            let blob = receiver::<BlobInstance>(ctx, &this)?;
            let bytes = blob.borrow().0.bytes().to_vec();
            TypedArray::<u8>::new(ctx.clone(), bytes)
        })
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use crate::tests::run_async;

    #[rstest]
    #[case::ascii("new Blob(['ab'])", "ab")]
    #[case::bom("new Blob([new Uint8Array([0xEF, 0xBB, 0xBF, 0x61])])", "a")]
    #[case::invalid_byte("new Blob([new Uint8Array([0xFF, 0x61])])", "\u{FFFD}a")]
    #[case::truncated("new Blob([new Uint8Array([0xE3, 0x81])])", "\u{FFFD}")]
    fn text_decodes_utf8(#[case] blob: &str, #[case] expected: &str) {
        assert_eq!(
            run_async(&format!("return await ({blob}).text();")),
            expected
        );
    }

    #[test]
    fn array_buffer_and_bytes_return_new_buffers_that_do_not_change_the_blob() {
        assert_eq!(
            run_async(
                r"
                const b = new Blob([new Uint8Array([1, 2])]);
                const buffer = await b.arrayBuffer();
                const view = await b.bytes();
                new Uint8Array(buffer)[0] = 9;
                view[1] = 9;
                const again = await b.bytes();
                return [
                    buffer instanceof ArrayBuffer,
                    view instanceof Uint8Array,
                    view.buffer !== buffer,
                    Array.from(again).join(),
                ].join('|');
                "
            ),
            "true|true|true|1,2"
        );
    }

    #[rstest]
    #[case::text_of_object("text", "{}")]
    #[case::text_of_undefined("text", "undefined")]
    #[case::text_of_prototype_only("text", "Object.create(Blob.prototype)")]
    #[case::array_buffer_of_object("arrayBuffer", "{}")]
    #[case::bytes_of_object("bytes", "{}")]
    fn a_receiver_that_is_no_blob_rejects_and_does_not_throw(
        #[case] method: &str,
        #[case] receiver: &str,
    ) {
        assert_eq!(
            run_async(&format!(
                "return await Blob.prototype.{method}.call({receiver});"
            )),
            "rejected TypeError: the receiver is not a Blob. call the method on an instance"
        );
    }
}
