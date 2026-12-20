// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The live region an element starts, `aria-live` and `aria-atomic` or what its role implies, and
//! the shaping of a frame's tree for a platform that reads neither `aria-atomic` nor `aria-busy`.

use std::collections::HashSet;

use inca_node::tree::{NodeId, VirtualNode};

use super::accessibility_tree::{AccessibilityTree, Content, ElementData};
use super::name::{Context, Source, Walk, flatten};
use super::roles::{NameFrom, Role};
use super::states::token;
use crate::DocumentState;

/// How urgently assistive technology announces the changes of a live region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Politeness {
    /// Changes are not announced.
    Off,
    /// Changes are announced when the user is idle.
    Polite,
    /// Changes are announced at once.
    Assertive,
}

/// The politeness of the live region that `element` of the role `role` starts, `None` when it
/// starts none.
pub(super) fn live_of(element: &VirtualNode, role: Option<Role>) -> Option<Politeness> {
    match token(element, "aria-live").as_deref() {
        Some("off") => Some(Politeness::Off),
        Some("polite") => Some(Politeness::Polite),
        Some("assertive") => Some(Politeness::Assertive),
        _ => role.and_then(Role::implicit_live).map(|(live, _)| live),
    }
}

/// Whether a change inside `element` of the role `role` is announced with the whole of it,
/// `None` when the answer is that of an element above.
pub(super) fn atomic_of(element: &VirtualNode, role: Option<Role>) -> Option<bool> {
    match token(element, "aria-atomic").as_deref() {
        Some("true") => Some(true),
        Some("false") => Some(false),
        _ => role
            .and_then(Role::implicit_live)
            .and_then(|(_, atomic)| atomic.then_some(true)),
    }
}

/// What a frame keeps of a member of a live region for the frames after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Announced {
    /// The content of the member, as it was when its busy state began while it is busy. `None`
    /// differs from every content.
    text: Option<String>,
    /// Whether the end of the busy state announces this member.
    awaits_end: bool,
}

/// What a member of a live region takes from the members above it.
struct Member {
    id: NodeId,
    silenced_by_atomic: bool,
    busy: bool,
    awaits_end: bool,
}

/// The data of the element `id` of `tree`.
fn element(tree: &AccessibilityTree, id: NodeId) -> Option<&ElementData> {
    match &tree.node(id)?.content {
        Content::Element(data) => Some(data),
        Content::Text(_) => None,
    }
}

/// Whether `data` says its own politeness or atomicity. A change inside such a member is not a
/// change of the members above it.
fn has_own_rule(data: &ElementData) -> bool {
    data.live.is_some() || data.atomic.is_some()
}

/// Walks `tree` from `root`, overrides the politeness that an atomic or a busy element changes
/// and returns the members of the live regions.
fn members_of(tree: &mut AccessibilityTree, root: NodeId) -> Vec<Member> {
    let mut members = Vec::new();
    // Each entry holds a node, the politeness above it, whether an atomic element above announces
    // it, and whether an element above is busy, awaits the end of that or is silenced.
    let mut stack = vec![(root, Politeness::Off, false, false, false, false)];
    while let Some((id, above, mut in_atomic, mut busy, mut awaited, mut muted)) = stack.pop() {
        let Some(entry) = tree.nodes.get(&id) else {
            continue;
        };
        let mut politeness = above;
        let mut silenced = in_atomic;
        let mut below_atomic = in_atomic;
        let mut restored = false;
        if let Content::Element(data) = &entry.content {
            politeness = data.live.unwrap_or(above);
            let in_region = politeness != Politeness::Off;
            if has_own_rule(data) {
                in_atomic = false;
                below_atomic = data.atomic == Some(true) && in_region;
            }
            busy |= data.states.busy;
            // A region writes its own politeness, so the silence above does not reach it.
            let by_busy = busy && (data.live.is_some() || (data.states.busy && in_region));
            silenced = in_atomic || by_busy;
            // Without its own politeness it would take the silence above.
            restored = !silenced && !busy && muted && in_region;
            if in_region {
                let awaits_end = by_busy && !awaited;
                awaited |= awaits_end;
                members.push(Member {
                    id,
                    silenced_by_atomic: in_atomic,
                    busy,
                    awaits_end,
                });
            }
        }
        if silenced {
            muted = true;
            tree.live_overrides.insert(id, Politeness::Off);
        } else if restored {
            tree.live_overrides.insert(id, politeness);
        }
        stack.extend(
            entry
                .children
                .iter()
                .map(|&child| (child, politeness, below_atomic, busy, awaited, muted)),
        );
    }
    members
}

