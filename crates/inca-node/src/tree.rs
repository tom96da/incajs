// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Retained virtual tree.
//!
//! `VirtualTree` owns every `VirtualNode` and hands out a [`NodeId`] for each.
//!
//! Two invariants the render path relies on: a node has at most one parent
//! (attaching it somewhere new detaches it from where it was), and an
//! attachment that would make a node its own ancestor is refused, so a walk
//! down the tree always terminates. A fragment never has a parent.
//!
//! A template owns a fragment as its content. The content has no parent and is never connected.
//!
//! A document can be declared with [`VirtualTree::set_document`]. It is the top of the tree,
//! [`VirtualTree::is_connected`] reads the parent chain up to it and the sweep never frees it.
//! Without a document every node is connected.
//!
//! [`VirtualTree::remove_child`] detaches a node and keeps it with its
//! children.
//! [`VirtualTree::destroy_node`] frees a subtree on request.
//!
//! An orphan is a node with no parent that is neither the document nor held with
//! [`VirtualTree::hold`]. [`VirtualTree::sweep`] frees every orphan with its
//! subtree. A node that is created, detached or released is an orphan until
//! it is inserted, held or destroyed.

mod apply_insertion;
mod class_list;
mod clone;
mod collection;
mod float;
mod insert_nodes;
mod insertion;
mod integer;
mod lifetime;
mod links;
mod name;
mod node;
mod placed;
mod props;
mod relations;
mod state;
mod store;
mod style_key;
mod template;
mod text;

pub use apply_insertion::Inserted;
pub use class_list::{ClassListError, parse_tokens};
pub use float::parse_float_value;
pub use insert_nodes::{InsertArg, Insertion, Placement};
pub use integer::{
    parse_integer, parse_integer_saturating, parse_non_negative_saturating, parse_wide_integer,
};
pub use lifetime::Removal;
pub use placed::Placed;
pub use props::valid_attribute_name;
pub use relations::Link;
pub use style_key::{
    AlignSpec, AppearanceSpec, DisplaySpec, FlexDirectionSpec, OutlineStyleSpec, OverflowSpec,
    STYLE_KEYS, StyleKey, ValueKind, VisibilitySpec,
};
pub use style_key::{css_name, css_style_key, style_key};

pub(crate) use name::COMMENT_TAG;
#[cfg(test)]
pub(crate) use name::DOCUMENT_TAG;
pub use name::{FRAGMENT_TAG, NodeKind, TEXT_TAG, TEXTAREA_DEFAULT_COLS, TEXTAREA_DEFAULT_ROWS};
pub use node::{AttributeValue, ControlState, NodeId, StyleMap, VirtualNode, shortest_number_text};
pub use state::CheckedChanges;
pub use store::{TreeError, VirtualTree};
