// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What an element means beyond its attributes. The tests of each part sit in its file.

mod accessibility_builder;
mod accessibility_tree;
mod actions;
mod aria;
mod aria_marked;
mod description;
mod embedded_control;
mod hidden;
mod host_label;
mod implicit_level;
mod implicit_role;
mod labels;
mod live;
mod name;
mod owns;
mod properties;
mod range;
mod role;
mod roles;
mod states;
mod tab_index;
mod table;

pub use accessibility_tree::{AccessibilityTree, AccessibleNode, Content, ElementData, TextField};
pub(crate) use actions::Controllers;
pub use actions::{AccessibleAction, AccessibleActions};
pub use aria::{
    ARIA_REFLECTIONS, AriaKind, AriaReferences, AriaReflection, aria_reflection,
    element_aria_attribute,
};
pub(crate) use labels::Labels;
pub use live::Politeness;
pub(crate) use owns::Owns;
pub use properties::{HasPopup, Orientation, Properties};
pub use range::RangeValue;
pub use roles::{HtmlRole, Role};
pub use states::{Current, Invalid, States, Toggle};
pub use tab_index::TabIndex;

pub(crate) use hidden::{hidden_from_rendering, not_laid_out};
pub(crate) use tab_index::takes_focus_by_default;
