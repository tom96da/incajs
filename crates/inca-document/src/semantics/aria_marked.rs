// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether ARIA singles an element out, so it is included in the accessibility tree.

use std::collections::HashSet;

use inca_node::tree::{NodeId, VirtualNode};

use super::roles::GLOBAL_ARIA;
use super::{ARIA_REFLECTIONS, AriaKind, AriaReferences};
use crate::DocumentState;

impl DocumentState {
    /// The elements under `top` that another element refers to through an id-reference attribute.
    pub(super) fn aria_referenced(&self, top: NodeId) -> HashSet<NodeId> {
        let mut referenced = HashSet::new();
        for id in self.tree.subtree(top) {
            let Some(element) = self.tree.get(id).filter(|node| node.is_element()) else {
                continue;
            };
            for row in ARIA_REFLECTIONS
                .iter()
                .filter(|row| row.kind != AriaKind::Text)
            {
                if element.attributes().contains_key(row.attribute)
                    && let Some(targets) = self.tree.aria_elements(id, row.attribute)
                {
                    referenced.extend(targets.into_iter().filter(|&target| target != id));
                }
            }
        }
        referenced
    }
}

/// Whether `element` has a `role` or a global ARIA attribute, or is one of the `referenced`.
pub(super) fn aria_marked(element: &VirtualNode, referenced: &HashSet<NodeId>) -> bool {
    element.attributes().contains_key("role")
        || GLOBAL_ARIA
            .iter()
            .any(|name| element.attributes().contains_key(*name))
        || referenced.contains(&element.id())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{AriaReferences, aria_marked};
    use crate::DocumentState;
    use crate::tests::page;
    use inca_node::tree::NodeId;
    use rstest::rstest;

    fn marked(document: &DocumentState, id: NodeId) -> bool {
        let referenced = document.aria_referenced(document.top());
        aria_marked(document.tree().get(id).unwrap(), &referenced)
    }

    #[rstest]
    #[case::role(r#"<div id="t" role="button"></div>"#, true)]
    #[case::unknown_role(r#"<div id="t" role="bogus"></div>"#, true)]
    #[case::global_attribute(r#"<div id="t" aria-controls="x"></div>"#, true)]
    #[case::plain(r#"<div id="t"></div>"#, false)]
    #[case::role_limited_attribute(r#"<div id="t" aria-checked="true"></div>"#, false)]
    #[case::labelledby_target(r#"<div aria-labelledby="t"></div><div id="t"></div>"#, true)]
    #[case::activedescendant_target(
        r#"<div aria-activedescendant="t"></div><div id="t"></div>"#,
        true
    )]
    #[case::errormessage_target(r#"<div aria-errormessage="t"></div><div id="t"></div>"#, true)]
    fn an_element_is_marked_by_role_global_attribute_or_reference(
        #[case] markup: &str,
        #[case] want: bool,
    ) {
        let (document, ids) = page(markup);

        assert_eq!(marked(&document, ids["t"]), want);
    }

    #[test]
    fn a_reference_of_an_element_to_itself_does_not_count() {
        // `aria-flowto` is global, so the set is read directly.
        let (document, ids) = page(r#"<div id="t" aria-flowto="t"></div>"#);

        assert!(!document.aria_referenced(document.top()).contains(&ids["t"]));
    }

    #[test]
    fn a_reference_set_from_js_marks_its_target() {
        let (mut document, ids) = page(r#"<div id="a"></div><div id="t"></div>"#);
        document
            .tree
            .set_aria_elements(ids["a"], "aria-controls", Some(vec![ids["t"]]))
            .unwrap();

        assert!(marked(&document, ids["t"]));
    }
}
