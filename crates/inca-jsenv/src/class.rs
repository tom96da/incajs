// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The steps that define a name a Web standard defines, and the checks its native functions make
//! when a script calls them.
//!
//! The `define` module holds the definition steps: a class with its constructor, methods and
//! getters, a free function and a namespace object. The `guard` module holds the call-time checks:
//! `new` on a constructor, the receiver of a method, the argument count, the prototype of a new
//! instance and the options argument. The `iterate` module holds the `Symbol.iterator` method of
//! an object and the loop over the values it yields. This module re-exports all three.

mod define;
mod guard;
mod iterate;

pub use crate::plain_class;
pub use define::{
    define_accessor, define_class, define_function, define_getter, define_global, define_method,
    define_namespace, define_sized_method, define_this_accessor, define_this_getter,
    define_this_method, iterator_prototype,
};
#[cfg(test)]
pub(crate) use guard::NOT_AN_OBJECT;
pub use guard::new_target_prototype;
pub(crate) use guard::{given, illegal_constructor, not_a, options_of};
pub use guard::{
    needs_new, receiver, receiver_named, require, text, text_or_empty, wrong_receiver,
};
pub use iterate::{Method, iterate, method_of};
