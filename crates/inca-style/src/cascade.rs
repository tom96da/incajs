// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The computed style of a node: the rules of the `<style>` elements merged with the node's own
//! style, the cache and the warnings.

use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;

use crate::selector::StateFlags;
use crate::shorthand::{apply, shorthands_first};
use crate::spec::{ElementSpec, build_spec};
use crate::stylesheet::{Rule, StyleSheet};
use inca_node::tree::{NodeId, NodeKind, StyleMap, VirtualNode, VirtualTree};

/// The user agent sheet and the sheets of the connected `<style>` elements, kept until the tree
/// changes, and the last element spec. It lives beside the tree and every read takes the tree it
/// was built from.
// A cache of plain data, borrowed only while the cascade runs.
#[allow(clippy::disallowed_types)]
#[derive(Debug)]
pub struct StyleCache {
    user_agent: StyleSheet,
    collected: std::cell::RefCell<Collected>,
    /// The spec [`Self::spec`] built last, with its root and the two change counters of the tree
    /// it was built at.
    spec: std::cell::RefCell<Option<(SpecKey, Option<Rc<ElementSpec>>)>>,
}

/// The root of a kept spec, then the generation and the interaction generation of its tree.
type SpecKey = (NodeId, u64, u64);

impl Default for StyleCache {
    // A cache of plain data, borrowed only while the cascade runs.
    #[allow(clippy::disallowed_types)]
    fn default() -> Self {
        Self {
            user_agent: StyleSheet::user_agent(),
            collected: std::cell::RefCell::default(),
            spec: std::cell::RefCell::default(),
        }
    }
}

#[derive(Debug, Default)]
struct Collected {
    /// The generation of the tree the cache was built for.
    generation: Option<u64>,
    /// The sheets in tree order.
    sheets: Vec<Rc<StyleSheet>>,
    /// The state flags of the rules of every sheet.
    flags: StateFlags,
    /// The text each `<style>` element had when its sheet was parsed.
    parsed: HashMap<NodeId, (String, Rc<StyleSheet>)>,
    /// The warning lines of the parses nobody has taken yet.
    warnings: Vec<String>,
}

/// The connected `<style>` elements in tree order. None while the tree has no document.
fn style_elements(tree: &VirtualTree) -> Vec<NodeId> {
    let mut found = Vec::new();
    let mut pending: Vec<NodeId> = tree.document().into_iter().collect();
    while let Some(id) = pending.pop() {
        let Some(node) = tree.get(id) else { continue };
        if node.is_style() {
            found.push(id);
            // The children of a `<style>` element are its text.
            continue;
        }
        pending.extend(node.children().iter().rev());
    }
    found
}

/// The data of the text children of `id`, in order.
fn child_text(tree: &VirtualTree, id: NodeId) -> String {
    tree.get(id)
        .into_iter()
        .flat_map(VirtualNode::children)
        .filter_map(|&child| tree.get(child))
        .filter(|child| child.kind() == NodeKind::Text)
        .map(VirtualNode::data)
        .collect()
}

impl StyleCache {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Collects the sheets again when the tree changed. A sheet whose text is unchanged keeps its
    /// parse.
    fn refresh(&self, tree: &VirtualTree) {
        let mut cache = self.collected.borrow_mut();
        if cache.generation == Some(tree.generation()) {
            return;
        }
        cache.generation = Some(tree.generation());
        let mut sheets = Vec::new();
        let mut parsed = HashMap::new();
        for id in style_elements(tree) {
            let text = child_text(tree, id);
            let entry = match cache.parsed.remove(&id) {
                Some((old, sheet)) if old == text => (old, sheet),
                _ => {
                    let (sheet, warnings) = StyleSheet::parse(&text);
                    cache.warnings.extend(warnings);
                    (text, Rc::new(sheet))
                }
            };
            sheets.push(Rc::clone(&entry.1));
            parsed.insert(id, entry);
        }
        cache.flags = std::iter::once(&self.user_agent)
            .chain(sheets.iter().map(|sheet| &**sheet))
            .flat_map(|sheet| &sheet.rules)
            .fold(StateFlags::default(), |all, rule| {
                all.merge(rule.selectors.flags())
            });
        cache.sheets = sheets;
        cache.parsed = parsed;
    }

