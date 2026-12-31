// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

mod cascade;
mod inline_style;
mod rule_index;
pub mod selector;
mod shorthand;
pub mod spec;
mod stylesheet;

pub use cascade::StyleCache;
pub use inline_style::{
    css_text, priority_refuses_value, property_names, remove_style, remove_style_property,
    set_style, set_style_property, set_style_text, style_item, style_length, style_property_value,
};
pub use selector::{
    MatchFocus, SelectorError, check_selector, closest_selector, matches_selector, query_selector,
    query_selector_all,
};
pub use spec::{
    AutoColorSpec, ColorSpec, EdgesSpec, ElementSpec, ElementTag, LengthSpec, StyleSpec, WheelAxes,
    build_spec, color_input_value, computed_display, declared_window_size, is_display_none,
    is_display_none_with, is_displayed_in, is_drawn_kind, is_invisible, is_invisible_with,
    is_scroll_container, popup_row_ids, style_warning, wheel_axes,
};

#[cfg(test)]
mod tests;
