// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The accessibility tree as plain data keyed by node id, kept until the document changes.

use crate::platform;
use std::collections::HashMap;
use std::rc::Rc;

use inca_node::tree::NodeId;

use super::live::Announced;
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
    /// The politeness that a member takes in place of its own.
    pub(super) live_overrides: HashMap<NodeId, Politeness>,
    /// Whether a member has a `live_text`.
    pub(super) announces: bool,
    /// What a later frame needs of each busy member of a live region.
    pub(super) announced: HashMap<NodeId, Announced>,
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

    /// The politeness that the platform node of the member `id` takes in place of its own.
    #[must_use]
    pub fn live_override(&self, id: NodeId) -> Option<Politeness> {
        self.live_overrides.get(&id).copied()
    }

    /// Whether the platform node of the member `id` must not be announced, whatever its live
    /// region says.
    #[must_use]
    pub fn is_silenced(&self, id: NodeId) -> bool {
        self.live_override(id) == Some(Politeness::Off)
    }

    /// Whether a member has a text to announce, so the frame after this one must drop it.
    #[must_use]
    pub fn announces(&self) -> bool {
        self.announces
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
    /// Whether a change inside is announced with the whole element, `None` when the element
    /// leaves that to the elements above.
    pub atomic: Option<bool>,
    /// The text to announce for the whole element, on a platform that announces the value of the
    /// node that changed.
    pub live_text: Option<String>,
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

    /// The tree for a frame to hand to the platform. Where the platform announces the value of the
    /// node that changed, it carries what to announce against the tree of the last call, and a
    /// value to announce is in the tree of one call only.
    #[must_use]
    pub fn frame_accessibility_tree(&self) -> Rc<AccessibilityTree> {
        if !platform::macos() {
            return self.accessibility_tree();
        }
        let key = (self.revision(), self.tree.interaction_generation());
        let mut last = self.frame_accessibility.borrow_mut();
        let tree = match &*last {
            Some((revision, interaction, tree)) if (*revision, *interaction) == key => {
                if !tree.announces() {
                    return Rc::clone(tree);
                }
                let mut tree = (**tree).clone();
                for node in tree.nodes.values_mut() {
                    if let Content::Element(data) = &mut node.content {
                        data.live_text = None;
                    }
                }
                tree.announces = false;
                tree
            }
            previous => {
                let mut tree = (*self.accessibility_tree()).clone();
                self.adapt_live_regions(&mut tree, previous.as_ref().map(|(_, _, tree)| &**tree));
                tree
            }
        };
        let tree = Rc::new(tree);
        *last = Some((key.0, key.1, Rc::clone(&tree)));
        tree
    }
}
