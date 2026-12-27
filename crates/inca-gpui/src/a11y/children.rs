// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The children of a platform node. `gpui` parents a node to its nearest drawn ancestor with one,
//! and the accessibility tree may give it another parent, so the nodes' children lists are edited.

use std::collections::{HashMap, HashSet};

use gpui::accesskit;
use inca_document::{AccessibilityTree, Content};
use inca_node::tree::NodeId;
use inca_style::spec::ElementSpec;

use super::role::node_role;
use super::select::OptionClick;

/// The platform ids of the nodes that a frame moved and of the active descendant, for the next
/// frame. A window keeps one.
#[derive(Debug, Default)]
pub struct PlatformIds(HashMap<NodeId, accesskit::NodeId>);

/// Whether `node` gets a platform node. An empty text is not drawn, so it gets none.
fn is_platform(tree: &AccessibilityTree, node: NodeId) -> bool {
    match tree.node(node).map(|entry| &entry.content) {
        Some(Content::Element(data)) => node_role(tree, node, data).is_some(),
        Some(Content::Text(text)) => !text.is_empty(),
        None => false,
    }
}

/// The nearest node above `node` in the accessibility tree that has a platform node, `None` for
/// the window root.
fn platform_parent(tree: &AccessibilityTree, node: NodeId) -> Option<NodeId> {
    let parent = tree.node(node)?.parent?;
    if is_platform(tree, parent) {
        Some(parent)
    } else {
        platform_parent(tree, parent)
    }
}

/// The platform children of `node`, in the order of the accessibility tree. A child without a
/// platform node gives its own in its place.
pub(super) fn platform_children(tree: &AccessibilityTree, node: NodeId) -> Vec<NodeId> {
    let Some(entry) = tree.node(node) else {
        return Vec::new();
    };
    entry
        .children
        .iter()
        .flat_map(|&child| {
            if is_platform(tree, child) {
                vec![child]
            } else {
                platform_children(tree, child)
            }
        })
        .collect()
}

/// The nodes that `gpui` pushes under the platform node of `spec`, in drawn order.
pub(super) fn pushed_children(spec: &ElementSpec, tree: &AccessibilityTree) -> Vec<NodeId> {
    spec.children
        .iter()
        .flat_map(|child| {
            if is_platform(tree, child.id) {
                vec![child.id]
            } else {
                pushed_children(child, tree)
            }
        })
        .collect()
}

/// What the closures of one frame share.
#[derive(Debug, Default)]
pub(crate) struct Links {
    /// The index of each platform node in the post-order of the drawn tree, the order in which
    /// their closures run.
    pub(super) order: HashMap<NodeId, usize>,
    /// The platform parent of each node that is drawn under another platform node.
    moved: HashMap<NodeId, NodeId>,
    /// The id that the host of a moved node learned.
    learned: HashMap<NodeId, accesskit::NodeId>,
    /// The moved nodes whose host could tell no id apart.
    unlearned: HashSet<NodeId>,
    /// The id that the platform parent of a moved node listed.
    listed: HashMap<NodeId, accesskit::NodeId>,
    /// The moved nodes that their host took off its list.
    dropped: Vec<NodeId>,
    /// Whether a moved node has to wait for another frame.
    waiting: bool,
    /// The active descendant of the focused node.
    active: Option<NodeId>,
    /// The active descendant that the focused node asked about, with the id it gave. `None` while
    /// the focused node has not run.
    claimed: Option<(NodeId, Option<accesskit::NodeId>)>,
    /// The listeners that the end of the frame registers for the options of the `select`s.
    pub(super) clicks: Vec<(accesskit::NodeId, OptionClick)>,
}

impl Links {
    pub(crate) fn new(root: &ElementSpec, tree: &AccessibilityTree) -> Self {
        let mut links = Self {
            active: tree.active_descendant(),
            ..Self::default()
        };
        links.walk(root, tree, None);
        links
    }

    fn walk(&mut self, spec: &ElementSpec, tree: &AccessibilityTree, host: Option<NodeId>) {
        let platform = is_platform(tree, spec.id);
        let below = if platform { Some(spec.id) } else { host };
        for child in &spec.children {
            self.walk(child, tree, below);
        }
        if !platform {
            return;
        }
        self.order.insert(spec.id, self.order.len());
        if let (Some(host), Some(parent)) = (host, platform_parent(tree, spec.id))
            && host != parent
        {
            self.moved.insert(spec.id, parent);
        }
    }

