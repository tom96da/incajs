// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Test helpers that the tests of several modules share.

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;

use crate::ParsedHtml;
use crate::tree::{
    COMMENT_TAG, DOCUMENT_TAG, InsertArg, Inserted, NodeId, NodeKind, Placement, TEXT_TAG,
    TreeError, VirtualTree,
};

/// `p` holds `a, b, c, d` and `x` holds `y`, both under the root. The other nodes have no
/// parent, and `doc` holds `r`. `id` finds a node by its name.
pub(crate) struct Scene {
    pub(crate) tree: VirtualTree,
    ids: HashMap<&'static str, NodeId>,
}

impl Scene {
    pub(crate) fn id(&self, name: &str) -> NodeId {
        self.ids[name]
    }

    pub(crate) fn names(&self, name: &str) -> Vec<String> {
        names(&self.tree, self.id(name))
    }

    pub(crate) fn run(
        &mut self,
        target: &str,
        placement: Placement,
        nodes: &[InsertArg],
    ) -> Result<Option<Inserted>, TreeError> {
        run(&mut self.tree, self.ids[target], placement, nodes)
    }
}

/// A parentless node of `tag` with the `id` attribute `name`.
pub(crate) fn named(tree: &mut VirtualTree, tag: &str, name: &str) -> NodeId {
    let id = tree.create_node(tag).unwrap();
    tree.set_attribute(id, "id", name).unwrap();
    id
}

pub(crate) fn scene() -> Scene {
    let mut f = Fixture::new();
    let mut ids = HashMap::new();
    for (name, parent) in [("p", f.root), ("x", f.root)] {
        ids.insert(name, f.add(parent, "div", name));
    }
    for name in ["a", "b", "c", "d"] {
        ids.insert(name, f.add(ids["p"], "span", name));
    }
    ids.insert("y", f.add(ids["x"], "span", "y"));
    let mut tree = f.tree;
    for (name, tag) in [
        ("e", "div"),
        ("txt", TEXT_TAG),
        ("k", COMMENT_TAG),
        ("doc", DOCUMENT_TAG),
        ("r", "div"),
    ] {
        ids.insert(name, named(&mut tree, tag, name));
    }
    tree.set_data(ids["txt"], "t").unwrap();
    tree.append_child(ids["doc"], ids["r"]).unwrap();
    Scene { tree, ids }
}

pub(crate) type Call = fn(&Scene) -> (NodeId, Placement, Vec<InsertArg>);

pub(crate) fn arg(s: &Scene, name: &str) -> InsertArg {
    InsertArg::Node(s.id(name))
}

pub(crate) fn n(id: NodeId) -> InsertArg {
    InsertArg::Node(id)
}

pub(crate) fn t(text: &str) -> InsertArg {
    InsertArg::Text(text.to_string())
}

pub(crate) fn run(
    tree: &mut VirtualTree,
    target: NodeId,
    placement: Placement,
    nodes: &[InsertArg],
) -> Result<Option<Inserted>, TreeError> {
    match tree.plan_insertion(target, placement, nodes)? {
        Some(insertion) => tree.apply_insertion(insertion).map(Some),
        None => Ok(None),
    }
}

pub(crate) fn apply(s: &mut Scene, call: Call) -> Inserted {
    let (target, placement, nodes) = call(s);
    run(&mut s.tree, target, placement, &nodes)
        .unwrap()
        .unwrap()
}

pub(crate) fn label(tree: &VirtualTree, id: NodeId) -> String {
    let node = tree.get(id).unwrap();
    if node.kind() == NodeKind::Text {
        format!("#t:{}", node.data())
    } else {
        node.attributes()["id"].text()
    }
}

pub(crate) fn labels(tree: &VirtualTree, ids: &[NodeId]) -> Vec<String> {
    ids.iter().map(|&id| label(tree, id)).collect()
}

pub(crate) fn names(tree: &VirtualTree, id: NodeId) -> Vec<String> {
    labels(tree, &children(tree, id))
}

/// The next id and the parent and children of every node.
pub(crate) type Links = (NodeId, Vec<(NodeId, Option<NodeId>, Vec<NodeId>)>);

pub(crate) fn links(tree: &VirtualTree) -> Links {
    let mut nodes: Vec<_> = tree
        .node_ids()
        .filter_map(|id| tree.get(id))
        .map(|node| (node.id(), node.parent(), node.children().to_vec()))
        .collect();
    nodes.sort();
    (tree.peek_next_id(), nodes)
}

/// A tree under construction: `root`, a `div`, is the element of a declared `#document`. Every
/// node an `add` call makes gets an `id` attribute of `name`.
pub(crate) struct Fixture {
    pub(crate) tree: VirtualTree,
    pub(crate) root: NodeId,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        Self::with_document().0
    }

    /// A new fixture with its document.
    pub(crate) fn with_document() -> (Self, NodeId) {
        let mut tree = VirtualTree::new();
        let document = tree.create_node("#document").unwrap();
        tree.set_document(document);
        let root = tree.create_node("div").unwrap();
        tree.set_attribute(root, "id", "root").unwrap();
        tree.append_child(document, root).unwrap();
        (Fixture { tree, root }, document)
    }

    pub(crate) fn add(&mut self, parent: NodeId, tag: &str, name: &str) -> NodeId {
        let node = self.tree.create_node(tag).unwrap();
        self.tree.append_child(parent, node).unwrap();
        self.tree.set_attribute(node, "id", name).unwrap();
        node
    }
}

