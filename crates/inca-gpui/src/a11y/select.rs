// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The platform nodes of a `select`. Its options are not drawn, so they are synthetic nodes under
//! its own.

use std::collections::HashMap;
use std::fmt;

use gpui::{A11ySubtreeBuilder, App, Window, accesskit};
use inca_document::{
    AccessibilityTree, AccessibleAction, AccessibleActions, Content, DocumentState, ElementData,
    Politeness, Role,
};
use inca_node::NodeId;

use super::actions::platform_action;
use super::properties::write_properties;
use super::role::node_role;
use super::{A11yFrame, NodeReads};

/// What the platform node of a `select` reads from the document beside that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectRead {
    /// The label that a `combobox` `select` shows.
    pub(super) value: Option<String>,
    /// The highlighted option of its open popup.
    pub(super) highlighted: Option<NodeId>,
}

/// The listener of a `Click` on an option of a `select`, which no element of the frame draws.
pub(super) struct OptionClick(pub(super) Listener);

type Listener = Box<dyn FnMut(&mut Window, &mut App)>;

impl fmt::Debug for OptionClick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OptionClick")
    }
}

/// An option or an option group of a `select`, with the platform node it gets.
struct Member {
    id: NodeId,
    node: accesskit::Node,
    children: Vec<Member>,
}

/// The options and option groups below `parent`, without those of a `select` that `parent` owns.
/// `node_of` gives each its platform node.
fn members(
    tree: &AccessibilityTree,
    parent: NodeId,
    is_select: &impl Fn(NodeId) -> bool,
    node_of: &impl Fn(NodeId) -> Option<accesskit::Node>,
) -> Vec<Member> {
    let Some(entry) = tree.node(parent) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for &id in entry.children.iter().filter(|&&id| !is_select(id)) {
        let role = match tree.node(id).map(|child| &child.content) {
            Some(Content::Element(data)) => data.role,
            _ => None,
        };
        let below = || members(tree, id, is_select, node_of);
        match (role, node_of(id)) {
            (Some(Role::Option), Some(node)) => found.push(Member {
                id,
                node,
                children: Vec::new(),
            }),
            (Some(Role::Group), Some(node)) => found.push(Member {
                id,
                node,
                children: below(),
            }),
            _ => found.extend(below()),
        }
    }
    found
}

/// Drops the members the frame draws, at every level.
fn drop_drawn(members: &mut Vec<Member>, drawn: &HashMap<NodeId, usize>) {
    members.retain(|member| !drawn.contains_key(&member.id));
    for member in members {
        drop_drawn(&mut member.children, drawn);
    }
}

/// The value of the platform node of a `select`, from the label it shows.
fn node_value(shown: Option<String>, announces: bool) -> Option<String> {
    // A live region has its own value.
    shown.filter(|_| !announces)
}

/// The synthetic nodes under the platform node of a `select`.
#[derive(Default)]
struct SelectNodes {
    /// Every node, with its id and its children list.
    nodes: Vec<(accesskit::NodeId, accesskit::Node)>,
    /// The children of the `select`.
    children: Vec<accesskit::NodeId>,
    /// The options that take a `Click`.
    clickable: Vec<(accesskit::NodeId, NodeId)>,
    /// The highlighted option of the open popup.
    active: Option<accesskit::NodeId>,
}

impl SelectNodes {
    /// The nodes of `members`, below a popup node when `popup`. `id_of` gives the id of a member,
    /// and of the popup node without one.
    fn new(
        members: Vec<Member>,
        popup: bool,
        highlighted: Option<NodeId>,
        id_of: &impl Fn(Option<NodeId>) -> accesskit::NodeId,
    ) -> Self {
        let mut built = Self::default();
        built.children = built.add(members, highlighted, id_of);
        if popup {
            let mut node = accesskit::Node::new(accesskit::Role::MenuListPopup);
            node.set_children(std::mem::take(&mut built.children));
            built.nodes.push((id_of(None), node));
            built.children.push(id_of(None));
        }
        built
    }

    fn add(
        &mut self,
        members: Vec<Member>,
        highlighted: Option<NodeId>,
        id_of: &impl Fn(Option<NodeId>) -> accesskit::NodeId,
    ) -> Vec<accesskit::NodeId> {
        let mut ids = Vec::new();
        for Member {
            id,
            mut node,
            children,
        } in members
        {
            let platform = id_of(Some(id));
            if !children.is_empty() {
                node.set_children(self.add(children, highlighted, id_of));
            }
            if node.supports_action(accesskit::Action::Click) {
                self.clickable.push((platform, id));
            }
            if highlighted == Some(id) {
                self.active = Some(platform);
            }
            self.nodes.push((platform, node));
            ids.push(platform);
        }
        ids
    }
}

/// Adds the reads of the options and groups below `parent`, which no spec holds.
pub(super) fn read_options(
    document: &DocumentState,
    tree: &AccessibilityTree,
    parent: NodeId,
    reads: &mut NodeReads,
) {
    for &id in tree.node(parent).iter().flat_map(|entry| &entry.children) {
        // An owned `select` is read with its own options when the spec walk reaches it.
        if document
            .tree()
            .get(id)
            .is_some_and(|node| node.is_html("select"))
        {
            continue;
        }
        let words = document.text_control_words(id);
        reads.insert(id, (words, document.accessible_actions(id), None));
        read_options(document, tree, id, reads);
    }
}