    /// The id of the active descendant, for the platform node of the focused node. A target that
    /// is drawn later has the id of the frame before.
    pub(super) fn claim_active(&mut self, ids: &PlatformIds) -> Option<accesskit::NodeId> {
        let target = self.active?;
        let id = self
            .learned
            .get(&target)
            .or_else(|| ids.0.get(&target))
            .copied();
        self.claimed = Some((target, id));
        id
    }

    /// Keeps the learned ids of this frame in `ids` and returns whether a node waits for another
    /// frame. Called once every closure has run.
    pub(super) fn finish(&self, ids: &mut PlatformIds) -> bool {
        debug_assert!(
            self.dropped
                .iter()
                .all(|node| self.listed.get(node) == self.learned.get(node)),
            "a dropped accessibility node is listed by no parent"
        );
        ids.0.clone_from(&self.learned);
        let unclaimed = self.claimed.is_some_and(|(target, id)| {
            !self.unlearned.contains(&target) && self.learned.get(&target) != id.as_ref()
        });
        self.waiting || unclaimed
    }
}

/// The children list of the platform node of `host`. `listed` is what `gpui` gave it for the nodes
/// `pushed` under it, and `expected` its platform children.
pub(super) fn arrange(
    listed: &[accesskit::NodeId],
    host: NodeId,
    pushed: &[NodeId],
    expected: &[NodeId],
    links: &mut Links,
    ids: &PlatformIds,
) -> Vec<accesskit::NodeId> {
    // `gpui` refused a push, so no id can be told apart.
    if listed.len() != pushed.len() {
        links.unlearned.extend(
            pushed
                .iter()
                .filter(|&node| links.moved.contains_key(node) || links.active == Some(*node)),
        );
        // A parent that ran first listed the kept id of a node that is still here.
        let mut children: Vec<_> = listed
            .iter()
            .copied()
            .filter(|id| !links.listed.values().any(|other| other == id))
            .collect();
        children.extend(adopt(expected, links, ids).into_iter().map(|(_, id)| id));
        return children;
    }
    let mut here = HashMap::new();
    for (&node, &id) in pushed.iter().zip(listed) {
        if links.active == Some(node) {
            links.learned.insert(node, id);
        }
        let Some(parent) = links.moved.get(&node) else {
            here.insert(node, id);
            continue;
        };
        let later = links.order.get(parent) > links.order.get(&host);
        links.learned.insert(node, id);
        if later || links.listed.get(&node) == Some(&id) {
            links.dropped.push(node);
        } else {
            // A new node that no list holds makes the adapter panic.
            here.insert(node, id);
            links.waiting = true;
        }
    }
    here.extend(adopt(expected, links, ids));
    expected
        .iter()
        .chain(pushed)
        .filter_map(|node| here.remove(node))
        .collect()
}

