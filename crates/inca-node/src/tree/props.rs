// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The attributes and style props of a node.

use super::class_list::{CLASS, token_set};
use super::{AttributeValue, NodeId, TreeError, VirtualTree};
use crate::form::{InputKind, Touched, input_kind, settle_select};

/// The attributes whose writes can change a checkedness, the selectedness of an option or a radio
/// button group.
const WATCHED_KEYS: [&str; 8] = [
    "checked", "name", "type", "form", "id", "selected", "multiple", "size",
];

/// What a write of one of [`WATCHED_KEYS`] reads before the write.
#[derive(Clone)]
struct Before {
    key: &'static str,
    present: bool,
    /// The type state, for an HTML `input`.
    kind: Option<InputKind>,
    /// The `id` the node had, for a write of `id`.
    old_id: Option<String>,
}

impl VirtualTree {
    /// Sets (inserting or overwriting) one attribute prop. The key `style` is stored as given and
    /// leaves the style props alone; `set_style_text` writes both.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::NodeNotFound`] if `node_id` names no node.
    pub fn set_attribute(
        &mut self,
        node_id: NodeId,
        key: impl Into<String>,
        value: impl Into<AttributeValue>,
    ) -> Result<(), TreeError> {
        let key: String = key.into();
        let value = value.into();
        let before = self.before_write(node_id, &key);
        let node = self.node_mut(node_id)?;
        node.aria_refs.remove(key.as_str());
        if key == CLASS {
            node.classes = token_set(&value.text());
        }
        node.attributes.insert(key, value);
        self.after_write(node_id, before);
        Ok(())
    }

    /// Removes one attribute prop. Removing a key that isn't set is a no-op. Removing `style`
    /// clears the style props.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::NodeNotFound`] if `node_id` names no node.
    pub fn remove_attribute(&mut self, node_id: NodeId, key: &str) -> Result<(), TreeError> {
        let before = self.before_write(node_id, key);
        let node = self.node_mut(node_id)?;
        if key == "style" {
            node.style_props.clear();
        }
        if key == CLASS {
            node.classes.clear();
        }
        node.aria_refs.remove(key);
        node.attributes.shift_remove(key);
        self.after_write(node_id, before);
        Ok(())
    }

    fn before_write(&self, node_id: NodeId, key: &str) -> Option<Before> {
        let key = WATCHED_KEYS.into_iter().find(|&known| known == key)?;
        let node = self.get(node_id)?;
        Some(Before {
            key,
            present: node.attributes.contains_key(key),
            kind: node.is_html("input").then(|| input_kind(node)),
            old_id: if key == "id" {
                node.attributes.get("id").map(AttributeValue::text)
            } else {
                None
            },
        })
    }

    /// The selectedness and radio button group steps of an attribute write or removal.
    fn after_write(&mut self, node_id: NodeId, before: Option<Before>) {
        let Some(Before {
            key,
            present,
            kind,
            old_id,
        }) = before
        else {
            return;
        };
        match key {
            // Only the Radio itself can leave its form owner by a write of its `form`.
            "form" => {
                self.settle_radio_groups_touching(&Touched::node(node_id));
                return;
            }
            // A Radio that names the old or the new `id` can change its form owner.
            "id" => {
                let new_id = self
                    .get(node_id)
                    .and_then(|node| node.attributes.get("id"))
                    .map(AttributeValue::text);
                self.settle_radio_groups_touching(&Touched::ids(old_id, new_id));
                return;
            }
            "selected" => {
                if let Some(node) = self.get(node_id).filter(|node| node.is_html("option"))
                    && node.attributes.contains_key(key) != present
                {
                    self.selected_attribute_changed(node_id, !present);
                }
                return;
            }
            "multiple" => {
                if present
                    && self.get(node_id).is_some_and(|node| {
                        node.is_html("select") && !node.attributes.contains_key(key)
                    })
                {
                    self.multiple_removed(node_id);
                }
                return;
            }
            "size" => {
                if self.get(node_id).is_some_and(|node| node.is_html("select")) {
                    settle_select(self, node_id);
                }
                return;
            }
            _ => {}
        }
        let (Some(kind), Some(node)) = (kind, self.get(node_id)) else {
            return;
        };
        let (now_present, now_kind) = (node.attributes.contains_key(key), input_kind(node));
        match key {
            "checked" if present != now_present => {
                self.checked_attribute_changed(node_id, now_present);
            }
            // A removal of an absent `name` leaves a Radio alone in its group.
            "name" => self.settle_group_of(node_id),
            "type" if kind != now_kind => self.radio_state_changed(node_id),
            _ => {}
        }
    }
}

