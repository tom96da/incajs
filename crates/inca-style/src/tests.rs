// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Test helpers that the tests of several modules share.

#![allow(clippy::unwrap_used)]

use crate::StyleCache;
use crate::selector::{MatchFocus, closest_selector, matches_selector};
use crate::set_style;
use crate::spec::*;
use inca_node::OverflowSpec;
use inca_node::tree::{AttributeValue, NodeId, VirtualTree};

/// A tree under construction: `root`, a `div`, is the element of a declared `#document`. Every
/// node an `add` call makes gets an `id` attribute of `name`.
pub(crate) struct Fixture {
    pub(crate) tree: VirtualTree,
    pub(crate) cache: StyleCache,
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
        let f = Fixture {
            tree,
            cache: StyleCache::new(),
            root,
        };
        (f, document)
    }

    pub(crate) fn add(&mut self, parent: NodeId, tag: &str, name: &str) -> NodeId {
        let node = self.tree.create_node(tag).unwrap();
        self.tree.append_child(parent, node).unwrap();
        self.tree.set_attribute(node, "id", name).unwrap();
        node
    }

    pub(crate) fn attr(&mut self, node: NodeId, key: &str, value: impl Into<AttributeValue>) {
        self.tree.set_attribute(node, key, value).unwrap();
    }

    /// A `<style>` element under the root that holds `css`, and its text node.
    pub(crate) fn sheet(&mut self, css: &str) -> (NodeId, NodeId) {
        let style = self.add(self.root, "style", "sheet");
        let text_node = self.tree.create_node("#text").unwrap();
        self.tree.set_data(text_node, css).unwrap();
        self.tree.append_child(style, text_node).unwrap();
        (style, text_node)
    }

    /// A `div` under the root with `name` as its id and its class.
    pub(crate) fn boxed(&mut self, name: &str) -> NodeId {
        let node = self.add(self.root, "div", name);
        self.attr(node, "class", name);
        node
    }

    pub(crate) fn computed(&self, node: NodeId, key: &str) -> Option<AttributeValue> {
        self.cache
            .computed_style(&self.tree, node)
            .get(key)
            .cloned()
    }

    pub(crate) fn matches(&self, node: NodeId, selector: &str) -> bool {
        matches_selector(&self.tree, node, selector, MatchFocus::Drawn).unwrap()
    }

    pub(crate) fn closest(&self, node: NodeId, selector: &str) -> Option<NodeId> {
        closest_selector(&self.tree, node, selector, MatchFocus::Drawn).unwrap()
    }
}

/// `root > main > (p1, p2)` and `root > foot`, with the attributes the selector rows read.
pub(crate) struct Page {
    pub(crate) f: Fixture,
    pub(crate) main: NodeId,
    pub(crate) p1: NodeId,
    pub(crate) p2: NodeId,
    pub(crate) p3: NodeId,
    pub(crate) foot: NodeId,
}

pub(crate) fn page() -> Page {
    let mut f = Fixture::new();
    let main = f.add(f.root, "section", "main");
    f.attr(main, "class", "card");
    f.attr(main, "data-k", "ab-cd ef");
    let p1 = f.add(main, "p", "p1");
    let p2 = f.add(main, "span", "p2");
    let p3 = f.add(main, "p", "p3");
    let foot = f.add(f.root, "footer", "foot");
    Page {
        f,
        main,
        p1,
        p2,
        p3,
        foot,
    }
}

impl Page {
    pub(crate) fn node(&self, name: &str) -> NodeId {
        match name {
            "root" => self.f.root,
            "main" => self.main,
            "p1" => self.p1,
            "p2" => self.p2,
            "p3" => self.p3,
            _ => self.foot,
        }
    }
}

/// `parent > [comment, text node, a, b]`.
pub(crate) struct Mixed {
    pub(crate) f: Fixture,
    pub(crate) parent: NodeId,
    pub(crate) comment: NodeId,
    pub(crate) a: NodeId,
    pub(crate) text_node: NodeId,
    pub(crate) b: NodeId,
}

pub(crate) fn mixed() -> Mixed {
    let mut f = Fixture::new();
    let parent = f.add(f.root, "div", "parent");
    let comment = f.add(parent, "#comment", "comment");
    let text_node = f.add(parent, "#text", "te");
    f.tree.set_data(text_node, "t").unwrap();
    let a = f.add(parent, "span", "a");
    let b = f.add(parent, "span", "b");
    Mixed {
        f,
        parent,
        comment,
        a,
        text_node,
        b,
    }
}

