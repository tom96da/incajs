// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

pub mod activation;
pub mod attributes;
pub mod autofill;
pub mod capture;
pub mod checkedness;
pub mod create;
pub mod document;
pub mod event;
pub mod focus;
pub mod focusing;
pub mod form;
pub mod geometry;
pub mod inline_style;
pub mod markup;
pub mod nodes;
pub mod platform;
pub mod reflect;
pub mod registration;
pub mod reveal;
pub mod select;
pub mod semantics;
pub mod text;
pub mod text_controls;
pub mod view;
mod warnings;

pub use activation::{Activation, Behavior};
pub use autofill::idl_exposed_autofill_value;
pub use checkedness::PreActivation;
pub use create::{NameError, is_element_local_name, validate_and_extract};
pub use document::{DocumentState, new_document_tree};
pub use event::{
    EVENTS, EventListeners, EventPayload, EventSpec, EventTargetId, Flags, Invoke, KeyPayload,
    Link, Links, Listener, Modifiers, MousePayload, NO_BUTTON, Outcome, PointerSource, Signals,
    Walk, WheelPayload, buttons_mask, deliver, flags_at, flags_of, key_code, keypress_code,
    listened, path_from, spec_of,
};
pub use focus::{FocusModel, FocusPlan, FocusStep, FocusTransition};
pub use geometry::{
    Align, Rect, client_height, client_width, offset_of, scroll_chain, scroll_delta,
};
pub use markup::{Position, children_of};
pub use reflect::{
    OPT_GROUP_REFLECTIONS, OPTION_REFLECTIONS, ReflectError, ReflectKind, Reflected, Reflection,
    SELECT_REFLECTIONS, TEXT_AREA_REFLECTIONS,
};
pub use registration::{Added, AnySignal, Released};
pub use reveal::{Reveal, RevealOrigin, RevealQueue, Reveals};
pub use select::{Close, Closed, OptionBefore, OptionsEdit, SelectError, SelectStep};
pub use semantics::{
    ARIA_REFLECTIONS, AccessibilityTree, AccessibleAction, AccessibleActions, AccessibleNode,
    AriaKind, AriaReferences, AriaReflection, Content, Current, ElementData, HasPopup, HtmlRole,
    Invalid, Orientation, Politeness, Properties, RangeValue, Role, States, TabIndex, TextField,
    Toggle, aria_reflection, element_aria_attribute,
};
pub use text::{
    Direction, Edit, Ending, InputPayload, InputType, Motion, RangeError, SelectionMode, StepId,
    TextControlState, Unit, Words, grapheme_lengths,
};
pub use text_controls::{ValueModeError, masked_offset, masked_offsets, password_mask};
pub use view::{NodeBox, ScrollRange, View};

#[cfg(test)]
mod tests;