/// Whether `name` is a valid attribute name. A name is invalid when it is empty or holds NUL, ASCII
/// whitespace, `/`, `=` or `>`.
#[must_use]
pub fn valid_attribute_name(name: &str) -> bool {
    !name.is_empty()
        && !name
            .chars()
            .any(|c| c == '\0' || c.is_ascii_whitespace() || matches!(c, '/' | '=' | '>'))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use rstest::rstest;

    #[test]
    fn set_attribute_style_stores_the_text_as_given() {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("div").unwrap();

        tree.set_attribute(node, "style", "WIDTH:1px").unwrap();

        assert_eq!(
            tree.get(node)
                .unwrap()
                .attributes()
                .get("style")
                .map(AttributeValue::text)
                .as_deref(),
            Some("WIDTH:1px")
        );
    }

    #[test]
    fn set_attribute_replaces_an_existing_value() {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("input").unwrap();

        tree.set_attribute(node, "value", "first").unwrap();
        tree.set_attribute(node, "value", "second").unwrap();

        assert_eq!(
            tree.get(node).unwrap().attributes().get("value"),
            Some(&AttributeValue::String("second".into()))
        );
    }

    fn attribute_keys(tree: &VirtualTree, node: NodeId) -> Vec<&str> {
        tree.get(node)
            .unwrap()
            .attributes()
            .keys()
            .map(String::as_str)
            .collect()
    }

    #[test]
    fn setting_an_existing_attribute_keeps_its_position() {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("div").unwrap();
        for key in ["a", "b", "c", "a"] {
            tree.set_attribute(node, key, key).unwrap();
        }

        assert_eq!(attribute_keys(&tree, node), ["a", "b", "c"]);
    }

    #[test]
    fn removing_an_attribute_keeps_the_others_in_order() {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("div").unwrap();
        for key in ["a", "b", "c"] {
            tree.set_attribute(node, key, key).unwrap();
        }
        tree.remove_attribute(node, "a").unwrap();

        assert_eq!(attribute_keys(&tree, node), ["b", "c"]);
    }

    #[test]
    fn remove_attribute_unsets_only_that_key() {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("div").unwrap();
        tree.set_attribute(node, "label", "a").unwrap();
        tree.set_attribute(node, "count", 3.0).unwrap();

        tree.remove_attribute(node, "label").unwrap();

        let attrs = tree.get(node).unwrap().attributes();
        assert!(attrs.get("label").is_none());
        assert_eq!(attrs.get("count"), Some(&AttributeValue::Number(3.0)));
    }

    #[test]
    fn remove_attribute_of_an_unset_key_succeeds() {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("div").unwrap();
        tree.set_attribute(node, "label", "a").unwrap();

        tree.remove_attribute(node, "never_set").unwrap();
        tree.remove_attribute(node, "label").unwrap();
        tree.remove_attribute(node, "label").unwrap();

        assert!(tree.get(node).unwrap().attributes().is_empty());
    }

    #[test]
    fn the_classes_follow_each_write_of_the_class_attribute() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("div").unwrap();
        let classes = |tree: &VirtualTree, id| {
            let node = tree.get(id).unwrap();
            node.classes().iter().cloned().collect::<Vec<_>>()
        };

        tree.set_attribute(id, "class", " b a\tb ").unwrap();
        assert_eq!(classes(&tree, id), ["b", "a"]);
        let copy = tree.clone_subtree(id, false).unwrap()[0].1;
        assert_eq!(classes(&tree, copy), ["b", "a"]);
        tree.set_attribute(id, "class", "c").unwrap();
        assert_eq!(classes(&tree, id), ["c"]);
        tree.remove_attribute(id, "class").unwrap();
        assert_eq!(classes(&tree, id), Vec::<String>::new());
    }

    #[test]
    fn remove_attribute_on_an_unknown_node_errors() {
        let mut tree = VirtualTree::new();
        assert_eq!(
            tree.remove_attribute(999, "k").unwrap_err(),
            TreeError::NodeNotFound(999)
        );
    }

    #[test]
    fn a_checkbox_checked_by_a_write_stays_checked_when_an_absent_checked_is_removed() {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("input").unwrap();
        tree.set_attribute(node, "type", "checkbox").unwrap();
        tree.set_checkedness(node, true, false);

        tree.remove_attribute(node, "checked").unwrap();

        assert!(tree.checkedness(node));
    }

    /// Two checked radios of the group `g` in one detached `div`.
    fn detached_radios() -> (VirtualTree, [NodeId; 2]) {
        let mut tree = VirtualTree::new();
        let document = tree.create_node("#document").unwrap();
        tree.set_document(document);
        let parent = tree.create_node("div").unwrap();
        let radios = [(); 2].map(|()| {
            let radio = tree.create_node("input").unwrap();
            for (key, value) in [("type", "radio"), ("name", "g"), ("checked", "")] {
                tree.set_attribute(radio, key, value).unwrap();
            }
            tree.append_child(parent, radio).unwrap();
            radio
        });
        (tree, radios)
    }

    #[test]
    fn a_name_written_with_the_same_text_unchecks_the_rest_of_the_group() {
        let (mut tree, [a, b]) = detached_radios();

        tree.set_attribute(b, "name", "g").unwrap();

        assert_eq!([a, b].map(|id| tree.checkedness(id)), [false, true]);
    }

    #[test]
    fn removing_an_absent_name_leaves_checked_radios_checked() {
        let mut tree = VirtualTree::new();
        let parent = tree.create_node("div").unwrap();
        let radios = [(); 2].map(|()| {
            let radio = tree.create_node("input").unwrap();
            for (key, value) in [("type", "radio"), ("checked", "")] {
                tree.set_attribute(radio, key, value).unwrap();
            }
            tree.append_child(parent, radio).unwrap();
            radio
        });

        tree.remove_attribute(radios[1], "name").unwrap();

        assert_eq!(radios.map(|id| tree.checkedness(id)), [true, true]);
    }

    #[rstest]
    #[case::a_div("div")]
    #[case::an_input("input")]
    fn selected_on_another_element_sets_no_selectedness(#[case] tag: &str) {
        let mut tree = VirtualTree::new();
        let node = tree.create_node(tag).unwrap();

        tree.set_attribute(node, "selected", "").unwrap();

        assert!(!tree.selectedness(node));
    }

    #[rstest]
    #[case::empty("", false)]
    #[case::nul("a\0b", false)]
    #[case::space("a b", false)]
    #[case::tab("a\tb", false)]
    #[case::newline("a\nb", false)]
    #[case::form_feed("a\x0cb", false)]
    #[case::carriage_return("a\rb", false)]
    #[case::slash("a/b", false)]
    #[case::equals("a=b", false)]
    #[case::greater_than("a>b", false)]
    #[case::vertical_tab("a\x0bb", true)]
    #[case::non_ascii_space("a\u{a0}b", true)]
    #[case::colon("a:b", true)]
    #[case::data("data-x", true)]
    fn valid_attribute_name_follows_the_name_rule(#[case] name: &str, #[case] valid: bool) {
        assert_eq!(valid_attribute_name(name), valid, "{name:?}");
    }
}
