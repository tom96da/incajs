// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Converts a retained [`VirtualTree`](inca_node::tree::VirtualTree) into real `gpui` elements
//! ([`build_element`]), reading each node through
//! [`build_spec`](inca_style::build_spec).

mod build;
mod children;
mod input;
mod input_handler;
mod outline;
mod popup;
mod popup_rows;
mod range;
mod select;
mod style;
mod textarea;
mod textarea_size;
mod toggle;
mod unpainted;
pub(crate) mod wheel;

#[cfg(any(test, feature = "test-support"))]
pub use build::render_tree;
pub use build::{NodeLayout, build_element};
pub use children::{node_gutter, rect_of};
pub use input_handler::TextInputHandler;