/// The HTML namespace.
pub(crate) const HTML: &str = "http://www.w3.org/1999/xhtml";

/// The SVG namespace.
pub(crate) const SVG: &str = "http://www.w3.org/2000/svg";

/// The `MathML` namespace.
pub(crate) const MATHML: &str = "http://www.w3.org/1998/Math/MathML";

/// A tree node of `tag`.
pub(crate) fn node(tree: &mut VirtualTree, tag: &str) -> NodeId {
    tree.create_node(tag).unwrap()
}

/// A `div` parent with `count` `span` children.
pub(crate) fn family(tree: &mut VirtualTree, count: usize) -> (NodeId, Vec<NodeId>) {
    let parent = node(tree, "div");
    let kids = (0..count)
        .map(|_| {
            let kid = node(tree, "span");
            tree.append_child(parent, kid).unwrap();
            kid
        })
        .collect();
    (parent, kids)
}

pub(crate) fn children(tree: &VirtualTree, id: NodeId) -> Vec<NodeId> {
    tree.get(id).unwrap().children().to_vec()
}

pub(crate) fn not_a_child(parent: NodeId, child: NodeId) -> crate::tree::TreeError {
    crate::tree::TreeError::NotAChild { parent, child }
}

/// `tag[class=a, tabindex=1, width=4] > (span > #text "hi", #text "t")`.
pub(crate) fn sample(tree: &mut VirtualTree, tag: &str) -> NodeId {
    let root = node(tree, tag);
    tree.set_attribute(root, "class", "a").unwrap();
    tree.set_attribute(root, "tabindex", 1.0).unwrap();
    let styled = tree.node_mut(root).unwrap();
    styled.style_props.insert("width".into(), 4.0.into());
    styled
        .attributes
        .insert("style".into(), "width: 4px;".into());
    let span = node(tree, "span");
    let inner = node(tree, TEXT_TAG);
    tree.set_data(inner, "hi").unwrap();
    let tail = node(tree, TEXT_TAG);
    tree.set_data(tail, "t").unwrap();
    tree.append_child(root, span).unwrap();
    tree.append_child(span, inner).unwrap();
    tree.append_child(root, tail).unwrap();
    root
}

pub(crate) fn parsed(context: Option<&str>, markup: &str) -> (VirtualTree, ParsedHtml) {
    let mut tree = VirtualTree::new();
    let context = context.map(|tag| node(&mut tree, tag));
    let html = tree.parse_html(context, markup).unwrap();
    (tree, html)
}

/// The nodes below `id` as text: `tag[key=value](children)`, `"text"`, `<!--comment-->` and
/// `template{content}`.
#[allow(clippy::format_push_string)]
pub(crate) fn shape(tree: &VirtualTree, id: NodeId) -> String {
    let node = tree.get(id).unwrap();
    match node.kind() {
        NodeKind::Text => return format!("{:?}", node.data()),
        NodeKind::Comment => return format!("<!--{}-->", node.data()),
        _ => {}
    }
    let mut text = if node.kind() == NodeKind::Fragment {
        String::new()
    } else {
        node.local_name().to_owned()
    };
    if let Some(content) = tree.template_content(id) {
        text.push_str(&format!("{{{}}}", children_shape(tree, content)));
    }
    if !node.children().is_empty() {
        text.push_str(&format!("({})", children_shape(tree, id)));
    }
    text
}

/// The nodes under `id`, separated by spaces.
pub(crate) fn children_shape(tree: &VirtualTree, id: NodeId) -> String {
    let children = tree.get(id).unwrap().children();
    let shapes: Vec<String> = children.iter().map(|&c| shape(tree, c)).collect();
    shapes.join(" ")
}

/// A tree parsed from markup, whose nodes `id` finds by their `id` attribute.
pub(crate) struct Page {
    pub(crate) tree: VirtualTree,
    root: NodeId,
}

pub(crate) fn page(markup: &str) -> Page {
    let (tree, html) = parsed(Some("div"), markup);
    Page {
        tree,
        root: html.fragment,
    }
}

impl Page {
    /// The first node in tree order whose `id` attribute is `id`.
    pub(crate) fn id(&self, id: &str) -> NodeId {
        self.tree
            .subtree_with_content(self.root)
            .into_iter()
            .find(|&node| {
                self.tree
                    .get(node)
                    .and_then(|node| node.attributes().get("id"))
                    .is_some_and(|value| value.text() == id)
            })
            .unwrap()
    }

    /// Sets the control value of `id`, as a user edit when `user_edit`.
    pub(crate) fn set(&mut self, id: &str, value: &str, user_edit: bool) {
        let node = self.id(id);
        self.tree.set_control_value(node, value, user_edit);
    }

    /// Whether `id` matches `:valid`, `None` when it is neither valid nor invalid.
    pub(crate) fn valid(&self, id: &str) -> Option<bool> {
        let node = self.id(id);
        (crate::form::is_valid(&self.tree, node) || crate::form::is_invalid(&self.tree, node))
            .then(|| crate::form::is_valid(&self.tree, node))
    }
}

/// Whether the control `x` of `markup` with `value` typed in it is `:valid`, `None` when it is
/// neither valid nor invalid.
pub(crate) fn typed(markup: &str, value: &str) -> Option<bool> {
    let mut page = page(markup);
    page.set("x", value, true);
    page.valid("x")
}
