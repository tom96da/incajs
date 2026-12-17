// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The accessibility tree as plain data keyed by node id, kept until the document changes.

use std::collections::HashMap;
use std::rc::Rc;

use inca_node::tree::NodeId;

use super::live::Politeness;
use super::properties::Properties;
use super::range::RangeValue;
use super::roles::Role;
use super::states::States;
use crate::DocumentState;

/// The tree that assistive technology reads, as it was when it was asked for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AccessibilityTree {
    pub(super) nodes: HashMap<NodeId, AccessibleNode>,
    pub(super) root: Option<NodeId>,
    pub(super) focus: Option<NodeId>,
    pub(super) active_descendant: Option<NodeId>,
}

impl AccessibilityTree {
    /// The document element, `None` when the tree is empty.
    #[must_use]
    pub fn root(&self) -> Option<NodeId> {
        self.root
    }

    /// The member `id`, `None` for a node that is left out and an unknown id.
    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&AccessibleNode> {
        self.nodes.get(&id)
    }

    /// The focused member, `None` when no member is focused.
    #[must_use]
    pub fn focus(&self) -> Option<NodeId> {
        self.focus
    }

    /// The member that `aria-activedescendant` of the focused member names, `None` unless it is
    /// below that member or below an element that it controls.
    #[must_use]
    pub fn active_descendant(&self) -> Option<NodeId> {
        self.active_descendant
    }
}

/// A member of the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessibleNode {
    /// The nearest member above, `None` for the root.
    pub parent: Option<NodeId>,
    /// The members below with no member in between, in order.
    pub children: Vec<NodeId>,
    /// What the node is.
    pub content: Content,
}

/// What a member of the tree holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    /// An element.
    Element(Box<ElementData>),
    /// A text node, with its data.
    Text(String),
}

/// What assistive technology reads of an element.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct ElementData {
    /// The computed role.
    pub role: Option<Role>,
    /// The accessible name.
    pub name: String,
    /// The accessible description.
    pub description: String,
    /// The states.
    pub states: States,
    /// The properties.
    pub properties: Properties,
    /// The politeness of the live region that starts here.
    pub live: Option<Politeness>,
    /// Whether a change inside is announced with the whole element.
    pub atomic: bool,
    /// Whether the element can take focus.
    pub focusable: bool,
    /// Whether a `role`, a global ARIA attribute or a reference from another element singles the
    /// element out.
    pub aria_marked: bool,
    /// The values of a range widget.
    pub range: Option<RangeValue>,
    /// The text of a text control.
    pub text_field: Option<TextField>,
}

/// The text of an `input` or a `textarea`, as it is drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextField {
    /// The text, masked for a password.
    pub value: String,
    /// The byte offset in `value` of the end of the selection that stays.
    pub anchor: usize,
    /// The byte offset in `value` of the end of the selection that moves.
    pub caret: usize,
    /// Whether the control takes more than one line.
    pub multiline: bool,
    /// Whether the control is a password field.
    pub password: bool,
}

impl DocumentState {
    /// The accessibility tree of the document. The same tree is returned until the document or
    /// its interaction state changes.
    #[must_use]
    pub fn accessibility_tree(&self) -> Rc<AccessibilityTree> {
        let key = (self.revision(), self.tree.interaction_generation());
        if let Some((revision, interaction, tree)) = &*self.accessibility.borrow()
            && (*revision, *interaction) == key
        {
            return Rc::clone(tree);
        }
        let tree = Rc::new(self.build_accessibility_tree());
        *self.accessibility.borrow_mut() = Some((key.0, key.1, Rc::clone(&tree)));
        tree
    }
}