pub(crate) fn num(n: f64) -> AttributeValue {
    AttributeValue::Number(n)
}

pub(crate) fn text(s: &str) -> AttributeValue {
    AttributeValue::String(s.to_owned())
}

pub(crate) fn style_of(props: &[(&str, AttributeValue)]) -> StyleSpec {
    let mut tree = VirtualTree::new();
    let id = tree.create_node("div").unwrap();
    for (key, value) in props {
        set_style(&mut tree, id, *key, value.clone()).unwrap();
    }
    build_spec(&tree, &StyleCache::new(), id).unwrap().style
}

/// The style a node gets from `props`, and what [`style_warning`] says
/// about each prop, in order.
pub(crate) fn style_and_warnings(props: &[(&str, AttributeValue)]) -> (StyleSpec, Vec<String>) {
    let mut tree = VirtualTree::new();
    let id = tree.create_node("div").unwrap();
    for (key, value) in props {
        set_style(&mut tree, id, *key, value.clone()).unwrap();
    }
    let warnings = props
        .iter()
        .filter_map(|(key, value)| style_warning(key, value))
        .collect();
    (
        build_spec(&tree, &StyleCache::new(), id).unwrap().style,
        warnings,
    )
}

pub(crate) fn sides<T: Copy>(edges: EdgesSpec<T>) -> [Option<T>; 4] {
    [edges.top, edges.right, edges.bottom, edges.left]
}

pub(crate) fn overflow_of(props: &[(&str, &str)]) -> (Option<OverflowSpec>, Option<OverflowSpec>) {
    let mut tree = VirtualTree::new();
    let id = tree.create_node("div").unwrap();
    for (key, value) in props {
        set_style(&mut tree, id, *key, *value).unwrap();
    }
    let style = build_spec(&tree, &StyleCache::new(), id).unwrap().style;
    (style.overflow_x, style.overflow_y)
}

/// The HTML namespace.
pub(crate) const HTML: &str = "http://www.w3.org/1999/xhtml";

/// The SVG namespace.
pub(crate) const SVG: &str = "http://www.w3.org/2000/svg";

/// A declared `#document` with `html > body`. Returns the tree with `[html, body]`.
pub(crate) fn html_and_body() -> (VirtualTree, [NodeId; 2]) {
    let mut tree = VirtualTree::new();
    let document = tree.create_node("#document").unwrap();
    tree.set_document(document);
    let html = tree.create_node("html").unwrap();
    let body = tree.create_node("body").unwrap();
    tree.append_child(document, html).unwrap();
    tree.append_child(html, body).unwrap();
    (tree, [html, body])
}

/// A tree node of `tag`.
pub(crate) fn node(tree: &mut VirtualTree, tag: &str) -> NodeId {
    tree.create_node(tag).unwrap()
}

/// A node with `name` as its class under the root of `f`.
pub(crate) fn classed(f: &mut Fixture, name: &str) -> NodeId {
    let node = f.add(f.root, "div", name);
    f.attr(node, "class", name);
    node
}

pub(crate) fn block(props: &[(&str, AttributeValue)]) -> (VirtualTree, inca_node::NodeId) {
    let mut tree = VirtualTree::new();
    let id = tree.create_node("div").unwrap();
    for (key, value) in props {
        crate::set_style(&mut tree, id, *key, value.clone()).unwrap();
    }
    (tree, id)
}

pub(crate) fn entry(tree: &VirtualTree, id: inca_node::NodeId) -> Option<String> {
    tree.get(id)
        .unwrap()
        .attributes()
        .get("style")
        .map(AttributeValue::text)
}

pub(crate) fn attribute_keys(tree: &VirtualTree, node: inca_node::NodeId) -> Vec<&str> {
    tree.get(node)
        .unwrap()
        .attributes()
        .keys()
        .map(String::as_str)
        .collect()
}

pub(crate) fn block_with_no_declaration_keys() -> (VirtualTree, inca_node::NodeId) {
    block(&[
        ("not_a_key", num(1.0)),
        ("height", AttributeValue::Bool(true)),
        ("width", num(5.0)),
    ])
}