    /// The element spec of `root` and its subtree, as [`build_spec`] gives it. It is built once and
    /// kept until the tree or its interaction state changes.
    #[must_use]
    pub fn spec(&self, tree: &VirtualTree, root: NodeId) -> Option<Rc<ElementSpec>> {
        let key = (root, tree.generation(), tree.interaction_generation());
        if let Some((kept, spec)) = &*self.spec.borrow()
            && *kept == key
        {
            return spec.clone();
        }
        let spec = build_spec(tree, self, root).map(Rc::new);
        *self.spec.borrow_mut() = Some((key, spec.clone()));
        spec
    }

    /// Whether a connected `<style>` rule names `:hover` or `:active`.
    #[must_use]
    pub fn uses_pointer_state(&self, tree: &VirtualTree) -> bool {
        self.sheet_flags(tree).pointer
    }

    /// The state flags of the user agent sheet and the connected sheets.
    fn sheet_flags(&self, tree: &VirtualTree) -> StateFlags {
        self.refresh(tree);
        self.collected.borrow().flags
    }

    /// The warning lines of the sheet parses since the last call. A sheet with unchanged text
    /// adds none.
    pub fn take_style_warnings(&mut self, tree: &VirtualTree) -> Vec<String> {
        self.refresh(tree);
        std::mem::take(&mut self.collected.get_mut().warnings)
    }

