// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Carrying out a planned insertion.

use super::insert_nodes::Planned;
use super::{Insertion, NodeId, Removal, TEXT_TAG, TreeError, VirtualTree};

/// What an applied insertion made and removed.
#[derive(Debug)]
pub struct Inserted {
    /// The ids of the new text nodes, in argument order.
    pub texts: Vec<NodeId>,
    /// The ids of the nodes that left the tree. A node that moved is not listed.
    pub removed: Vec<NodeId>,
    /// The removals of the moved and the removed nodes, as they were before the call.
    pub removals: Vec<Removal>,
    /// The nodes the group moved, as they were before the call, each with whether it is
    /// connected. A node given more than once is listed once, and a fragment gives its children.
    pub moving: Vec<(NodeId, bool)>,
}

impl VirtualTree {
    /// Carries out a planned insertion: creates the text nodes, removes the nodes that leave and
    /// puts the group in its place together. The plan has to come from the current state of the
    /// tree.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::IdsExhausted`] if the tree has fewer ids left than the plan needs. A
    /// plan made by [`plan_insertion`](Self::plan_insertion) from the current state never fails.
    pub fn apply_insertion(&mut self, insertion: Insertion) -> Result<Inserted, TreeError> {
        let removals = self.removals(&insertion.leaving());
        let moving = self.moving(&insertion.moved());
        let Insertion {
            parent,
            group,
            texts,
            reference,
            removed,
        } = insertion;
        let mut text_ids = Vec::with_capacity(texts.len());
        for text in texts {
            let id = self.create_node(TEXT_TAG)?;
            self.set_data(id, text)?;
            text_ids.push(id);
        }
        self.detach_all(&removed);
        for &id in &removed {
            self.orphan_if_free(id);
        }
        let ids: Vec<NodeId> = group
            .iter()
            .map(|planned| match planned {
                Planned::Node(id) => *id,
                Planned::Text(index) => text_ids[*index],
            })
            .collect();
        let mut by_parent: Vec<(NodeId, Vec<NodeId>)> = Vec::new();
        for &id in &ids {
            let Some(old) = self.nodes.get(&id).and_then(|node| node.parent) else {
                continue;
            };
            match by_parent.iter_mut().find(|(known, _)| *known == old) {
                Some((_, siblings)) => siblings.push(id),
                None => by_parent.push((old, vec![id])),
            }
        }
        for (_, siblings) in &by_parent {
            self.detach_all(siblings);
        }
        // The nodes that arrived and the ones that left.
        let touched: Vec<NodeId> = ids.iter().chain(&removed).copied().collect();
        self.place(parent, ids, reference);
        self.settle_radio_groups_in(touched);
        self.settle_selects();
        Ok(Inserted {
            texts: text_ids,
            removed,
            removals,
            moving,
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::{apply, arg, links, n, scene, t};
    use crate::tree::{InsertArg, Placement};
    use rstest::rstest;

    #[test]
    fn a_node_given_more_than_once_is_listed_once_as_moving() {
        let mut s = scene();
        let (e, b) = (s.id("e"), s.id("b"));

        let inserted = s
            .run("x", Placement::Append, &[n(e), n(e), n(b), n(e)])
            .unwrap()
            .unwrap();

        assert_eq!(inserted.moving, [(b, true), (e, false)]);
    }

    #[test]
    fn inserting_no_argument_changes_nothing() {
        let mut s = scene();
        let before = (links(&s.tree), s.tree.generation);

        let inserted = s.run("p", Placement::Append, &[]).unwrap().unwrap();

        assert_eq!((links(&s.tree), s.tree.generation), before);
        assert!(inserted.texts.is_empty() && inserted.removed.is_empty());
    }

    #[rstest]
    #[case::two_strings(u32::MAX - 2, 2)]
    fn a_call_whose_strings_take_the_last_free_ids_succeeds(
        #[case] next: u32,
        #[case] strings: usize,
    ) {
        let mut s = scene();
        s.tree.set_next_id(next);
        let nodes: Vec<InsertArg> = (0..strings).map(|_| t("s")).collect();

        let inserted = s.run("p", Placement::Append, &nodes).unwrap().unwrap();

        assert_eq!(inserted.texts.len(), strings);
    }

    #[test]
    fn a_sweep_after_the_call_frees_exactly_what_left() {
        let mut s = scene();

        let inserted = apply(&mut s, |s| {
            (s.id("p"), Placement::ReplaceChildren, vec![t("s")])
        });
        let freed = s.tree.sweep();

        assert!(inserted.removed.iter().all(|id| freed.contains(id)));
        assert!(inserted.texts.iter().all(|&id| s.tree.get(id).is_some()));
    }

    #[test]
    fn replace_with_a_child_of_the_target_frees_only_the_target() {
        let mut s = scene();
        let (b, y) = (s.id("b"), s.id("y"));
        s.tree.append_child(b, y).unwrap();

        s.run("b", Placement::ReplaceWith, &[n(y)]).unwrap();

        assert_eq!(s.names("p"), ["a", "y", "c", "d"]);
        assert_eq!(s.names("b"), Vec::<String>::new());
        let freed = s.tree.sweep();
        assert!(freed.contains(&b) && !freed.contains(&y));
    }

    #[test]
    fn replace_children_with_a_node_inside_a_child_empties_the_child() {
        let mut s = scene();
        let (c, y) = (s.id("c"), s.id("y"));
        s.tree.append_child(c, y).unwrap();

        let nodes = [n(y), arg(&s, "a")];
        s.run("p", Placement::ReplaceChildren, &nodes).unwrap();

        assert_eq!(s.names("p"), ["y", "a"]);
        assert_eq!(s.names("c"), Vec::<String>::new());
    }
}
