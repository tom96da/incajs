// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The keys a rule index files a selector under and a node is looked up by.

use std::borrow::Cow;

use inca_node::tree::{NodeId, VirtualTree};
use selectors::parser::{Component, Selector, SelectorList};

use super::{Impl, Node};

/// What an element must carry for a selector to match it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Id(String),
    Class(String),
    /// A type name in lower case.
    Tag(String),
}

/// Keys of which an element that `selector` matches carries at least one. `None` when the last
/// compound names none.
pub(super) fn selector_keys(selector: &Selector<Impl>) -> Option<Vec<Key>> {
    let (mut id, mut class, mut tag) = (None, None, None);
    let mut lists = Vec::new();
    // `iter` stops at the first combinator, so it reads the last compound only.
    for component in selector.iter() {
        match component {
            Component::ID(name) => id = id.or(Some(name)),
            Component::Class(name) => class = class.or(Some(name)),
            Component::LocalName(name) => tag = Some(&name.lower_name),
            Component::Is(list) | Component::Where(list) => lists.push(list),
            _ => {}
        }
    }
    let own = id
        .map(|name| Key::Id(name.0.clone()))
        .or_else(|| class.map(|name| Key::Class(name.0.clone())))
        .or_else(|| tag.map(|name| Key::Tag(name.0.clone())));
    if let Some(key) = own {
        return Some(vec![key]);
    }
    lists.into_iter().find_map(list_keys)
}

/// Keys of which an element that `list` matches carries at least one. `None` when one selector of
/// the list has none.
pub(super) fn list_keys(list: &SelectorList<Impl>) -> Option<Vec<Key>> {
    let keys: Option<Vec<_>> = list.slice().iter().map(selector_keys).collect();
    keys.map(|keys| keys.concat())
}

/// The keys an element carries: its id, its classes and its local name.
pub(crate) struct NodeKeys<'t> {
    id: Option<Cow<'t, str>>,
    class: Option<Cow<'t, str>>,
    tag: Cow<'t, str>,
}

impl<'t> NodeKeys<'t> {
    /// `None` for a node that is not an element and for an unknown id.
    pub(crate) fn of(tree: &'t VirtualTree, id: NodeId) -> Option<Self> {
        let element = Node::of(tree, id)?;
        let name = element.node.local_name();
        Some(Self {
            id: element.attribute("id"),
            class: element.attribute("class"),
            tag: if name.bytes().any(|byte| byte.is_ascii_uppercase()) {
                Cow::Owned(name.to_ascii_lowercase())
            } else {
                Cow::Borrowed(name)
            },
        })
    }

    pub(crate) fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    pub(crate) fn classes(&self) -> impl Iterator<Item = &str> {
        self.class
            .as_deref()
            .unwrap_or_default()
            .split_ascii_whitespace()
    }

    pub(crate) fn tag(&self) -> &str {
        &self.tag
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::selector::parse;

    fn id(name: &str) -> Key {
        Key::Id(name.to_owned())
    }

    fn class(name: &str) -> Key {
        Key::Class(name.to_owned())
    }

    fn tag(name: &str) -> Key {
        Key::Tag(name.to_owned())
    }

    #[rstest]
    #[case::id("#a", Some(vec![id("a")]))]
    #[case::class(".a", Some(vec![class("a")]))]
    #[case::type_name("a", Some(vec![tag("a")]))]
    #[case::type_name_in_capitals("DIV", Some(vec![tag("div")]))]
    #[case::id_first("a.b#c", Some(vec![id("c")]))]
    #[case::first_class("a.b.c", Some(vec![class("b")]))]
    #[case::attribute_beside_a_type("a[x]", Some(vec![tag("a")]))]
    #[case::last_compound_class("div .a", Some(vec![class("a")]))]
    #[case::last_compound_type(".a div", Some(vec![tag("div")]))]
    #[case::universal("*", None)]
    #[case::attribute("[x]", None)]
    #[case::state_class(":hover", None)]
    #[case::negation(":not(.a)", None)]
    #[case::has(":has(.a)", None)]
    #[case::is_union(":is(.a, #b)", Some(vec![class("a"), id("b")]))]
    #[case::where_type(":where(a)", Some(vec![tag("a")]))]
    #[case::nested(":is(:where(.a))", Some(vec![class("a")]))]
    #[case::last_compound_in_is(":is(.a .b)", Some(vec![class("b")]))]
    #[case::branch_without_key(":is(.a, [x])", None)]
    #[case::next_component(":is(.a, [x]):is(.b)", Some(vec![class("b")]))]
    #[case::own_key_first("a:is(.b)", Some(vec![tag("a")]))]
    #[case::first_component(":is(.b):is(.c)", Some(vec![class("b")]))]
    #[case::empty_is(":is()", None)]
    #[case::dropped_in_is(":is(:foo)", None)]
    #[case::dropped_beside_a_class(":is(:foo).a", Some(vec![class("a")]))]
    #[case::state_class_beside_a_key("a.b:hover", Some(vec![class("b")]))]
    fn a_selector_is_keyed_by_its_last_compound(
        #[case] text: &str,
        #[case] expected: Option<Vec<Key>>,
    ) {
        let (list, _) = parse(text).unwrap();

        assert_eq!(selector_keys(&list.slice()[0]), expected);
    }
}
