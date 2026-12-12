// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

mod dataset;
pub mod form;
mod html;
pub mod input_text;
pub mod tree;

pub use dataset::{DatasetError, data_attribute, data_key};
pub use html::{HtmlScope, MarkupNamespace, ParsedHtml, ParsedNode};
pub use input_text::{LineBreaks, normalized, pasted, sanitized, typed};
pub use tree::{
    AlignSpec, AttributeValue, ClassListError, ControlState, DisplaySpec, FlexDirectionSpec,
    InsertArg, Inserted, Insertion, Link, NodeId, NodeKind, OutlineStyleSpec, OverflowSpec, Placed,
    Placement, Removal, STYLE_KEYS, StyleKey, StyleMap, TreeError, ValueKind, VirtualNode,
    VirtualTree, VisibilitySpec, is_disabled_control, is_read_only_control, valid_attribute_name,
};

#[cfg(test)]
mod tests;
