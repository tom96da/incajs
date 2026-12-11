// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What an element means beyond its attributes. The tests of each part sit in its file.

mod aria;
mod embedded_control;
mod hidden;
mod host_label;
mod implicit_role;
mod labels;
mod name;
mod role;
mod roles;
mod tab_index;
mod table;

pub use aria::{
    ARIA_REFLECTIONS, AriaKind, AriaReferences, AriaReflection, aria_reflection,
    element_aria_attribute,
};
pub use roles::{HtmlRole, Role};
pub use tab_index::TabIndex;

pub(crate) use hidden::hidden_from_rendering;
pub(crate) use role::is_actually_disabled;
pub(crate) use tab_index::takes_focus_by_default;
