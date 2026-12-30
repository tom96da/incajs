// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

mod dataset;
mod direction;
pub mod form;
mod html;
pub mod input_text;
pub mod tree;

pub use dataset::{DatasetError, data_attribute, data_key};
pub use direction::{Direction, directionality};
pub use html::{HtmlScope, MarkupNamespace, ParsedHtml, ParsedNode};
pub use input_text::{LineBreaks, normalized, pasted, sanitized, typed};
pub use tree::{
    AlignSpec, AppearanceSpec, AttributeValue, CheckedChanges, ClassListError, ControlState,
    DisplaySpec, FlexDirectionSpec, InsertArg, Inserted, Insertion, Link, NodeId, NodeKind,
    OutlineStyleSpec, OverflowSpec, Placed, Placement, Removal, STYLE_KEYS, SelectPopup, StyleKey,
    StyleMap, TreeError, ValueKind, VirtualNode, VirtualTree, VisibilitySpec, valid_attribute_name,
};

#[cfg(test)]
mod tests;
