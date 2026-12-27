// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads a [`VirtualTree`](inca_node::VirtualTree) node into a plain description of its element
//! and style.
//!
//! [`build_spec`] turns a node and its subtree into an [`ElementSpec`] that carries a
//! [`StyleSpec`] per node. The spec is plain data, so it is unit-testable on its own.
//!
//! Unrecognized `style_props` keys, malformed values and unrecognized `attributes` keys are
//! ignored. Reading runs on the render path, where nothing can raise a catchable exception.
//! [`style_warning`] lets the caller that stores a style report an unknown key, an invalid color
//! or a value of an unsupported shape once, when it is set.

mod build;
mod color;
mod inherited;
mod keys;
mod number;
mod outline;
mod parse;
mod range;
mod scroll;
mod select;
mod toggle;

pub use build::{
    ElementSpec, ElementTag, build_spec, computed_display, is_display_none, is_display_none_with,
    is_drawn_kind,
};
pub use color::color_input_value;
pub use inherited::{is_invisible, is_invisible_with};
pub use keys::style_warning;
pub(crate) use keys::{css_declaration, unknown_key_warning};
pub use outline::OutlineSpec;
pub use parse::{AutoColorSpec, ColorSpec, EdgesSpec, LengthSpec, StyleSpec, declared_window_size};
pub use range::{
    RANGE_HEIGHT_PX, RANGE_WIDTH_PX, RangePointer, RangeSpec, THUMB_PX, thumb_center,
    thumb_fraction,
};
pub use scroll::{WheelAxes, is_scroll_container, wheel_axes};
pub use select::{PopupRow, PopupSpec, RowKind, SelectSpec, is_displayed_in, popup_row_ids};
pub use toggle::{CONTROL_PX, ToggleKind, ToggleSpec};

pub use inca_node::tree::{
    AlignSpec, AppearanceSpec, DisplaySpec, FlexDirectionSpec, OutlineStyleSpec, OverflowSpec,
    STYLE_KEYS, StyleKey, ValueKind, VisibilitySpec,
};
