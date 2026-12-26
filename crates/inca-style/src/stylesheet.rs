// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The parse of the text of a `<style>` element into rules, and the warnings for what it drops.

use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, ParseErrorKind, Parser, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser,
};

use crate::rule_index::RuleIndex;
use crate::selector::Selectors;
use crate::spec::{style_warning, unknown_key_warning};
use inca_node::tree::AttributeValue;
use inca_node::tree::css_style_key;

/// One qualified rule: its selectors and its declarations in source order.
#[derive(Debug)]
pub(crate) struct Rule {
    pub(crate) selectors: Selectors,
    pub(crate) declarations: Vec<(String, AttributeValue)>,
}

/// The rules of one `<style>` element.
#[derive(Debug, Default)]
pub(crate) struct StyleSheet {
    pub(crate) rules: Vec<Rule>,
    pub(crate) index: RuleIndex,
}

/// The declarations of one rule block and the warnings its invalid declarations raise.
#[derive(Default)]
struct Body {
    declarations: Vec<(String, AttributeValue)>,
    warnings: Vec<String>,
}

/// `text` without its `/* */` comments.
fn without_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find("/*") {
        out.push_str(&rest[..open]);
        let after = &rest[open + 2..];
        rest = after.find("*/").map_or("", |close| &after[close + 2..]);
    }
    out.push_str(rest);
    out
}

/// The value without a trailing `!important`.
fn without_important(value: &str) -> &str {
    match value.rsplit_once('!') {
        Some((head, flag)) if flag.trim_ascii().eq_ignore_ascii_case("important") => {
            head.trim_ascii_end()
        }
        _ => value,
    }
}

impl<'i> DeclarationParser<'i> for Body {
    type Declaration = ();
    type Error = &'static str;

    fn parse_value(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
        _start: &ParserState,
    ) -> Result<(), ParseError<&'static str>> {
        let start = input.position();
        while input.next_including_whitespace_and_comments().is_ok() {}
        let source = without_comments(input.slice_from(start));
        let text = without_important(source.trim_ascii());
        if text.is_empty() {
            return Ok(());
        }
        let name = name.to_ascii_lowercase();
        let value = AttributeValue::String(text.to_owned());
        let Some(key) = css_style_key(&name) else {
            self.warnings.push(unknown_key_warning(&name));
            return Ok(());
        };
        match style_warning(&name, &value) {
            Some(warning) => self.warnings.push(warning),
            None => self.declarations.push((key.to_owned(), value)),
        }
        Ok(())
    }
}

impl AtRuleParser<'_> for Body {
    type Prelude = ();
    type AtRule = ();
    type Error = &'static str;
}

impl QualifiedRuleParser<'_> for Body {
    type Prelude = ();
    type QualifiedRule = ();
    type Error = &'static str;
}

impl RuleBodyItemParser<'_, (), &'static str> for Body {
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        false
    }
}

/// Reads the declarations of a block from `input`: the valid ones in source order and one line
/// for each one that is dropped.
fn read_body(input: &mut Parser<'_>) -> (Vec<(String, AttributeValue)>, Vec<String>) {
    let mut body = Body::default();
    let mut invalid = Vec::new();
    for item in RuleBodyParser::new(input, &mut body) {
        if let Err((_, source, _)) = item {
            invalid.push(format!(
                "ignoring the declaration `{}`",
                source.trim_end_matches(|c: char| c == ';' || c.is_ascii_whitespace())
            ));
        }
    }
    let Body {
        declarations,
        mut warnings,
    } = body;
    warnings.extend(invalid);
    (declarations, warnings)
}

/// The declarations of the text of a `style` attribute and one line for each one it drops.
pub(crate) fn declarations(text: &str) -> (Vec<(String, AttributeValue)>, Vec<String>) {
    read_body(&mut Parser::new(text))
}

/// Reads the qualified rules of a sheet. An at-rule keeps the trait's default and is rejected.
struct Rules;

impl<'i> QualifiedRuleParser<'i> for Rules {
    type Prelude = Selectors;
    type QualifiedRule = (Rule, Vec<String>);
    type Error = &'static str;

    fn parse_prelude(
        &mut self,
        input: &mut Parser<'i>,
    ) -> Result<Selectors, ParseError<&'static str>> {
        let start = input.position();
        while input.next_including_whitespace_and_comments().is_ok() {}
        let text = input.slice_from(start);
        Selectors::parse(text).map_err(|error| ParseError::custom(error.reason()))
    }

    fn parse_block(
        &mut self,
        selectors: Selectors,
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(Rule, Vec<String>), ParseError<&'static str>> {
        let (declarations, warnings) = read_body(input);
        Ok((
            Rule {
                selectors,
                declarations,
            },
            warnings,
        ))
    }
}

impl AtRuleParser<'_> for Rules {
    type Prelude = ();
    type AtRule = (Rule, Vec<String>);
    type Error = &'static str;
}

/// The name of the at-rule that `source` starts with, `@` included.
fn at_rule_name(source: &str) -> &str {
    let end = source[1..]
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .map_or(source.len(), |end| end + 1);
    &source[..end]
}

