// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The order of shorthand and longhand keys: a shorthand overrides the longhands set before it.

use std::cmp::Reverse;

use inca_node::tree::{AttributeValue, StyleMap};

/// The longhands that a shorthand key overrides when it is applied after them.
const SHORTHANDS: &[(&str, &[&str])] = &[
    (
        "padding",
        &[
            "padding_x",
            "padding_y",
            "padding_top",
            "padding_right",
            "padding_bottom",
            "padding_left",
        ],
    ),
    ("padding_x", &["padding_left", "padding_right"]),
    ("padding_y", &["padding_top", "padding_bottom"]),
    (
        "margin",
        &[
            "margin_x",
            "margin_y",
            "margin_top",
            "margin_right",
            "margin_bottom",
            "margin_left",
        ],
    ),
    ("margin_x", &["margin_left", "margin_right"]),
    ("margin_y", &["margin_top", "margin_bottom"]),
    ("overflow", &["overflow_x", "overflow_y"]),
    (
        "outline",
        &["outline_width", "outline_style", "outline_color"],
    ),
];

/// How many longhands `key` overrides: 0 for a key that is no shorthand.
pub(crate) fn covers(key: &str) -> usize {
    SHORTHANDS
        .iter()
        .find(|(shorthand, _)| *shorthand == key)
        .map_or(0, |(_, longhands)| longhands.len())
}

/// Sets `key`, after removing the keys it overrides.
pub(crate) fn apply(map: &mut StyleMap, key: &str, value: &AttributeValue) {
    if let Some((_, longhands)) = SHORTHANDS.iter().find(|(shorthand, _)| *shorthand == key) {
        for longhand in *longhands {
            map.shift_remove(*longhand);
        }
    }
    map.insert(key.to_owned(), value.clone());
}

/// The entries of `props`, shorthands before the longhands they override.
pub(crate) fn shorthands_first<'a>(
    props: impl IntoIterator<Item = (&'a String, &'a AttributeValue)>,
) -> Vec<(&'a String, &'a AttributeValue)> {
    let mut entries: Vec<_> = props.into_iter().collect();
    entries.sort_by_key(|(key, _)| (Reverse(covers(key)), key.as_str()));
    entries
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::build_spec;
    use crate::set_style;
    use crate::tests::{Fixture, num};
    use inca_node::tree::NodeId;

    fn padding_top(f: &Fixture, node: NodeId) -> Option<f64> {
        build_spec(&f.tree, &f.cache, node)
            .unwrap()
            .style
            .padding
            .top
    }

    #[test]
    fn an_empty_inline_shorthand_keeps_the_rule_longhands() {
        let mut f = Fixture::new();
        f.sheet(".a { padding-top: 8px }");
        let a = f.boxed("a");
        set_style(&mut f.tree, a, "padding", "").unwrap();

        assert_eq!(padding_top(&f, a), Some(8.0));
    }

    #[test]
    fn an_empty_inline_shorthand_leaves_the_rule_sides_beside_an_inline_side() {
        let mut f = Fixture::new();
        f.sheet(".a { padding: 4px }");
        let a = f.boxed("a");
        set_style(&mut f.tree, a, "padding", "").unwrap();
        set_style(&mut f.tree, a, "padding_top", 2.0).unwrap();
        let spec = build_spec(&f.tree, &f.cache, a).unwrap();

        assert_eq!(spec.style.padding.top, Some(2.0));
        assert_eq!(spec.style.padding.left, Some(4.0));
    }

    #[test]
    fn a_rule_shorthand_replaces_an_earlier_rule_longhand() {
        let mut f = Fixture::new();
        f.sheet(".a { padding-top: 8px } .a { padding: 4px }");
        let a = f.boxed("a");

        assert_eq!(padding_top(&f, a), Some(4.0));
    }

    #[test]
    fn an_inline_shorthand_replaces_a_rule_longhand() {
        let mut f = Fixture::new();
        f.sheet(".a { padding-top: 8px }");
        let a = f.boxed("a");
        set_style(&mut f.tree, a, "padding", 4.0).unwrap();

        assert_eq!(padding_top(&f, a), Some(4.0));
    }

    #[test]
    fn an_inline_axis_replaces_a_rule_side() {
        let mut f = Fixture::new();
        f.sheet(".a { padding-left: 8px }");
        let a = f.boxed("a");
        set_style(&mut f.tree, a, "padding_x", 4.0).unwrap();

        assert_eq!(
            build_spec(&f.tree, &f.cache, a).unwrap().style.padding.left,
            Some(4.0)
        );
    }

    #[rstest]
    #[case::margin("margin-top: 1px; margin: 2px", "margin_top")]
    #[case::margin_x("margin-left: 1px; margin-x: 2px", "margin_left")]
    #[case::margin_y("margin-bottom: 1px; margin-y: 2px", "margin_bottom")]
    #[case::padding_x("padding-left: 1px; padding-x: 2px", "padding_left")]
    #[case::padding_y("padding-top: 1px; padding-y: 2px", "padding_top")]
    #[case::overflow("overflow-x: hidden; overflow: scroll", "overflow_x")]
    #[case::outline("outline-width: 1px; outline: dashed", "outline_width")]
    fn a_later_shorthand_removes_its_longhand(#[case] declarations: &str, #[case] longhand: &str) {
        let mut f = Fixture::new();
        f.sheet(&format!(".a {{ {declarations} }}"));
        let a = f.boxed("a");

        assert_eq!(f.computed(a, longhand), None);
    }

    #[test]
    fn a_longhand_after_its_shorthand_wins_on_its_side() {
        let mut f = Fixture::new();
        f.sheet(".a { padding: 4px; padding-top: 8px }");
        let a = f.boxed("a");
        let spec = build_spec(&f.tree, &f.cache, a).unwrap();

        assert_eq!(spec.style.padding.top, Some(8.0));
        assert_eq!(spec.style.padding.left, Some(4.0));
    }

    #[test]
    fn an_outline_longhand_after_the_shorthand_wins() {
        let mut f = Fixture::new();
        f.sheet(".a { outline: 2px solid; outline-width: 5px }");
        let a = f.boxed("a");
        let outline = build_spec(&f.tree, &f.cache, a).unwrap().style.outline;

        assert_eq!(outline.map(|o| o.width), Some(5.0));
    }

    #[test]
    fn shorthands_come_before_the_longhands_they_override() {
        // The reverse of the expected order.
        let props: Vec<(String, AttributeValue)> = [
            "width",
            "padding_top",
            "padding_x",
            "overflow",
            "padding",
            "margin",
        ]
        .map(|key| (key.to_owned(), num(1.0)))
        .into();

        let keys: Vec<&str> = shorthands_first(props.iter().map(|(key, value)| (key, value)))
            .into_iter()
            .map(|(key, _)| key.as_str())
            .collect();

        assert_eq!(
            keys,
            [
                "margin",
                "padding",
                "overflow",
                "padding_x",
                "padding_top",
                "width"
            ]
        );
    }
}
