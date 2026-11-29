// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `Window` interface: the class of the window handle, the native that makes it and the
//! viewport scroll members.

mod handle;
mod scroll;

pub(crate) use handle::install_handle;
pub(crate) use scroll::install as install_members;
