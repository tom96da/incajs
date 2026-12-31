// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Safe wrappers over `QuickJS` calls.
//!
//! The quickjs module and its children are the only code of the crate that
//! import `rquickjs::qjs` or write `unsafe` code. The wrappers take and return
//! owned `rquickjs` types and report failure as [`rquickjs::Error::Exception`]
//! with the exception left pending. They run the script code that the underlying `QuickJS` call
//! runs and no more. They use no type of this crate.
//!
//! A panic that a Rust callback stored during a call stays with the runtime
//! until `rquickjs` next resumes it.

// The calls into QuickJS are unsafe, so this module lifts the denied `unsafe_code` lint as a whole.
#![allow(unsafe_code)]

mod buffer;
mod exotic;
mod value;

pub(crate) use buffer::{
    TYPED_ARRAY_NAMES, UINT8, copy_range, is_array_buffer, is_data_view, is_immutable_array_buffer,
    is_integer_kind, string_wtf8, typed_array_kind, typed_array_name, typed_array_range,
    write_typed_array,
};
pub use exotic::{OwnProperties, exotic_data, exotic_object};
pub use value::FunctionAccessor;
pub(crate) use value::{ObjectExt, ValueExt, class_id};
