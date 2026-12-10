// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `Blob` class and the store of the bytes behind object URLs.
//!
//! A `Blob` instance owns plain Rust data: its bytes, shared with the slices cut from it, and
//! its type. The prototype and the store sit in the vault, so a script that replaces a property of
//! `Blob.prototype` changes nothing here. The `data` module holds the data and the instance, the
//! `construct` module holds the constructor, the getters and `slice`, the `read` module holds
//! the methods that return the bytes and the `urls` module holds the store.

mod construct;
mod data;
mod read;
pub(crate) mod urls;

pub use data::BlobData;
pub use urls::resolve_blob_url;

use rquickjs::{Class, Ctx, Result as JsResult, Value};

use crate::class::receiver;
use crate::vault::required_prototype;
use data::BlobInstance;

/// Keeps the store of object URLs in the vault of `ctx`'s realm and defines the global `Blob`.
///
/// # Errors
///
/// Returns an error if the realm has no vault or a global cannot be defined.
pub(crate) fn install(ctx: &Ctx<'_>) -> JsResult<()> {
    urls::install(ctx)?;
    construct::define_blob(ctx)
}

/// Whether `value` is a `Blob` instance.
pub(crate) fn is_blob(value: &Value<'_>) -> bool {
    Class::<BlobInstance>::from_value(value).is_ok()
}

/// A new `Blob` with the data of the `Blob` `value` and the `Blob` prototype of the realm.
///
/// # Errors
///
/// Returns a `TypeError` if `value` is no `Blob`.
pub(crate) fn copy<'js>(ctx: &Ctx<'js>, value: &Value<'js>) -> JsResult<Value<'js>> {
    let data = receiver::<BlobInstance>(ctx, value)?.borrow().0.clone();
    let proto = required_prototype(ctx, "Blob")?;
    Ok(Class::instance_proto(BlobInstance(data), proto)?.into_value())
}

/// The size and the type of `value` when it is a `Blob`, `None` for any other value. They are read
/// from the state of the instance, so no script code runs.
pub(crate) fn printed(value: &Value<'_>) -> Option<(usize, String)> {
    let class = Class::<BlobInstance>::from_value(value).ok()?;
    let blob = class.borrow();
    Some((blob.0.len(), blob.0.content_type().to_owned()))
}