/// The members with a busy element inside whose change is theirs.
fn with_busy_inside(tree: &AccessibilityTree, members: &[Member]) -> HashSet<NodeId> {
    let mut found = HashSet::new();
    for member in members {
        let mut at = member.id;
        while element(tree, member.id).is_some_and(|data| data.states.busy)
            && !element(tree, at).is_some_and(has_own_rule)
        {
            let Some(parent) = tree.node(at).and_then(|node| node.parent) else {
                break;
            };
            found.insert(parent);
            at = parent;
        }
    }
    found
}

/// Whether `before` and `after` hold the same content below `id`.
fn same_content(before: &AccessibilityTree, after: &AccessibilityTree, id: NodeId) -> bool {
    let (Some(old), Some(new)) = (before.node(id), after.node(id)) else {
        return false;
    };
    old.children == new.children
        && new.children.iter().all(|&child| {
            let data = [before, after].map(|tree| element(tree, child));
            match data {
                [Some(old), Some(new)] => {
                    old.name == new.name
                        && old.range == new.range
                        && old.text_field == new.text_field
                        && old.states.checked == new.states.checked
                        && old.states.selected == new.states.selected
                        && same_content(before, after, child)
                }
                _ => {
                    before.node(child).map(|node| &node.content)
                        == after.node(child).map(|node| &node.content)
                }
            }
        })
}

impl DocumentState {
    /// Marks in `tree` what to announce whole and what to keep quiet. macOS announces the value of
    /// the node that changed and reads neither `aria-atomic` nor `aria-busy`. So an atomic element,
    /// and an element that stops being busy, gets its text as its value when its content differs
    /// from that of the frame before, which `previous` is the tree of. Without one nothing differs,
    /// so a new document announces nothing.
    pub(super) fn adapt_live_regions(
        &self,
        tree: &mut AccessibilityTree,
        previous: Option<&AccessibilityTree>,
    ) {
        let Some(root) = tree.root else { return };
        let members = members_of(tree, root);
        let busy_inside = with_busy_inside(tree, &members);
        let busy: HashSet<NodeId> = tree
            .nodes
            .keys()
            .copied()
            .filter(|&id| element(tree, id).is_some_and(|data| data.states.busy))
            .collect();
        // A change of a member with its own rule is not a change of the members above it.
        let not_compared: HashSet<NodeId> = tree
            .nodes
            .keys()
            .copied()
            .filter(|&id| busy.contains(&id) || element(tree, id).is_some_and(has_own_rule))
            .collect();
        for member in members {
            let id = member.id;
            let Some(data) = element(tree, id) else {
                continue;
            };
            let before = previous.and_then(|tree| tree.announced.get(&id));
            let awaited = before.is_some_and(|before| before.awaits_end);
            let held = member.busy || busy_inside.contains(&id);
            let awaits_end = member.awaits_end || (held && awaited);
            let atomic = data.atomic == Some(true);
            // Only a member that can announce is walked.
            if !(atomic || awaited || awaits_end) {
                continue;
            }
            // `None` for a member that has nothing to be compared with.
            let old = match (before, previous) {
                (Some(before), _) => Some(before.text.clone()),
                (None, Some(tree)) if tree.node(id).is_none() => Some(Some(String::new())),
                // Its content changed in the frame that made it busy.
                (None, Some(previous)) if awaits_end && !same_content(previous, tree, id) => {
                    Some(None)
                }
                _ => None,
            };
            let text = match &old {
                Some(old) if held => old.clone(),
                _ => Some(
                    flatten(&self.walk_content(id, &not_compared))
                        .trim_matches(' ')
                        .to_owned(),
                ),
            };
            let changed = old.is_some_and(|old| old != text);
            let announce = !held && !member.silenced_by_atomic && (atomic || awaited) && changed;
            let whole = announce.then(|| self.region_text(id, data, &busy));
            tree.announced.insert(id, Announced { text, awaits_end });
            if let Some(whole) = whole.filter(|whole| !whole.is_empty())
                && let Some(Content::Element(data)) =
                    tree.nodes.get_mut(&id).map(|node| &mut node.content)
            {
                data.live_text = Some(whole);
                tree.announces = true;
            }
        }
    }

