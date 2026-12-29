// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The rules of a sheet filed by the keys of their selectors, so a node is matched only against
//! rules that can match it.

use std::collections::HashMap;

use crate::selector::{Key, NodeKeys};
use crate::stylesheet::Rule;

/// Indices into the rules of one sheet.
#[derive(Debug, Default)]
pub(crate) struct RuleIndex {
    by_id: HashMap<String, Vec<usize>>,
    by_class: HashMap<String, Vec<usize>>,
    by_tag: HashMap<String, Vec<usize>>,
    /// The rules that every element is matched against.
    unkeyed: Vec<usize>,
}

impl RuleIndex {
    pub(crate) fn build(rules: &[Rule]) -> Self {
        let mut index = Self::default();
        for (at, rule) in rules.iter().enumerate() {
            let Some(keys) = rule.selectors.keys() else {
                index.unkeyed.push(at);
                continue;
            };
            for key in keys {
                let (map, name) = match key {
                    Key::Id(name) => (&mut index.by_id, name),
                    Key::Class(name) => (&mut index.by_class, name),
                    Key::Tag(name) => (&mut index.by_tag, name),
                };
                let bucket = map.entry(name).or_default();
                // Rules are filed in order, so a rule that is in the bucket is its last entry.
                if bucket.last() != Some(&at) {
                    bucket.push(at);
                }
            }
        }
        index
    }

    /// Fills `out` with the rules that can match an element with `keys`, each once.
    pub(crate) fn candidates(&self, keys: &NodeKeys<'_>, out: &mut Vec<usize>) {
        out.clear();
        let id = keys.id().and_then(|id| self.by_id.get(id));
        let classes = keys.classes().filter_map(|class| self.by_class.get(class));
        let tag = self.by_tag.get(keys.tag());
        for bucket in id.into_iter().chain(classes).chain(tag) {
            out.extend(bucket);
        }
        out.extend(&self.unkeyed);
        out.sort_unstable();
        out.dedup();
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use crate::selector::NodeKeys;
    use crate::stylesheet::StyleSheet;
    use crate::tests::{Fixture, SVG};
    use inca_node::tree::NodeId;

    /// The candidates of `css` for `node`, from a buffer that holds a stale entry.
    fn candidates(f: &Fixture, node: NodeId, css: &str) -> Vec<usize> {
        let mut out = vec![99];
        let keys = NodeKeys::of(&f.tree, node).unwrap();
        StyleSheet::parse(css).0.index.candidates(&keys, &mut out);
        out
    }

    #[rstest]
    #[case::every_bucket_and_the_unkeyed(
        "#n {} .b {} .c {} div {} * {} #x {} .x {} p {}",
        &[0, 1, 2, 3, 4]
    )]
    #[case::only_the_unkeyed("#x {} [y] {} p {}", &[1])]
    #[case::a_rule_in_two_buckets(".b, .c {}", &[0])]
    #[case::a_list_with_one_selector_without_a_key(".x, [y] {}", &[0])]
    #[case::case_of_a_class(".B {} #N {}", &[])]
    #[case::case_of_a_type(".x {} DIV {} Div {}", &[1, 2])]
    #[case::last_compound_behind_is(":is(.x, .y) div {} :is(.x, .y) p {}", &[0])]
    #[case::either_branch_of_is(":is(.x, .b) {} :is(.c, .y) {} :is(.x, .y) {}", &[0, 1])]
    #[case::a_dropped_rule("a:foo {} .b {}", &[0])]
    fn candidates_are_the_rules_under_the_keys_of_the_node(
        #[case] css: &str,
        #[case] want: &[usize],
    ) {
        let mut f = Fixture::new();
        let node = f.add(f.root, "div", "n");
        f.attr(node, "class", " b \t\n c ");

        assert_eq!(candidates(&f, node, css), want);
    }

    #[test]
    fn a_rule_is_filed_once_under_a_key_that_several_of_its_selectors_share() {
        let sheet = StyleSheet::parse(".b[x], .b[y] {} .b {}").0;

        assert_eq!(sheet.index.by_class["b"], [0, 1]);
    }

    #[test]
    fn the_classes_of_an_element_are_a_set_in_their_first_order() {
        let mut f = Fixture::new();
        let node = f.add(f.root, "div", "n");
        f.attr(node, "class", "c b c \t b");

        let keys = NodeKeys::of(&f.tree, node).unwrap();

        assert_eq!(keys.classes().collect::<Vec<_>>(), ["c", "b"]);
    }

    #[test]
    fn a_type_name_in_capitals_on_the_element_finds_the_rule() {
        let mut f = Fixture::new();
        let node = f.add(f.root, "DIV", "n");

        assert_eq!(candidates(&f, node, "div {}"), [0]);
    }

    #[rstest]
    #[case::lower("foreignobject {}")]
    #[case::mixed("foreignObject {}")]
    fn an_svg_name_in_mixed_case_finds_the_rule(#[case] css: &str) {
        let mut f = Fixture::new();
        let node = f
            .tree
            .create_element_ns(Some(SVG), None, "foreignObject")
            .unwrap();
        f.tree.append_child(f.root, node).unwrap();

        assert_eq!(candidates(&f, node, css), [0]);
    }

    #[test]
    fn a_number_id_is_read_as_its_text() {
        let mut f = Fixture::new();
        let node = f.add(f.root, "div", "n");
        f.attr(node, "id", 7.0);

        assert_eq!(candidates(&f, node, r"#\37 {}"), [0]);
    }
}