/// The platform node of an option or a group of a `select`. It takes no action but `Click`.
fn member_node(
    data: &ElementData,
    actions: AccessibleActions,
    live: Option<Politeness>,
    role: accesskit::Role,
) -> accesskit::Node {
    let mut node = accesskit::Node::new(role);
    write_properties(&mut node, data, actions, live);
    for action in AccessibleAction::ALL {
        if action != AccessibleAction::Click {
            node.remove_action(platform_action(action));
        }
    }
    node
}

/// The options and groups of the `select` `id`.
fn select_members(frame: &A11yFrame, id: NodeId) -> Vec<Member> {
    let is_select = |member| {
        frame
            .reads
            .get(&member)
            .is_some_and(|read| read.2.is_some())
    };
    members(frame.tree, id, &is_select, &|member| {
        let Content::Element(data) = &frame.tree.node(member)?.content else {
            return None;
        };
        let &(_, actions, _) = frame.reads.get(&member)?;
        let role = node_role(frame.tree, member, data)?;
        let live = frame.tree.live_override(member);
        Some(member_node(data, actions, live, role))
    })
}

/// What the closure of a `select` needs to push its synthetic nodes.
pub(super) struct SelectPlatform {
    read: SelectRead,
    members: Vec<Member>,
}

impl SelectPlatform {
    pub(super) fn new(read: SelectRead, frame: &A11yFrame, id: NodeId) -> Self {
        let members = select_members(frame, id);
        Self { read, members }
    }