    /// The content of `id` as a name from content reads it, without the nodes of `omitted`.
    fn walk_content(&self, id: NodeId, omitted: &HashSet<NodeId>) -> String {
        let mut walk = Walk::new(self, id);
        walk.omitted = Some(omitted);
        walk.content(id, Context::default(), false).text
    }

    /// The text to announce for the member `id`, its name first when its content does not give it,
    /// without the nodes of `busy`.
    fn region_text(&self, id: NodeId, data: &ElementData, busy: &HashSet<NodeId>) -> String {
        let mut walk = Walk::new(self, id);
        walk.omitted = Some(busy);
        // The walk reads no node twice, so the content leaves out what the name took.
        let name = data
            .role
            .is_none_or(|role| role.name_from() != NameFrom::Prohibited)
            .then(|| walk.compute(id, Context::default(), data.role))
            .filter(|part| !matches!(part.source, Source::Content | Source::Alternative));
        let (name, content) = match name {
            Some(name) => (name.text, walk.content(id, Context::default(), false).text),
            None => (String::new(), self.walk_content(id, busy)),
        };
        flatten(&format!("{name} {content}"))
            .trim_matches(' ')
            .to_owned()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{Politeness, atomic_of, live_of};
    use crate::DocumentState;
    use crate::platform::force_macos;
    use crate::semantics::accessibility_tree::{AccessibilityTree, Content};
    use crate::tests::{BODY, RecordingView, page};
    use crate::{Direction, TextControlState};
    use inca_node::tree::NodeId;
    use rstest::rstest;
    use std::collections::HashMap;
    use std::rc::Rc;

    fn live(markup: &str) -> Option<Politeness> {
        let (document, ids) = page(markup);
        let element = document.tree().get(ids["t"]).unwrap();
        live_of(element, document.role(ids["t"]))
    }

    #[rstest]
    #[case::polite(r#"<div id="t" aria-live="polite"></div>"#, Some(Politeness::Polite))]
    #[case::assertive(
        r#"<div id="t" aria-live="assertive"></div>"#,
        Some(Politeness::Assertive)
    )]
    #[case::off(r#"<div id="t" aria-live="off"></div>"#, Some(Politeness::Off))]
    #[case::trimmed_any_case(
        r#"<div id="t" aria-live=" Polite "></div>"#,
        Some(Politeness::Polite)
    )]
    #[case::alert(r#"<div id="t" role="alert"></div>"#, Some(Politeness::Assertive))]
    #[case::status(r#"<div id="t" role="status"></div>"#, Some(Politeness::Polite))]
    #[case::log(r#"<div id="t" role="log"></div>"#, Some(Politeness::Polite))]
    #[case::marquee(r#"<div id="t" role="marquee"></div>"#, Some(Politeness::Off))]
    #[case::timer(r#"<div id="t" role="timer"></div>"#, Some(Politeness::Off))]
    #[case::explicit_wins(
        r#"<div id="t" role="alert" aria-live="off"></div>"#,
        Some(Politeness::Off)
    )]
    #[case::unknown_falls_to_the_role(
        r#"<div id="t" role="status" aria-live="bogus"></div>"#,
        Some(Politeness::Polite)
    )]
    #[case::unknown_without_a_role(r#"<div id="t" aria-live="bogus"></div>"#, None)]
    fn a_live_region_reads_aria_live_then_the_role(
        #[case] markup: &str,
        #[case] want: Option<Politeness>,
    ) {
        assert_eq!(live(markup), want);
    }

    #[rstest]
    #[case::alert(r#"<div id="t" role="alert"></div>"#, Some(true))]
    #[case::status(r#"<div id="t" role="status"></div>"#, Some(true))]
    #[case::log(r#"<div id="t" role="log"></div>"#, None)]
    #[case::unset(r#"<div id="t"></div>"#, None)]
    #[case::explicit(r#"<div id="t" aria-atomic="true"></div>"#, Some(true))]
    #[case::explicit_false_wins(
        r#"<div id="t" role="status" aria-atomic="false"></div>"#,
        Some(false)
    )]
    fn atomic_reads_aria_atomic_then_the_role(#[case] markup: &str, #[case] want: Option<bool>) {
        let (document, ids) = page(markup);
        let element = document.tree().get(ids["t"]).unwrap();

        assert_eq!(atomic_of(element, document.role(ids["t"])), want);
    }

    fn whole_text(tree: &AccessibilityTree, id: NodeId) -> Option<String> {
        match &tree.node(id).unwrap().content {
            Content::Element(element) => element.live_text.clone(),
            Content::Text(_) => None,
        }
    }

    /// The text to announce for `t` and for `o` in the next build of `document`.
    fn announced(document: &DocumentState, ids: &HashMap<String, NodeId>) -> Vec<Option<String>> {
        let tree = document.frame_accessibility_tree();
        ["o", "t"]
            .iter()
            .filter_map(|name| ids.get(*name))
            .map(|&id| whole_text(&tree, id))
            .collect()
    }

    /// Writes `text` into the first child of the element `s`.
    fn write(document: &mut DocumentState, ids: &HashMap<String, NodeId>, text: &str) {
        let node = document.tree().first_child(ids["s"]).unwrap();
        document.set_data(node, text).unwrap();
    }

    const CART: &str = r#"<div id="t" role="status">Cart: <span id="s">2 items</span></div>"#;

    #[test]
    fn the_whole_text_of_a_change_is_in_one_frame_only() {
        let _macos = force_macos(true);
        let (mut document, ids) = page(CART);
        let _ = document.frame_accessibility_tree();

        write(&mut document, &ids, "3 items");
        let next = [(); 3].map(|()| announced(&document, &ids));

        assert_eq!(
            next,
            [
                vec![Some("Cart: 3 items".to_owned())],
                vec![None],
                vec![None]
            ]
        );
    }

    #[test]
    fn a_tree_asked_for_between_frames_leaves_the_announcement_to_the_frame() {
        let _macos = force_macos(true);
        let (mut document, ids) = page(CART);
        let _ = document.frame_accessibility_tree();

        write(&mut document, &ids, "3 items");
        let _ = document.accessibility_tree();
        document.set_attribute(ids["s"], "title", "x").unwrap();

        assert_eq!(
            announced(&document, &ids),
            [Some("Cart: 3 items".to_owned())]
        );
    }

    #[test]
    fn a_part_with_its_own_rule_below_a_silenced_one_keeps_the_politeness() {
        let _macos = force_macos(true);
        let markup =
            r#"<div role="status">a <p id="p"><span id="t" aria-atomic="false">b</span></p></div>"#;
        let (document, ids) = page(markup);

        let tree = document.frame_accessibility_tree();

        assert_eq!(
            [ids["p"], ids["t"]].map(|id| tree.live_override(id)),
            [Some(Politeness::Off), Some(Politeness::Polite)]
        );
    }

    #[test]
    fn a_part_below_a_busy_one_takes_no_politeness_of_its_own() {
        let _macos = force_macos(true);
        let markup = concat!(
            r#"<div role="status"><p aria-busy="true">"#,
            r#"<span id="t" aria-atomic="false">b</span></p></div>"#
        );
        let (document, ids) = page(markup);

        let tree = document.frame_accessibility_tree();

        assert_eq!(tree.live_override(ids["t"]), None);
    }

    #[rstest]
    #[case::role("role", "status", r#"<div id="t">a</div>"#)]
    fn a_region_turned_on_over_its_content_announces_nothing(
        #[case] name: &str,
        #[case] value: &str,
        #[case] markup: &str,
    ) {
        let _macos = force_macos(true);
        let (mut document, ids) = page(markup);
        let _ = document.frame_accessibility_tree();

        document.set_attribute(ids["t"], name, value).unwrap();

        assert_eq!(announced(&document, &ids), [None]);
    }

    #[test]
    fn a_region_of_the_first_frame_announces_nothing() {
        let _macos = force_macos(true);
        let (document, ids) = page(CART);

        assert_eq!(announced(&document, &ids), [None]);
    }

    /// The frame after `markup` is inserted into an empty page, with the ids of its elements.
    fn inserted(markup: &str) -> (Rc<AccessibilityTree>, HashMap<String, NodeId>) {
        let (mut document, _) = page("");
        let _ = document.frame_accessibility_tree();
        let (container, parsed) = document.parse_inner(BODY, markup).unwrap();
        document
            .replace_children(&RecordingView::default(), container, &parsed)
            .unwrap();
        let ids = document
            .tree()
            .subtree_with_content(BODY)
            .into_iter()
            .filter_map(|id| {
                let element = document.tree().get(id)?;
                Some((element.attributes().get("id")?.text(), id))
            })
            .collect();
        (document.frame_accessibility_tree(), ids)
    }

    #[test]
    fn text_that_moves_between_blocks_is_a_change() {
        let _macos = force_macos(true);
        let markup = concat!(
            r#"<div id="t" role="status"><div id="s" style="display: block">ab</div>"#,
            r#"<div id="u" style="display: block">c</div></div>"#
        );
        let (mut document, ids) = page(markup);
        let _ = document.frame_accessibility_tree();

        write(&mut document, &ids, "a");
        let second = document.tree().first_child(ids["u"]).unwrap();
        document.set_data(second, "bc").unwrap();

        assert_eq!(announced(&document, &ids), [Some("a bc".to_owned())]);
    }

    #[test]
    fn a_busy_part_is_not_in_the_whole_text() {
        let _macos = force_macos(true);
        let markup = concat!(
            r#"<div id="t" role="status" aria-labelledby="b"><i id="s">a</i>"#,
            r#"<div aria-live="polite" aria-busy="true"><b id="b"> x</b></div></div>"#
        );
        let (mut document, ids) = page(markup);
        let _ = document.frame_accessibility_tree();

        write(&mut document, &ids, "c");

        assert_eq!(announced(&document, &ids), [Some("c".to_owned())]);
    }

    #[test]
    fn a_label_in_a_region_is_read_once() {
        let _macos = force_macos(true);
        let markup = r#"<div id="t" role="status" aria-labelledby="h"><h2 id="h" style="display: block">a</h2>b</div>"#;

        let (tree, ids) = inserted(markup);

        assert_eq!(whole_text(&tree, ids["t"]).as_deref(), Some("a b"));
    }

    #[test]
    fn a_label_from_another_region_is_part_of_the_text_compared() {
        let _macos = force_macos(true);
        let markup = concat!(
            r#"<div id="o" role="status">a <div role="group" aria-labelledby="l"></div></div>"#,
            r#"<div id="l" role="alert"><i id="s">b</i></div>"#
        );
        let (mut document, ids) = page(markup);
        let _ = document.frame_accessibility_tree();

        write(&mut document, &ids, "c");
        let tree = document.frame_accessibility_tree();

        assert_eq!(whole_text(&tree, ids["o"]).as_deref(), Some("a c"));
    }

    #[test]
    fn choosing_another_option_in_a_region_is_a_change() {
        let _macos = force_macos(true);
        let markup = concat!(
            r#"<div id="t" role="status"><select><option>a</option>"#,
            r#"<option id="u">b</option></select></div>"#
        );
        let (mut document, ids) = page(markup);
        let _ = document.frame_accessibility_tree();

        document.set_attribute(ids["u"], "selected", "").unwrap();

        assert_eq!(announced(&document, &ids), [Some("b".to_owned())]);
    }

    #[rstest]
    #[case::macos(true)]
    #[case::elsewhere(false)]
    fn the_parts_of_an_atomic_region_are_not_announced_alone(#[case] macos: bool) {
        let _platform = force_macos(macos);
        let (document, ids) = page(CART);
        let own = document.tree().first_child(ids["t"]).unwrap();
        let nested = document.tree().first_child(ids["s"]).unwrap();

        let tree = document.frame_accessibility_tree();

        let silenced = [own, ids["s"], nested].map(|id| tree.is_silenced(id));
        assert_eq!(silenced, [macos; 3]);
        assert!(!tree.is_silenced(ids["t"]));
    }

    #[rstest]
    #[case::named(
        r#"<div id="t" role="status" aria-label="Cart">2 items</div>"#,
        Some("Cart 2 items")
    )]
    #[case::named_from_content(
        r#"<h1 id="t" aria-live="polite" aria-atomic="true">a</h1>"#,
        Some("a")
    )]
    #[case::inside_a_region(
        r#"<div aria-live="polite"><div id="t" aria-atomic="true">a <b>b</b></div></div>"#,
        Some("a b")
    )]
    #[case::no_region(r#"<div id="t" aria-atomic="true">a</div>"#, None)]
    #[case::not_atomic(r#"<div id="t" role="status" aria-atomic="false">a</div>"#, None)]
    #[case::empty(r#"<div id="t" role="status"></div>"#, None)]
    fn only_an_atomic_element_in_a_region_has_a_whole_text(
        #[case] markup: &str,
        #[case] want: Option<&str>,
    ) {
        let _macos = force_macos(true);
        let (tree, ids) = inserted(markup);

        assert_eq!(whole_text(&tree, ids["t"]).as_deref(), want);
    }

    #[rstest]
    #[case::atomic_false(r#"<span id="t" aria-atomic="false"><i id="s">b</i></span>"#, None)]
    #[case::alert(r#"<div id="t" role="alert"><i id="s">b</i></div>"#, Some("c"))]
    fn a_change_of_a_part_with_its_own_rule_does_not_announce_the_outer_region(
        #[case] part: &str,
        #[case] own: Option<&str>,
    ) {
        let _macos = force_macos(true);
        let markup = format!(r#"<div id="o" role="status">a{part}</div>"#);
        let (mut document, ids) = page(&markup);
        let _ = document.frame_accessibility_tree();

        write(&mut document, &ids, "c");
        let changed = announced(&document, &ids);
        let tree = document.frame_accessibility_tree();
        let text = document.tree().first_child(ids["s"]).unwrap();

        assert_eq!(changed, [None, own.map(str::to_owned)]);
        assert!(!tree.is_silenced(ids["t"]));
        assert_eq!(tree.is_silenced(text), own.is_some());
    }

    #[rstest]
    #[case::inside_an_atomic_region(
        r#"<div id="o" role="status">a <span id="t" aria-busy="true"><i id="s">b</i></span></div>"#,
        "t",
        false,
        vec![Some("a c".to_owned()), None]
    )]
    #[case::a_plain_region(
        r#"<div id="t" aria-live="polite" aria-busy="true">a <i id="s">b</i></div>"#,
        "t",
        false,
        vec![Some("a c".to_owned())]
    )]
    #[case::busy_and_changed_at_once(
        r#"<div id="o" role="log">a <span id="t"><i id="s">b</i></span></div>"#,
        "t",
        true,
        vec![None, Some("c".to_owned())]
    )]
    fn a_change_while_busy_is_announced_once_when_busy_ends(
        #[case] markup: &str,
        #[case] busy: &str,
        #[case] at_once: bool,
        #[case] want: Vec<Option<String>>,
    ) {
        let _macos = force_macos(true);
        let (mut document, ids) = page(markup);
        document.remove_attribute(ids[busy], "aria-busy").unwrap();
        let _ = document.frame_accessibility_tree();
        document
            .set_attribute(ids[busy], "aria-busy", "true")
            .unwrap();
        if !at_once {
            let _ = document.frame_accessibility_tree();
        }

        write(&mut document, &ids, "c");
        let held = announced(&document, &ids);
        document.remove_attribute(ids[busy], "aria-busy").unwrap();
        let ended = announced(&document, &ids);
        document.set_attribute(ids["s"], "title", "x").unwrap();
        let after = announced(&document, &ids);

        let none = vec![None; want.len()];
        assert_eq!((held, ended, after), (none.clone(), want, none));
    }

    #[rstest]
    #[case::plain(r#"<div id="t" aria-live="polite">a</div>"#)]
    fn ending_busy_without_a_change_announces_nothing(#[case] markup: &str) {
        let _macos = force_macos(true);
        let (mut document, ids) = page(markup);
        let _ = document.frame_accessibility_tree();
        document
            .set_attribute(ids["t"], "aria-busy", "true")
            .unwrap();
        let _ = document.frame_accessibility_tree();

        document.remove_attribute(ids["t"], "aria-busy").unwrap();

        assert_eq!(announced(&document, &ids), [None]);
    }

    #[test]
    fn turning_atomic_off_announces_nothing() {
        let _macos = force_macos(true);
        let (mut document, ids) = page(CART);
        let _ = document.frame_accessibility_tree();

        document
            .set_attribute(ids["t"], "aria-atomic", "false")
            .unwrap();
        let tree = document.frame_accessibility_tree();

        assert_eq!(
            [ids["t"], ids["s"]].map(|id| whole_text(&tree, id)),
            [None, None]
        );
    }

    #[rstest]
    #[case::region(r#"<div id="t" aria-live="polite" aria-busy="true">a</div>"#)]
    #[case::below_a_busy_element(
        r#"<div aria-busy="true"><div id="t" aria-live="polite">a</div></div>"#
    )]
    fn a_busy_part_of_a_region_is_not_announced(#[case] markup: &str) {
        let _macos = force_macos(true);
        let (document, ids) = page(markup);

        assert!(document.frame_accessibility_tree().is_silenced(ids["t"]));
    }

    #[test]
    fn busy_silences_nothing_outside_a_live_region() {
        let _macos = force_macos(true);
        let (document, ids) = page(r#"<div id="t" aria-busy="true">a</div>"#);

        assert!(!document.frame_accessibility_tree().is_silenced(ids["t"]));
    }

    #[rstest]
    #[case::macos(true, Direction::None)]
    #[case::elsewhere(false, Direction::Forward)]
    fn a_forced_platform_reaches_the_tree_and_the_selection_of_a_document(
        #[case] macos: bool,
        #[case] direction: Direction,
    ) {
        let _platform = force_macos(macos);
        let (mut document, ids) = page(concat!(
            r#"<div id="t" role="status"><span id="s">a</span></div>"#,
            r#"<input id="i">"#
        ));
        document.seed_text_control_value(ids["i"], "a");

        let silenced = document.frame_accessibility_tree().is_silenced(ids["s"]);
        let read = document
            .text_control(ids["i"])
            .map(TextControlState::direction);

        assert_eq!((silenced, read), (macos, Some(direction)));
    }
}
