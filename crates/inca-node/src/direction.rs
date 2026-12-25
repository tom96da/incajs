// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The directionality of an element.

use icu_properties::CodePointMapData;
use icu_properties::props::BidiClass;

use crate::form::{InputKind, ValueMode, input_kind};
use crate::tree::{AttributeValue, NodeId, NodeKind, VirtualNode, VirtualTree};

/// The direction of an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Ltr,
    Rtl,
}

/// The state of the `dir` attribute. Only an HTML element has one.
#[derive(Debug, Clone, Copy)]
enum Dir {
    Given(Direction),
    Auto,
}

fn dir_state(node: &VirtualNode) -> Option<Dir> {
    if !node.in_html_namespace() {
        return None;
    }
    let value = node.attributes().get("dir")?.text().to_ascii_lowercase();
    match value.as_str() {
        "ltr" => Some(Dir::Given(Direction::Ltr)),
        "rtl" => Some(Dir::Given(Direction::Rtl)),
        "auto" => Some(Dir::Auto),
        _ => None,
    }
}

/// The directionality of the element `node`.
#[must_use]
pub fn directionality(tree: &VirtualTree, node: NodeId) -> Direction {
    let mut current = node;
    while let Some(element) = tree.get(current).filter(|node| node.is_element()) {
        match dir_state(element) {
            Some(Dir::Given(direction)) => return direction,
            Some(Dir::Auto) => return auto(tree, current, element),
            None if element.is_html("bdi") => return auto(tree, current, element),
            None if element.is_html("input") && input_kind(element) == InputKind::Telephone => {
                return Direction::Ltr;
            }
            None => {}
        }
        let Some(parent) = element.parent() else {
            break;
        };
        current = parent;
    }
    Direction::Ltr
}

/// The auto directionality of `element`, left to right when it has none.
fn auto(tree: &VirtualTree, id: NodeId, element: &VirtualNode) -> Direction {
    let by_value = element.is_html("textarea")
        || (element.is_html("input")
            && matches!(
                input_kind(element),
                InputKind::Hidden
                    | InputKind::Text
                    | InputKind::Search
                    | InputKind::Telephone
                    | InputKind::Url
                    | InputKind::Email
                    | InputKind::Password
                    | InputKind::Submit
                    | InputKind::Reset
                    | InputKind::Button
            ));
    let found = if by_value {
        // A control whose value is its `value` attribute holds no text of its own.
        if element.is_html("input") && input_kind(element).value_mode() == ValueMode::Default {
            first_strong(
                &element
                    .attributes()
                    .get("value")
                    .map_or_default(AttributeValue::text),
            )
        } else {
            first_strong(tree.control_value(id))
        }
    } else {
        contained_text(tree, element)
    };
    found.unwrap_or(Direction::Ltr)
}

/// The direction of the first text under `element` that has one, leaving out the subtrees that
/// isolate their text.
fn contained_text(tree: &VirtualTree, element: &VirtualNode) -> Option<Direction> {
    let mut pending: Vec<NodeId> = element.children().iter().rev().copied().collect();
    while let Some(id) = pending.pop() {
        let Some(node) = tree.get(id) else {
            continue;
        };
        if node.kind() == NodeKind::Text {
            if let Some(direction) = first_strong(node.data()) {
                return Some(direction);
            }
        } else if dir_state(node).is_none()
            && !["bdi", "script", "style", "textarea"]
                .into_iter()
                .any(|name| node.is_html(name))
        {
            pending.extend(node.children().iter().rev());
        }
    }
    None
}

/// The direction of the first character of `text` of bidirectional type L, AL or R.
fn first_strong(text: &str) -> Option<Direction> {
    let classes = CodePointMapData::<BidiClass>::new();
    text.chars().find_map(|c| match classes.get(c) {
        BidiClass::LeftToRight => Some(Direction::Ltr),
        BidiClass::RightToLeft | BidiClass::ArabicLetter => Some(Direction::Rtl),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::Direction::{self, Ltr, Rtl};
    use super::directionality;
    use crate::tests::page;

    #[rstest]
    #[case::ltr("<div dir=rtl><p id=a dir=ltr></p></div>", Ltr)]
    #[case::rtl_in_capitals("<p id=a dir=RTL></p>", Rtl)]
    #[case::from_an_ancestor("<div dir=rtl><p><i id=a></i></p></div>", Rtl)]
    #[case::unknown_keyword("<div dir=rtl><p id=a dir=up></p></div>", Rtl)]
    #[case::root("<p id=a></p>", Ltr)]
    #[case::auto_hebrew("<p id=a dir=auto>1 \u{5d0} a</p>", Rtl)]
    #[case::auto_arabic("<p id=a dir=auto><i>\u{627}</i></p>", Rtl)]
    #[case::auto_latin("<p id=a dir=auto>a \u{5d0}</p>", Ltr)]
    #[case::auto_digits("<div dir=rtl><p id=a dir=auto>12</p></div>", Ltr)]
    #[case::auto_skips_a_child_with_dir("<p id=a dir=auto><i dir=ltr>a</i>\u{5d0}</p>", Rtl)]
    #[case::auto_skips_isolated_text(
        "<p id=a dir=auto><script>a</script><style>a</style><bdi>a</bdi><textarea>a</textarea>\u{5d0}</p>",
        Rtl
    )]
    #[case::bdi_without_dir("<bdi id=a>\u{5d0}</bdi>", Rtl)]
    #[case::telephone("<div dir=rtl><input id=a type=tel></div>", Ltr)]
    #[case::dir_outside_html("<div><svg id=a dir=rtl></svg></div>", Ltr)]
    fn directionality_follows_dir_and_the_contained_text(
        #[case] markup: &str,
        #[case] want: Direction,
    ) {
        let page = page(markup);

        assert_eq!(directionality(&page.tree, page.id("a")), want);
    }

    #[rstest]
    #[case::hebrew("<input id=a dir=auto>", "1 \u{5d0} a", Rtl)]
    #[case::latin("<input id=a dir=auto>", "a \u{5d0}", Ltr)]
    #[case::digits("<input id=a dir=auto>", "12", Ltr)]
    #[case::empty("<input id=a dir=auto>", "", Ltr)]
    #[case::textarea("<textarea id=a dir=auto>a</textarea>", "\u{5d0}", Rtl)]
    #[case::number("<input id=a type=number dir=auto>", "\u{5d0}", Ltr)]
    fn auto_directionality_of_a_control_follows_its_type_and_value(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] want: Direction,
    ) {
        let mut page = page(markup);
        page.set("a", value, false);

        assert_eq!(directionality(&page.tree, page.id("a")), want);
    }

    #[rstest]
    #[case::hidden("hidden")]
    #[case::submit("submit")]
    #[case::reset("reset")]
    #[case::button("button")]
    fn auto_directionality_of_a_button_kind_follows_its_value_attribute(#[case] kind: &str) {
        let mut page = page(&format!(
            "<input id=a type={kind} dir=auto value=\"\u{5d0}\">"
        ));
        page.set("a", "a", false);

        assert_eq!(directionality(&page.tree, page.id("a")), Rtl);
    }
}
