// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document on the text states of its text controls.

use inca_node::input_text::whole_word;
use inca_node::{AttributeValue, NodeId};

use crate::{DocumentState, TextControlState, Words};

impl DocumentState {
    /// The text state of the text control `node`, `None` before its first use.
    #[must_use]
    pub fn text_control(&self, node: NodeId) -> Option<&TextControlState> {
        self.text_controls.get(&node)
    }

    /// Sets the typed text of the text control `node` to `value`, creating its text state on first
    /// use.
    pub fn set_text_control_value(&mut self, node: NodeId, value: &str) {
        self.edit_text_control(node, |state| state.set_value(value));
    }

    /// How the text control `node` cuts its value into words: as one word for an `input` of a
    /// type that gives a whole word, else by the word stops.
    #[must_use]
    pub fn text_control_words(&self, node: NodeId) -> Words {
        let whole = self.tree.get(node).is_some_and(|node| {
            let kind = node.attributes().get("type").map(AttributeValue::text);
            node.is_html("input") && whole_word(kind.as_deref())
        });
        if whole {
            Words::Whole
        } else {
            Words::Segmented
        }
    }

    /// Runs `edit` on the text state of the text control `node`, created on first use, and returns
    /// what `edit` returns.
    pub fn edit_text_control<R>(
        &mut self,
        node: NodeId,
        edit: impl FnOnce(&mut TextControlState) -> R,
    ) -> R {
        edit(self.text_controls.entry(node).or_default())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::password("input", Some("password"), Words::Whole)]
    #[case::password_in_capitals("input", Some("PASSWORD"), Words::Whole)]
    #[case::text("input", Some("text"), Words::Segmented)]
    #[case::no_type("input", None, Words::Segmented)]
    #[case::not_an_input("div", Some("password"), Words::Segmented)]
    fn text_control_words_follow_the_element_and_its_type(
        #[case] tag: &str,
        #[case] kind: Option<&str>,
        #[case] want: Words,
    ) {
        let mut tree = crate::new_document_tree();
        let id = tree.create_node(tag).unwrap();
        if let Some(kind) = kind {
            tree.set_attribute(id, "type", kind).unwrap();
        }
        let state = DocumentState::from_tree(tree);

        assert_eq!(state.text_control_words(id), want);
    }
}