impl StyleSheet {
    /// The user agent sheet: the focus ring, the appearance, margins and ring offset of a
    /// checkbox and a radio button, the appearance and margin of a range, and the look of a
    /// `select`. Measured in Chromium 153.
    pub(crate) fn user_agent() -> Self {
        Self::parse(concat!(
            ":focus-visible { outline: 1px auto #101010 }\n",
            "a[href]:focus-visible { outline-offset: 1px }\n",
            "input:is([type=checkbox i], [type=radio i]) { appearance: auto }\n",
            "input[type=checkbox i] { margin-top: 3px; margin-right: 3px; ",
            "margin-bottom: 3px; margin-left: 4px }\n",
            "input[type=radio i] { margin-top: 3px; margin-right: 3px; ",
            "margin-bottom: 0px; margin-left: 5px }\n",
            "input:is([type=checkbox i], [type=radio i]):focus-visible { outline-offset: 2px }\n",
            "input[type=range i] { appearance: auto; margin: 2px }\n",
            "select { appearance: auto; font-size: 13.333333px }\n",
            "select:disabled { color: rgb(128, 128, 128); opacity: 0.7 }",
        ))
        .0
    }

    /// The rules of `text` and one line for each rule, at-rule or declaration it drops.
    pub(crate) fn parse(text: &str) -> (Self, Vec<String>) {
        let mut input = Parser::new(text);
        let mut rules = Vec::new();
        let mut warnings = Vec::new();
        for item in StyleSheetParser::new(&mut input, &mut Rules) {
            match item {
                Ok((rule, dropped)) => {
                    rules.push(rule);
                    warnings.extend(dropped.into_iter().map(|line| format!("{line} in <style>")));
                }
                Err((_, source, _)) if source.starts_with('@') => {
                    let name = at_rule_name(source);
                    warnings.push(format!("ignoring the at-rule `{name}` in <style>"));
                }
                Err((error, source, _)) => {
                    let prelude = source.split('{').next().unwrap_or(source).trim_ascii();
                    let reason = match error.kind {
                        ParseErrorKind::Custom(reason) => reason,
                        ParseErrorKind::Basic(_) => "it has no block",
                    };
                    warnings.push(format!(
                        "ignoring the rule `{prelude}` in <style>: {reason}"
                    ));
                }
            }
        }
        let index = RuleIndex::build(&rules);
        (Self { rules, index }, warnings)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use std::borrow::Cow;

    use crate::spec::{ColorSpec, OutlineSpec, OutlineStyleSpec};
    use crate::tests::{Fixture, text};
    use crate::{build_spec, set_style};
    use inca_node::tree::{AttributeValue, NodeId};

    #[test]
    fn an_invalid_declaration_keeps_the_earlier_value_of_its_key() {
        let mut f = Fixture::new();
        f.sheet(".a { width: 10px; width: bogus }");
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), Some(text("10px")));
    }

    #[test]
    fn an_invalid_declaration_warns() {
        let mut f = Fixture::new();
        f.sheet(".a { width: bogus }");

        assert_eq!(
            f.cache.take_style_warnings(&f.tree),
            ["ignoring unsupported value for style key `width` in <style>"]
        );
    }

    #[test]
    fn a_declaration_without_a_colon_warns() {
        let mut f = Fixture::new();
        f.sheet(".a { width 10px; height: 2px }");

        assert_eq!(
            f.cache.take_style_warnings(&f.tree),
            ["ignoring the declaration `width 10px` in <style>"]
        );
    }

    #[test]
    fn a_declaration_after_one_without_a_colon_still_applies() {
        let mut f = Fixture::new();
        f.sheet(".a { width 10px; height: 2px }");
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "height"), Some(text("2px")));
    }

    #[test]
    fn a_declaration_name_ignores_case() {
        let mut f = Fixture::new();
        f.sheet(".a { WIDTH: 1px }");
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), Some(text("1px")));
    }

    #[test]
    fn an_empty_value_is_dropped_silently() {
        let mut f = Fixture::new();
        f.sheet(".a { width: ; height: 2px }");
        let a = f.boxed("a");

        assert_eq!(f.cache.take_style_warnings(&f.tree), Vec::<String>::new());
        assert_eq!(f.computed(a, "width"), None);
    }

    #[rstest]
    #[case::around_the_value(".a { width: /* c */ 10px /* d */ }")]
    #[case::unterminated(".a { width: 10px /* c }")]
    #[case::before_important(".a { width: 10px /* c */ !important }")]
    fn a_comment_inside_a_value_is_skipped(#[case] css: &str) {
        let mut f = Fixture::new();
        f.sheet(css);
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), Some(text("10px")));
    }

    #[test]
    fn a_comment_before_a_selector_is_skipped() {
        let mut f = Fixture::new();
        f.sheet("/* c */ .a { width: 1px }");
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), Some(text("1px")));
    }

    #[rstest]
    #[case::unknown_pseudo_class(
        "a:foo { width: 1px } .a { width: 2px }",
        "ignoring the rule `a:foo` in <style>: it names an unknown pseudo-class or pseudo-element"
    )]
    #[case::missing_block(
        ".a { width: 2px } .c",
        "ignoring the rule `.c` in <style>: it has no block"
    )]
    #[case::prelude_with_a_colon(
        r#"a[title="x: y"]:foo { width: 1px }"#,
        concat!(
            "ignoring the rule `a[title=\"x: y\"]:foo` in <style>: ",
            "it names an unknown pseudo-class or pseudo-element",
        )
    )]
    fn an_invalid_rule_warns(#[case] css: &str, #[case] warning: &str) {
        let mut f = Fixture::new();
        f.sheet(css);

        assert_eq!(f.cache.take_style_warnings(&f.tree), [warning]);
    }

    #[test]
    fn a_rule_after_an_invalid_rule_still_applies() {
        let mut f = Fixture::new();
        f.sheet("a:foo { width: 1px } .a { width: 2px }");
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), Some(text("2px")));
    }

    #[test]
    fn an_at_rule_is_skipped_with_its_block() {
        let mut f = Fixture::new();
        f.sheet("@media (min-width: 1px) { .a { width: 1px } } .a { height: 2px }");
        let a = f.boxed("a");

        assert_eq!(
            f.cache.take_style_warnings(&f.tree),
            ["ignoring the at-rule `@media` in <style>"]
        );
        assert_eq!(f.computed(a, "width"), None);
        assert_eq!(f.computed(a, "height"), Some(text("2px")));
    }

    #[test]
    fn a_rule_takes_an_overflowing_opacity_number() {
        let mut f = Fixture::new();
        f.sheet(".a { opacity: 1e999 }");
        let a = f.boxed("a");

        assert_eq!(
            build_spec(&f.tree, &f.cache, a).unwrap().style.opacity,
            Some(1.0)
        );
    }

    #[test]
    fn a_rule_takes_a_percentage_opacity() {
        let mut f = Fixture::new();
        f.sheet(".a { opacity: 50% }");
        let a = f.boxed("a");

        assert_eq!(
            build_spec(&f.tree, &f.cache, a).unwrap().style.opacity,
            Some(0.5)
        );
    }

    #[test]
    fn important_applies_at_normal_importance() {
        let mut f = Fixture::new();
        f.sheet("#a { width: 5px !important } .a { width: 9px }");
        let a = f.boxed("a");

        assert_eq!(f.computed(a, "width"), Some(text("5px")));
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

    fn toggle(f: &mut Fixture, input_type: &str) -> NodeId {
        let id = f.add(f.root, "input", "t");
        f.attr(id, "type", input_type);
        id
    }

    fn margins(f: &Fixture, id: NodeId) -> [Option<AttributeValue>; 4] {
        ["margin_top", "margin_right", "margin_bottom", "margin_left"]
            .map(|key| f.computed(id, key))
    }

    #[rstest]
    #[case::checkbox("checkbox", ["3px", "3px", "3px", "4px"])]
    #[case::radio("radio", ["3px", "3px", "0px", "5px"])]
    #[case::type_in_capitals("CHECKBOX", ["3px", "3px", "3px", "4px"])]
    fn a_toggle_gets_the_user_agent_margins(#[case] input_type: &str, #[case] want: [&str; 4]) {
        let mut f = Fixture::new();
        let id = toggle(&mut f, input_type);

        assert_eq!(margins(&f, id), want.map(|value| Some(text(value))));
    }

    #[rstest]
    #[case::sheet("input { margin: 0 }", "")]
    #[case::inline("", "0")]
    fn an_author_margin_replaces_the_user_agent_margins(#[case] css: &str, #[case] inline: &str) {
        let mut f = Fixture::new();
        f.sheet(css);
        let id = toggle(&mut f, "checkbox");
        set_style(&mut f.tree, id, "margin", inline).unwrap();

        let spec = build_spec(&f.tree, &f.cache, id).unwrap();

        assert_eq!(
            crate::tests::sides(spec.style.margin),
            [Some(crate::LengthSpec::Px(0.0)); 4]
        );
    }

    #[rstest]
    #[case::checkbox("input", "checkbox", "auto", 2.0)]
    #[case::radio("input", "radio", "auto", 2.0)]
    #[case::plain_checkbox("input", "checkbox", "none", 2.0)]
    #[case::plain_radio("input", "radio", "none", 2.0)]
    #[case::div("div", "checkbox", "auto", 0.0)]
    fn the_ring_of_a_toggle_sits_two_pixels_out(
        #[case] tag: &str,
        #[case] input_type: &str,
        #[case] appearance: &str,
        #[case] offset: f64,
    ) {
        let mut f = Fixture::new();
        let id = f.add(f.root, tag, "t");
        f.attr(id, "type", input_type);
        set_style(&mut f.tree, id, "appearance", appearance).unwrap();
        focus_visibly(&mut f, id);

        assert_eq!(
            outline_of(&f, id),
            Some(ring(OutlineStyleSpec::Auto, 1.0, offset))
        );
    }
}