    /// Writes the value to the node of the `select` and pushes its synthetic nodes under it.
    /// Returns the options that take a `Click`, with their ids.
    pub(super) fn push(
        mut self,
        builder: &mut A11ySubtreeBuilder,
        popup: bool,
        announces: bool,
        focused: bool,
        drawn: &HashMap<NodeId, usize>,
    ) -> Vec<(accesskit::NodeId, NodeId)> {
        // An `aria-owns` member that the frame draws has its own platform node.
        drop_drawn(&mut self.members, drawn);
        let mut children = builder.parent_node().children().to_vec();
        let built = SelectNodes::new(self.members, popup, self.read.highlighted, &|member| {
            builder.synthetic_node_id(member)
        });
        for (node_id, node) in built.nodes {
            builder.push_child(node_id, node);
        }
        children.extend(built.children);
        let node = builder.parent_node();
        node.set_children(children);
        if let Some(value) = node_value(self.read.value, announces) {
            node.set_value(value);
        }
        if focused && let Some(active) = built.active {
            node.set_active_descendant(active);
        }
        built.clickable
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::collections::HashMap;
    use std::rc::Rc;

    use gpui::{TestAppContext, accesskit};
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;

    use super::{SelectNodes, drop_drawn, node_value, select_members};
    use crate::a11y::tests::{Element, Page, page};
    use crate::a11y::{A11yFrame, node_reads};

    /// A `select` with the options `option1` and a disabled `option2` in an `optgroup`, then
    /// `option3`.
    fn select_page(attributes: Vec<(&'static str, &'static str)>) -> Page {
        page(&[Element(
            "select",
            attributes,
            vec![
                Element(
                    "optgroup",
                    vec![("label", "G")],
                    vec![
                        Element("option1", vec![("label", "one")], vec![]),
                        Element("option2", vec![("disabled", "")], vec![]),
                    ],
                ),
                Element("option3", vec![("label", "three")], vec![]),
            ],
        )])
    }

    /// The synthetic nodes of the `select` of `page`, with `highlighted` in its popup. The id of
    /// a member is its node id, and that of the popup node is 0.
    fn select_nodes(page: &Page, popup: bool, highlighted: Option<NodeId>) -> SelectNodes {
        let reads = node_reads(&page.document, &page.tree, &page.spec);
        let frame = A11yFrame {
            tree: &page.tree,
            reads: &reads,
            scale: 1.0,
            ids: Rc::default(),
        };
        let members = select_members(&frame, page.id("select"));
        SelectNodes::new(members, popup, highlighted, &|id| {
            accesskit::NodeId(id.map_or(0, u64::from))
        })
    }

    fn platform(page: &Page, name: &str) -> accesskit::NodeId {
        accesskit::NodeId(u64::from(page.id(name)))
    }

    fn node_of(nodes: &SelectNodes, id: accesskit::NodeId) -> &accesskit::Node {
        &nodes.nodes.iter().find(|(node, _)| *node == id).unwrap().1
    }

    #[gpui::test]
    fn a_popup_node_holds_the_groups_and_options_of_a_combobox_select(_: &mut TestAppContext) {
        let page = select_page(vec![]);

        let got = select_nodes(&page, true, None);

        let popup = node_of(&got, accesskit::NodeId(0));
        assert_eq!(got.children, [accesskit::NodeId(0)]);
        assert_eq!(popup.role(), accesskit::Role::MenuListPopup);
        assert_eq!(popup.label(), None);
        assert_eq!(
            popup.children(),
            ["optgroup", "option3"].map(|name| platform(&page, name))
        );
    }

    #[gpui::test]
    fn a_listbox_select_holds_its_groups_and_options_directly(_: &mut TestAppContext) {
        let page = select_page(vec![("multiple", "")]);

        let got = select_nodes(&page, false, None);

        assert_eq!(
            got.children,
            ["optgroup", "option3"].map(|name| platform(&page, name))
        );
        assert_eq!(got.nodes.len(), 4);
    }

    #[gpui::test]
    fn a_group_of_a_select_is_named_by_its_label_and_holds_its_options(_: &mut TestAppContext) {
        let page = select_page(vec![]);

        let got = select_nodes(&page, true, None);

        let group = node_of(&got, platform(&page, "optgroup"));
        assert_eq!(
            (group.role(), group.label()),
            (accesskit::Role::Group, Some("G"))
        );
        assert_eq!(
            group.children(),
            ["option1", "option2"].map(|name| platform(&page, name))
        );
    }

    #[gpui::test]
    fn an_enabled_option_of_a_select_takes_a_click_and_no_other_action(_: &mut TestAppContext) {
        let page = select_page(vec![]);

        let got = select_nodes(&page, true, None);

        let clickable: Vec<_> = got.clickable.iter().map(|&(_, id)| id).collect();
        assert_eq!(clickable, ["option1", "option3"].map(|name| page.id(name)));
        let option = node_of(&got, platform(&page, "option1"));
        assert!(!option.supports_action(accesskit::Action::ScrollIntoView));
    }

    #[gpui::test]
    fn an_option_the_frame_draws_is_left_out_of_its_group(_: &mut TestAppContext) {
        let page = select_page(vec![]);
        let reads = node_reads(&page.document, &page.tree, &page.spec);
        let frame = A11yFrame {
            tree: &page.tree,
            reads: &reads,
            scale: 1.0,
            ids: Rc::default(),
        };
        let mut members = select_members(&frame, page.id("select"));

        drop_drawn(&mut members, &HashMap::from([(page.id("option1"), 0)]));

        let group: Vec<_> = members[0].children.iter().map(|member| member.id).collect();
        assert_eq!(group, [page.id("option2")]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::plain(false, Some("one"))]
    #[case::live_region(true, None)]
    fn the_shown_label_is_the_value_unless_the_select_announces(
        _: &mut TestAppContext,
        announces: bool,
        want: Option<&'static str>,
    ) {
        let got = node_value(Some("one".to_owned()), announces);

        assert_eq!(got.as_deref(), want);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::highlighted(Some("option3"))]
    #[case::closed(None)]
    fn the_highlighted_option_is_the_active_descendant(
        _: &mut TestAppContext,
        highlighted: Option<&'static str>,
    ) {
        let page = select_page(vec![]);

        let got = select_nodes(&page, true, highlighted.map(|name| page.id(name)));

        assert_eq!(got.active, highlighted.map(|name| platform(&page, name)));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::combobox(vec![], Some("one"))]
    #[case::listbox(vec![("multiple", "")], None)]
    fn only_a_combobox_select_reads_a_value(
        _: &mut TestAppContext,
        attributes: Vec<(&'static str, &'static str)>,
        want: Option<&'static str>,
    ) {
        let page = select_page(attributes);

        let reads = node_reads(&page.document, &page.tree, &page.spec);

        let (_, _, select) = &reads[&page.id("select")];
        assert_eq!(select.as_ref().unwrap().value.as_deref(), want);
    }

    /// A page where the `select` owns `selectb`, in either tree order.
    fn owning_page(owner_first: bool) -> Page {
        let option = |name| Element(name, vec![], vec![]);
        let owner = Element(
            "select",
            vec![("aria-owns", "selectb")],
            vec![option("option1")],
        );
        let other = Element("selectb", vec![], vec![option("option2")]);
        page(&if owner_first {
            [owner, other]
        } else {
            [other, owner]
        })
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::owner_first(true)]
    #[case::owned_first(false)]
    fn an_owned_select_keeps_its_own_read(_: &mut TestAppContext, #[case] owner_first: bool) {
        let page = owning_page(owner_first);

        let reads = node_reads(&page.document, &page.tree, &page.spec);

        assert!(reads[&page.id("selectb")].2.is_some());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::owner_first(true)]
    #[case::owned_first(false)]
    fn an_owner_lists_no_option_of_an_owned_select(
        _: &mut TestAppContext,
        #[case] owner_first: bool,
    ) {
        let page = owning_page(owner_first);
        let reads = node_reads(&page.document, &page.tree, &page.spec);
        let frame = A11yFrame {
            tree: &page.tree,
            reads: &reads,
            scale: 1.0,
            ids: Rc::default(),
        };

        let got = select_members(&frame, page.id("select"));

        let got: Vec<NodeId> = got.iter().map(|member| member.id).collect();
        assert_eq!(got, [page.id("option1")]);
    }
}
