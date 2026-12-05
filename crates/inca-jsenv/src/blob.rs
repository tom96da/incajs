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
mod urls;

pub use data::BlobData;
pub use urls::resolve_blob_url;

use rquickjs::{Ctx, Result as JsResult};

/// Keeps the store of object URLs in the vault of `ctx`'s realm and defines the global `Blob`.
///
/// # Errors
///
/// Returns an error if the realm has no vault or a global cannot be defined.
pub(crate) fn install(ctx: &Ctx<'_>) -> JsResult<()> {
    urls::install(ctx)?;
    construct::define_blob(ctx)
}