/// The moved nodes among `expected`, with the ids that their platform parent lists.
fn adopt(
    expected: &[NodeId],
    links: &mut Links,
    ids: &PlatformIds,
) -> Vec<(NodeId, accesskit::NodeId)> {
    let mut adopted = Vec::new();
    for &node in expected {
        // A host that learned no id keeps the node, so a kept id would list it twice.
        if !links.moved.contains_key(&node) || links.unlearned.contains(&node) {
            continue;
        }
        match links.learned.get(&node).or_else(|| ids.0.get(&node)) {
            Some(&id) => {
                links.listed.insert(node, id);
                adopted.push((node, id));
            }
            None => links.waiting = true,
        }
    }
    adopted
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::accesskit::NodeId as PlatformId;
    use inca_node::tree::NodeId;

    use super::{Links, PlatformIds, arrange, platform_children, pushed_children};
    use crate::a11y::tests::{Element, Page, page};

    fn id(n: u64) -> PlatformId {
        PlatformId(n)
    }

    /// What the closure of `node` gives it when `gpui` listed `listed` for its pushed nodes.
    fn run(
        page: &Page,
        node: &str,
        listed: &[u64],
        links: &mut Links,
        ids: &PlatformIds,
    ) -> Vec<PlatformId> {
        let listed: Vec<_> = listed.iter().copied().map(id).collect();
        arrange(
            &listed,
            page.id(node),
            &pushed_children(page.spec_of(node), &page.tree),
            &platform_children(&page.tree, page.id(node)),
            links,
            ids,
        )
    }

    /// A `listbox` that owns an option drawn under a `nav`, with the listbox before or after it.
    fn owned(listbox_first: bool) -> Page {
        let listbox = Element(
            "listbox",
            vec![("role", "listbox"), ("aria-owns", "option")],
            vec![],
        );
        let nav = Element(
            "nav",
            vec![("role", "navigation")],
            vec![Element("option", vec![("role", "option")], vec![])],
        );
        page(&if listbox_first {
            [listbox, nav]
        } else {
            [nav, listbox]
        })
    }

    /// `page` with the focus on `name`.
    fn focused(mut page: Page, name: &str) -> Page {
        let id = page.id(name);
        page.document.set_attribute(id, "tabindex", "0").unwrap();
        page.document.request_focus(id, false);
        let _ = page.document.plan_focus_frame();
        page.tree = page.document.accessibility_tree();
        page
    }

    #[test]
    fn a_focused_owner_before_the_host_of_its_active_descendant_waits_for_the_id() {
        let page = focused(
            page(&[
                Element(
                    "listbox",
                    vec![
                        ("role", "listbox"),
                        ("aria-owns", "option"),
                        ("aria-activedescendant", "option"),
                    ],
                    vec![],
                ),
                Element(
                    "nav",
                    vec![("role", "navigation")],
                    vec![Element("option", vec![("role", "option")], vec![])],
                ),
            ]),
            "listbox",
        );
        let mut ids = PlatformIds::default();

        let mut links = page.links();
        run(&page, "listbox", &[], &mut links, &ids);
        assert_eq!(links.claim_active(&ids), None);
        run(&page, "nav", &[9], &mut links, &ids);
        assert!(links.finish(&mut ids));

        let mut links = page.links();
        run(&page, "listbox", &[], &mut links, &ids);
        assert_eq!(links.claim_active(&ids), Some(id(9)));
        run(&page, "nav", &[9], &mut links, &ids);
        assert!(!links.finish(&mut ids));
    }

    #[test]
    fn the_active_descendant_of_a_controlled_list_is_claimed_with_its_drawn_id() {
        let page = focused(
            page(&[
                Element(
                    "list",
                    vec![("role", "listbox")],
                    vec![Element("option", vec![("role", "option")], vec![])],
                ),
                Element(
                    "combobox",
                    vec![
                        ("role", "combobox"),
                        ("aria-controls", "list"),
                        ("aria-activedescendant", "option"),
                    ],
                    vec![],
                ),
            ]),
            "combobox",
        );
        let mut ids = PlatformIds::default();
        let mut links = page.links();

        run(&page, "list", &[9], &mut links, &ids);

        assert_eq!(links.claim_active(&ids), Some(id(9)));
        assert!(!links.finish(&mut ids));
    }

    #[test]
    fn an_active_descendant_whose_host_had_a_refused_push_waits_for_no_frame() {
        let page = focused(
            page(&[Element(
                "listbox",
                vec![("role", "listbox"), ("aria-activedescendant", "option")],
                vec![Element("option", vec![("role", "option")], vec![])],
            )]),
            "listbox",
        );
        let mut ids = PlatformIds::default();
        let mut links = page.links();

        run(&page, "listbox", &[], &mut links, &ids);

        assert!(!links.finish(&mut ids));
    }

    #[test]
    fn a_focused_node_that_is_not_drawn_waits_for_no_frame() {
        let page = focused(
            page(&[Element(
                "listbox",
                vec![("role", "listbox"), ("aria-activedescendant", "option")],
                vec![Element("option", vec![("role", "option")], vec![])],
            )]),
            "listbox",
        );
        let mut links = page.links();
        let mut ids = PlatformIds::default();

        run(&page, "listbox", &[9], &mut links, &ids);

        assert!(!links.finish(&mut ids));
    }

    #[test]
    fn platform_children_are_the_dom_ones_then_the_owned_ones_through_a_bare_child() {
        let page = page(&[
            Element(
                "list",
                vec![("role", "listbox"), ("aria-owns", "b a")],
                vec![Element("own", vec![("role", "option")], vec![])],
            ),
            Element("a", vec![("role", "option")], vec![]),
            Element(
                "bare",
                vec![],
                vec![Element("b", vec![("role", "option")], vec![])],
            ),
        ]);

        let got = platform_children(&page.tree, page.id("list"));

        assert_eq!(got, ["own", "b", "a"].map(|name| page.id(name)));
    }

    #[test]
    fn pushed_children_are_the_nearest_drawn_ones_without_an_excluded_subtree() {
        let page = page(&[Element(
            "top",
            vec![("role", "group")],
            vec![
                Element(
                    "bare",
                    vec![],
                    vec![Element(
                        "a",
                        vec![("role", "group")],
                        vec![Element("deep", vec![("role", "group")], vec![])],
                    )],
                ),
                Element(
                    "hidden",
                    vec![("aria-hidden", "true")],
                    vec![Element("out", vec![("role", "group")], vec![])],
                ),
                Element("b", vec![("role", "group")], vec![]),
            ],
        )]);

        let got = pushed_children(page.spec_of("top"), &page.tree);

        assert_eq!(got, ["a", "b"].map(|name| page.id(name)));
    }

    #[test]
    fn lists_of_different_lengths_learn_and_move_nothing() {
        let page = owned(true);
        let mut links = page.links();

        let got = run(&page, "nav", &[1, 2], &mut links, &PlatformIds::default());

        assert_eq!(got, [id(1), id(2)]);
        assert!(links.learned.is_empty());
    }

    #[test]
    fn a_host_with_a_refused_push_drops_a_node_that_its_parent_listed() {
        let page = owned(true);
        let mut links = page.links();
        let mut ids = PlatformIds::default();
        ids.0.insert(page.id("option"), id(9));

        run(&page, "listbox", &[], &mut links, &ids);

        assert_eq!(run(&page, "nav", &[9, 7], &mut links, &ids), [id(7)]);
    }

    #[test]
    fn a_parent_lists_no_kept_id_of_a_node_whose_host_had_a_refused_push() {
        let page = owned(false);
        let mut links = page.links();
        let mut ids = PlatformIds::default();
        ids.0.insert(page.id("option"), id(9));

        run(&page, "nav", &[9, 7], &mut links, &ids);

        assert_eq!(run(&page, "listbox", &[], &mut links, &ids), []);
        assert!(!links.waiting);
    }

    #[test]
    fn a_parent_with_a_refused_push_still_lists_its_moved_node() {
        let page = owned(false);
        let mut links = page.links();
        let ids = PlatformIds::default();

        run(&page, "nav", &[9], &mut links, &ids);

        assert_eq!(
            run(&page, "listbox", &[3], &mut links, &ids),
            [id(3), id(9)]
        );
    }

    #[test]
    fn a_host_drops_a_node_that_its_parent_listed_with_the_same_id() {
        let page = owned(true);
        let mut links = page.links();
        let mut ids = PlatformIds::default();
        ids.0.insert(page.id("option"), id(9));

        assert_eq!(run(&page, "listbox", &[], &mut links, &ids), [id(9)]);
        assert_eq!(run(&page, "nav", &[9], &mut links, &ids), []);
        assert!(!links.finish(&mut ids));
    }

    #[test]
    fn a_host_keeps_a_node_that_its_parent_listed_with_another_id() {
        let page = owned(true);
        let mut links = page.links();
        let mut ids = PlatformIds::default();
        ids.0.insert(page.id("option"), id(8));

        run(&page, "listbox", &[], &mut links, &ids);

        assert_eq!(run(&page, "nav", &[9], &mut links, &ids), [id(9)]);
        assert!(links.finish(&mut ids));
    }

    #[test]
    fn closures_run_in_the_post_order_of_the_drawn_tree() {
        let page = page(&[
            Element(
                "a",
                vec![("role", "group")],
                vec![Element("a1", vec![("role", "group")], vec![])],
            ),
            Element("b", vec![("role", "group")], vec![]),
            Element(
                "gone",
                vec![("role", "group"), ("aria-hidden", "true")],
                vec![],
            ),
        ]);
        let links = page.links();
        let order = |name: &str| links.order.get(&page.id(name)).copied();

        assert!(order("a1") < order("a") && order("a") < order("b"));
        assert_eq!(order("gone"), None);
    }

    #[test]
    fn a_host_before_its_parent_drops_the_node_and_the_parent_lists_the_learned_id() {
        let page = owned(false);
        let mut links = page.links();
        let mut ids = PlatformIds::default();

        assert_eq!(run(&page, "nav", &[9], &mut links, &ids), []);
        assert_eq!(run(&page, "listbox", &[], &mut links, &ids), [id(9)]);
        assert!(!links.finish(&mut ids));
    }

    #[test]
    fn a_host_keeps_a_node_whose_parent_is_not_drawn() {
        let page = owned(false);
        let mut links = page.links();
        links.order.remove(&page.id("listbox"));

        let got = run(&page, "nav", &[9], &mut links, &PlatformIds::default());

        assert_eq!(got, [id(9)]);
        assert!(links.waiting);
    }

    #[test]
    fn a_parent_without_an_id_lists_nothing_and_the_host_keeps_the_node() {
        let page = owned(true);
        let mut links = page.links();
        let ids = PlatformIds::default();

        assert_eq!(run(&page, "listbox", &[], &mut links, &ids), []);
        assert!(links.waiting);
        assert_eq!(run(&page, "nav", &[9], &mut links, &ids), [id(9)]);
    }

    #[test]
    fn a_node_lifted_through_an_owned_element_moves_with_it() {
        let page = page(&[
            Element(
                "list",
                vec![("role", "group"), ("aria-owns", "bare")],
                vec![],
            ),
            Element(
                "host",
                vec![("role", "group")],
                vec![Element(
                    "bare",
                    vec![("role", "presentation")],
                    vec![Element("lifted", vec![("role", "group")], vec![])],
                )],
            ),
        ]);

        let links = page.links();

        assert_eq!(links.moved.get(&page.id("lifted")), Some(&page.id("list")));
    }

    #[test]
    fn a_node_owned_past_a_presentational_owner_moves_to_the_document_element() {
        let page = page(&[
            Element("img", vec![("alt", ""), ("aria-owns", "x")], vec![]),
            Element(
                "nav",
                vec![("role", "navigation")],
                vec![Element("x", vec![("role", "button")], vec![])],
            ),
        ]);

        assert_eq!(
            platform_children(&page.tree, page.id("nav")),
            [] as [NodeId; 0]
        );
        let top = page.document.tree().document_element().unwrap();
        assert_eq!(page.links().moved.get(&page.id("x")), Some(&top));
    }

    #[test]
    fn a_node_drawn_under_the_document_element_is_listed_by_its_owner() {
        let page = page(&[
            Element(
                "list",
                vec![("role", "listbox"), ("aria-owns", "x")],
                vec![],
            ),
            Element("x", vec![("role", "option")], vec![]),
        ]);
        let mut links = page.links();
        let mut ids = PlatformIds::default();
        ids.0.insert(page.id("x"), id(9));

        let got = run(&page, "list", &[], &mut links, &ids);

        assert_eq!(got, [id(9)]);
        assert!(!links.waiting);
    }

    #[test]
    fn a_frame_keeps_only_its_own_moved_ids() {
        let page = owned(false);
        let mut links = page.links();
        let mut ids = PlatformIds::default();
        ids.0.insert(NodeId::MAX, id(1));
        run(&page, "nav", &[9], &mut links, &ids);
        run(&page, "listbox", &[], &mut links, &ids);

        links.finish(&mut ids);

        assert_eq!(
            ids.0.into_iter().collect::<Vec<_>>(),
            [(page.id("option"), id(9))]
        );
    }

    #[test]
    #[should_panic(expected = "listed by no parent")]
    fn a_dropped_node_that_no_parent_listed_fails_the_frame() {
        let page = owned(false);
        let mut links = page.links();
        let mut ids = PlatformIds::default();
        run(&page, "nav", &[9], &mut links, &ids);

        links.finish(&mut ids);
    }
}
