// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

mod a11y;
pub mod element;
pub mod event_sink;
pub mod input;
mod pointer;
mod scrollbar;
pub use a11y::{A11yFrame, A11yRequest, NodeReads, PlatformIds, node_reads};
#[cfg(any(test, feature = "test-support"))]
pub use element::render_tree;
pub use element::{NodeLayout, TextInputHandler, build_element, node_gutter, rect_of};
pub use event_sink::{
    EventSink, Reveal, click_payload, context_menu_payload, is_menu_key, key_down_payload,
    key_up_payload, modifiers_of, mouse_at, mouse_down_payload, mouse_move_payload,
    mouse_up_payload, wheel_payload,
};
pub use input::{InputRequest, Row, TextControlLayout};
pub use pointer::{
    clear_presses, mouse_target, opens_context_menu, pressed_target, primary_press_canceled,
    set_primary_press_canceled,
};
pub use scrollbar::Scrollbars;

#[cfg(test)]
mod tests;