    /// The style of `id` after the rules apply: the matching declarations of the user agent sheet,
    /// then those of the connected `<style>` elements by specificity, sheet order and rule order,
    /// and the node's own style last. An empty own value is ignored. A declaration of a shorthand
    /// replaces the longhands set before it. A node that no rule styles and an unknown id give the
    /// node's own map, as does any node but the indicated focused one in a tree without a `<style>`
    /// element.
    #[must_use]
    pub fn computed_style<'a>(&self, tree: &'a VirtualTree, id: NodeId) -> Cow<'a, StyleMap> {
        let Some(node) = tree.get(id) else {
            return Cow::Owned(StyleMap::new());
        };
        self.refresh(tree);
        let sheets = self.collected.borrow().sheets.clone();
        let indicated = tree.is_focus_indicated(id);
        if sheets.is_empty() && !indicated {
            return Cow::Borrowed(node.style_props());
        }
        let mut matched: Vec<(bool, u32, usize, usize, &Rule)> = Vec::new();
        let user_agent = indicated.then_some(&self.user_agent).into_iter();
        for (author, sheet_index, sheet) in user_agent.map(|sheet| (false, 0, sheet)).chain(
            sheets
                .iter()
                .enumerate()
                .map(|(i, sheet)| (true, i, &**sheet)),
        ) {
            for (rule_index, rule) in sheet.rules.iter().enumerate() {
                if let Some(specificity) = rule.selectors.specificity_of_match(tree, id) {
                    matched.push((author, specificity, sheet_index, rule_index, rule));
                }
            }
        }
        matched.sort_by_key(|&(author, specificity, sheet_index, rule_index, _)| {
            (author, specificity, sheet_index, rule_index)
        });
        if matched.is_empty() {
            return Cow::Borrowed(node.style_props());
        }
        let mut computed = StyleMap::new();
        for (_, _, _, _, rule) in matched {
            for (key, value) in &rule.declarations {
                apply(&mut computed, key, value);
            }
        }
        for (key, value) in shorthands_first(node.style_props()) {
            // An empty inline value removes the inline declaration.
            if value.as_str() == Some("") {
                continue;
            }
            apply(&mut computed, key, value);
        }
        Cow::Owned(computed)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::build_spec;
    use crate::set_style;
    use crate::spec::{ColorSpec, OutlineSpec, OutlineStyleSpec};
    use crate::tests::{Fixture, SVG, node, num, text};
    use inca_node::tree::{FRAGMENT_TAG, TEXT_TAG};

    #[rstest]
    #[case::hover(":hover")]
    #[case::active(":active")]
    #[case::negated(":not(:hover)")]
    #[case::inside_is(":is(.a:hover)")]
    #[case::nested_in_has("div:has(:active)")]
    fn uses_pointer_state_is_true_when_a_rule_names_the_state(#[case] selector: &str) {
        let mut f = Fixture::new();
        f.sheet(&format!("{selector} {{ width: 1px }}"));

        assert!(f.cache.uses_pointer_state(&f.tree));
    }

    #[rstest]
    #[case::no_rule("")]
    #[case::a_focus_rule(":focus { width: 1px }")]
    #[case::host_context(":host-context(a:hover) { width: 1px }")]
    fn uses_pointer_state_is_false_when_no_rule_names_the_state(#[case] css: &str) {
        let mut f = Fixture::new();
        f.sheet(css);

        assert!(!f.cache.uses_pointer_state(&f.tree));
    }

    #[rstest]
    #[case::two_rules(":focus { width: 1px } :hover { width: 2px }")]
    #[case::one_selector(":focus:hover { width: 1px }")]
    fn sheet_flags_keep_the_pointer_kind_of_a_mixed_rule(#[case] css: &str) {
        let mut f = Fixture::new();
        f.sheet(css);

        assert!(f.cache.uses_pointer_state(&f.tree));
    }

    #[test]
    fn a_rule_applies_its_declarations_to_a_matching_node() {
        let mut f = Fixture::new();
        f.sheet(".a { width: 40px }");
        let a = f.boxed("a");
        let b = f.boxed("b");

        assert_eq!(f.computed(a, "width"), Some(text("40px")));
        assert_eq!(f.computed(b, "width"), None);
    }

    #[test]
    fn a_higher_specificity_beats_a_later_rule() {
        let mut f = Fixture::new();
        f.sheet("#a { width: 1px } .a { width: 2px }");
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), Some(text("1px")));
    }

    #[test]
    fn the_later_sheet_wins_at_equal_specificity() {
        let mut f = Fixture::new();
        f.sheet(".a { width: 1px }");
        f.sheet(".a { width: 2px }");
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), Some(text("2px")));
    }

    #[test]
    fn the_inline_style_beats_every_rule() {
        let mut f = Fixture::new();
        f.sheet("#a.a { width: 1px }");
        let a = f.boxed("a");
        set_style(&mut f.tree, a, "width", 50.0).unwrap();

        assert_eq!(f.computed(a, "width"), Some(num(50.0)));
    }

    #[test]
    fn an_empty_inline_value_keeps_the_rule_value() {
        let mut f = Fixture::new();
        f.sheet(".a { display: flex }");
        let a = f.boxed("a");
        set_style(&mut f.tree, a, "display", "").unwrap();

        assert_eq!(f.computed(a, "display"), Some(text("flex")));
    }

    /// Focuses `node` with its focus indicated.
    fn focus_visibly(f: &mut Fixture, node: NodeId) {
        f.tree.set_focus(Some(node));
        f.tree.set_focus_indicated(true);
    }

    fn outline_of(f: &Fixture, node: NodeId) -> Option<OutlineSpec> {
        build_spec(&f.tree, &f.cache, node).unwrap().style.outline
    }

    fn ring(style: OutlineStyleSpec, width: f64, offset: f64) -> OutlineSpec {
        OutlineSpec {
            style,
            width,
            offset,
            color: Some(ColorSpec::opaque(0x10_10_10)),
        }
    }

    #[test]
    fn an_indicated_focused_node_gets_the_user_agent_ring_without_a_style_element() {
        let mut f = Fixture::new();
        let a = f.boxed("a");
        focus_visibly(&mut f, a);

        assert_eq!(
            outline_of(&f, a),
            Some(ring(OutlineStyleSpec::Auto, 1.0, 0.0))
        );
    }

    #[test]
    fn a_focused_node_without_indication_gets_no_ring() {
        let mut f = Fixture::new();
        let a = f.boxed("a");
        f.tree.set_focus(Some(a));

        assert_eq!(outline_of(&f, a), None);
    }

    #[test]
    fn a_node_that_is_not_the_indicated_focus_borrows_its_inline_map() {
        let mut f = Fixture::new();
        let a = f.boxed("a");
        let b = f.boxed("b");
        focus_visibly(&mut f, a);

        assert!(matches!(
            f.cache.computed_style(&f.tree, b),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn an_author_focus_visible_rule_restyles_the_ring_on_the_user_agent_width_and_color() {
        let mut f = Fixture::new();
        f.sheet(":focus-visible { outline-style: solid }");
        let a = f.boxed("a");
        focus_visibly(&mut f, a);

        assert_eq!(
            outline_of(&f, a),
            Some(ring(OutlineStyleSpec::Solid, 1.0, 0.0))
        );
    }

    #[rstest]
    #[case::link("a", true, 1.0)]
    #[case::link_without_href("a", false, 0.0)]
    #[case::button("button", false, 0.0)]
    #[case::div("div", false, 0.0)]
    #[case::div_with_href("div", true, 0.0)]
    fn the_ring_of_a_link_with_an_href_sits_one_pixel_out(
        #[case] tag: &str,
        #[case] href: bool,
        #[case] offset: f64,
    ) {
        let mut f = Fixture::new();
        let a = f.add(f.root, tag, "a");
        if href {
            f.attr(a, "href", "#");
        }
        focus_visibly(&mut f, a);

        assert_eq!(
            outline_of(&f, a),
            Some(ring(OutlineStyleSpec::Auto, 1.0, offset))
        );
    }

    #[rstest]
    #[case::focus(":focus")]
    #[case::lower_specificity("*")]
    fn an_author_rule_removes_the_ring_whatever_its_specificity(#[case] selector: &str) {
        let mut f = Fixture::new();
        f.sheet(&format!("{selector} {{ outline: none }}"));
        let a = f.boxed("a");
        focus_visibly(&mut f, a);

        assert_eq!(outline_of(&f, a), None);
    }

    #[test]
    fn an_inline_outline_removes_the_ring() {
        let mut f = Fixture::new();
        let a = f.boxed("a");
        set_style(&mut f.tree, a, "outline", "none").unwrap();
        focus_visibly(&mut f, a);

        assert_eq!(outline_of(&f, a), None);
    }

    #[test]
    fn an_svg_style_element_applies_its_rules() {
        let mut f = Fixture::new();
        let style = f.tree.create_element_ns(Some(SVG), None, "style").unwrap();
        let css = f.tree.create_node("#text").unwrap();
        f.tree.set_data(css, ".a { width: 40px }").unwrap();
        f.tree.append_child(style, css).unwrap();
        f.tree.append_child(f.root, style).unwrap();
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), Some(text("40px")));
    }

    #[test]
    fn a_style_element_applies_once_it_is_connected() {
        let mut f = Fixture::new();
        let (style, _) = f.sheet(".a { width: 1px }");
        let a = f.boxed("a");
        f.tree.remove_child(f.root, style).unwrap();
        let detached = f.computed(a, "width");
        f.tree.append_child(f.root, style).unwrap();

        assert_eq!(detached, None);
        assert_eq!(f.computed(a, "width"), Some(text("1px")));
    }

    #[test]
    fn editing_the_sheet_text_changes_the_next_read() {
        let mut f = Fixture::new();
        let (_, text_node) = f.sheet(".a { width: 1px }");
        let a = f.boxed("a");
        let before = f.computed(a, "width");
        f.tree.set_data(text_node, ".a { width: 2px }").unwrap();

        assert_eq!(before, Some(text("1px")));
        assert_eq!(f.computed(a, "width"), Some(text("2px")));
    }

    #[test]
    fn a_sheet_warns_once_while_its_text_stays() {
        let mut f = Fixture::new();
        f.sheet(".a { bogus: 1 }");
        let a = f.boxed("a");
        let first = f.cache.take_style_warnings(&f.tree);
        set_style(&mut f.tree, a, "width", 1.0).unwrap();

        assert_eq!(first, ["ignoring unknown style key `bogus` in <style>"]);
        assert_eq!(f.cache.take_style_warnings(&f.tree), Vec::<String>::new());
    }

    #[test]
    fn a_node_without_a_sheet_in_the_tree_borrows_its_inline_map() {
        let mut f = Fixture::new();
        let a = f.boxed("a");
        set_style(&mut f.tree, a, "width", 1.0).unwrap();

        assert!(matches!(f.cache.computed_style(&f.tree, a), Cow::Borrowed(map) if map.len() == 1));
    }

    #[test]
    fn a_node_no_rule_styles_borrows_its_inline_map() {
        let mut f = Fixture::new();
        f.sheet(".a { width: 1px }");
        let b = f.boxed("b");

        assert!(matches!(
            f.cache.computed_style(&f.tree, b),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn a_style_tag_in_capitals_holds_no_rules() {
        let mut f = Fixture::new();
        let style = f.add(f.root, "STYLE", "sheet");
        let text_node = f.tree.create_node(TEXT_TAG).unwrap();
        f.tree.set_data(text_node, ".a { width: 1px }").unwrap();
        f.tree.append_child(style, text_node).unwrap();
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), None);
    }

    #[test]
    fn a_comment_child_of_a_style_element_is_not_sheet_text() {
        let mut f = Fixture::new();
        let (style, _) = f.sheet(".a { height: 2px }");
        let comment = f.tree.create_node("#comment").unwrap();
        f.tree.set_data(comment, ".a { width: 9px }").unwrap();
        f.tree.append_child(style, comment).unwrap();
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), None);
        assert_eq!(f.computed(a, "height"), Some(text("2px")));
    }

    #[test]
    fn a_style_element_inside_a_style_element_holds_no_rules() {
        let mut f = Fixture::new();
        let (outer, _) = f.sheet("");
        let inner = f.tree.create_node("style").unwrap();
        let text_node = f.tree.create_node(TEXT_TAG).unwrap();
        f.tree.set_data(text_node, ".a { width: 1px }").unwrap();
        f.tree.append_child(inner, text_node).unwrap();
        f.tree.append_child(outer, inner).unwrap();
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), None);
    }

    #[test]
    fn sheets_apply_in_tree_order_not_creation_order() {
        let mut f = Fixture::new();
        let (first, _) = f.sheet(".a { width: 1px }");
        let (second, _) = f.sheet(".a { width: 2px }");
        f.tree.insert_before(f.root, second, Some(first)).unwrap();
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), Some(text("1px")));
    }

    #[test]
    fn a_style_applies_while_the_document_element_hangs_under_the_document() {
        let (mut f, document) = Fixture::with_document();
        f.sheet(".a { width: 1px }");
        let a = f.boxed("a");
        let hung = f.computed(a, "width");
        f.tree.remove_child(document, f.root).unwrap();

        assert_eq!(hung, Some(text("1px")));
        assert_eq!(f.computed(a, "width"), None);
    }

    #[test]
    fn a_style_in_head_applies_its_rules_to_an_element_in_body() {
        let (mut f, document) = Fixture::with_document();
        let html = node(&mut f.tree, "html");
        f.tree.replace_child(document, html, f.root).unwrap();
        let head = f.add(html, "head", "head");
        let body = f.add(html, "body", "body");
        let style = f.add(head, "style", "sheet");
        let css = node(&mut f.tree, TEXT_TAG);
        f.tree.set_data(css, ".a { width: 1px }").unwrap();
        f.tree.append_child(style, css).unwrap();
        let a = f.add(body, "div", "a");
        f.attr(a, "class", "a");

        assert_eq!(f.computed(a, "width"), Some(text("1px")));
    }

    #[test]
    fn a_tree_without_a_document_collects_no_sheet() {
        let mut tree = VirtualTree::new();
        let top = node(&mut tree, "div");
        let style = node(&mut tree, "style");
        let css = node(&mut tree, TEXT_TAG);
        tree.set_data(css, ".a { width: 1px }").unwrap();
        tree.append_child(style, css).unwrap();
        tree.append_child(top, style).unwrap();
        let a = node(&mut tree, "div");
        tree.set_attribute(a, "class", "a").unwrap();
        tree.append_child(top, a).unwrap();

        assert_eq!(
            StyleCache::new().computed_style(&tree, a).get("width"),
            None
        );
    }

    #[test]
    fn a_fragment_with_a_style_applies_its_rule_once_moved_into_the_tree() {
        let mut f = Fixture::new();
        let a = f.add(f.root, "div", "a");
        f.attr(a, "class", "a");
        let fragment = node(&mut f.tree, FRAGMENT_TAG);
        let style = node(&mut f.tree, "style");
        let css = node(&mut f.tree, TEXT_TAG);
        f.tree.set_data(css, ".a { width: 1px }").unwrap();
        f.tree.append_child(style, css).unwrap();
        f.tree.append_child(fragment, style).unwrap();
        let inside = f.cache.computed_style(&f.tree, a).get("width").cloned();

        f.tree.append_child(f.root, fragment).unwrap();

        assert_eq!(inside, None);
        assert_eq!(
            f.cache.computed_style(&f.tree, a).get("width"),
            Some(&text("1px"))
        );
    }

    #[test]
    fn a_loose_style_applies_its_rule_once_appended_under_the_document_element() {
        let mut f = Fixture::new();
        let a = f.add(f.root, "div", "a");
        f.attr(a, "class", "a");
        let style = node(&mut f.tree, "style");
        let css = node(&mut f.tree, TEXT_TAG);
        f.tree.set_data(css, ".a { width: 1px }").unwrap();
        f.tree.append_child(style, css).unwrap();
        let loose = f.cache.computed_style(&f.tree, a).get("width").cloned();

        f.tree.append_child(f.root, style).unwrap();

        assert_eq!(loose, None);
        assert_eq!(
            f.cache.computed_style(&f.tree, a).get("width"),
            Some(&text("1px"))
        );
    }

    #[rstest]
    #[case::style(false)]
    #[case::its_text(true)]
    fn removing_a_connected_style_stops_its_rules(#[case] remove_text: bool) {
        let mut f = Fixture::new();
        let (style, css) = f.sheet(".a { width: 1px }");
        let a = f.add(f.root, "div", "a");
        f.attr(a, "class", "a");
        let applied = f.cache.computed_style(&f.tree, a).get("width").cloned();

        if remove_text {
            f.tree.remove_child(style, css).unwrap();
        } else {
            f.tree.remove_child(f.root, style).unwrap();
        }

        assert_eq!(applied, Some(text("1px")));
        assert_eq!(f.cache.computed_style(&f.tree, a).get("width"), None);
    }

    #[test]
    fn a_style_in_a_content_applies_no_rule() {
        let mut f = Fixture::new();
        let template = f.add(f.root, "template", "template");
        let content = f.tree.template_content(template).unwrap();
        let style = node(&mut f.tree, "style");
        let rules = node(&mut f.tree, "#text");
        f.tree.set_data(rules, "div { width: 9px }").unwrap();
        f.tree.append_child(style, rules).unwrap();
        f.tree.append_child(content, style).unwrap();
        let target = f.boxed("target");

        assert_eq!(f.computed(target, "width"), None);
    }

    #[test]
    fn a_style_in_the_children_of_a_connected_template_applies() {
        let mut f = Fixture::new();
        let template = f.add(f.root, "template", "template");
        let style = f.add(template, "style", "sheet");
        let rules = node(&mut f.tree, "#text");
        f.tree.set_data(rules, "div { width: 9px }").unwrap();
        f.tree.append_child(style, rules).unwrap();
        let target = f.boxed("target");

        assert_eq!(f.computed(target, "width"), Some(text("9px")));
    }

    #[test]
    fn the_kept_spec_equals_the_built_spec() {
        let mut f = Fixture::new();
        f.add(f.root, "div", "child");

        let kept = f.cache.spec(&f.tree, f.root).unwrap();

        assert_eq!(*kept, build_spec(&f.tree, &f.cache, f.root).unwrap());
    }

    #[test]
    fn the_kept_spec_of_an_unknown_root_is_none() {
        let f = Fixture::new();

        assert!(f.cache.spec(&f.tree, 999).is_none());
    }

    #[rstest]
    #[case::nothing(|_: &mut Fixture| {}, true)]
    #[case::the_tree(|f: &mut Fixture| f.tree.set_attribute(f.root, "class", "c").unwrap(), false)]
    #[case::the_interaction_state(|f: &mut Fixture| { f.tree.set_hover_path(&[f.root]); }, false)]
    fn the_spec_is_kept_until_the_tree_or_its_interaction_state_changes(
        #[case] change: fn(&mut Fixture),
        #[case] kept: bool,
    ) {
        let mut f = Fixture::new();
        let first = f.cache.spec(&f.tree, f.root).unwrap();

        change(&mut f);

        let second = f.cache.spec(&f.tree, f.root).unwrap();
        assert_eq!(Rc::ptr_eq(&first, &second), kept);
    }

    #[test]
    fn the_kept_spec_follows_the_root_asked_for() {
        let mut f = Fixture::new();
        let child = f.add(f.root, "div", "child");
        f.cache.spec(&f.tree, f.root).unwrap();

        assert_eq!(f.cache.spec(&f.tree, child).unwrap().id, child);
    }
}
