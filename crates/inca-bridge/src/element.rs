// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `Element` interface: the natives that create elements, read and write their attributes and
//! styles, parse markup and hold the ARIA element references, and the members of `Element` that
//! read the name, the attributes, the markup, the pointer capture and the meaning of an element. It
//! holds the natives for focus, pointer capture, scrolling and selectors, and the members that
//! read the box of an element, scroll it and act on it, and the members of `HTMLInputElement`,
//! `HTMLTextAreaElement`, `HTMLFormElement`, `HTMLSelectElement`, `HTMLOptionElement` and
//! `HTMLOptGroupElement`.

mod attributes;
mod capture;
mod focus;
mod form;
mod html;
mod input;
mod layout_boxes;
mod members;
mod names;
mod option;
mod reflect;
mod scroll;
mod select;
mod selection;
mod selector;
mod semantics;
mod style_props;
mod textarea;
mod validation;

#[cfg(any(test, feature = "test-support"))]
pub(crate) use capture::install_capture;
pub(crate) use focus::install as install_focus_members;
pub(crate) use focus::install_focus;
pub(crate) use form::install_form_members;
pub(crate) use html::install_html;
pub(crate) use input::install_input_members;
pub(crate) use layout_boxes::install as install_layout_members;
pub(crate) use members::install as install_members;
pub(crate) use members::install_markup as install_markup_members;
pub(crate) use names::install_tree;
pub(crate) use option::install as install_option;
pub(crate) use option::install_option_members;
pub(crate) use scroll::install_scroll;
pub(crate) use scroll::{connected_scroll, move_scroll};
pub(crate) use select::install as install_select;
pub(crate) use select::install_select_members;
pub(crate) use selector::install_selector;
pub(crate) use semantics::install as install_semantics_members;
pub(crate) use semantics::install_aria;
pub(crate) use textarea::install_textarea_members;
