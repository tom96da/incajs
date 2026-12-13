// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The accessible description of an element: the description computation of accname, with the
//! element rules of HTML-AAM.

use inca_node::form::{InputKind, input_kind};
use inca_node::tree::{AttributeValue, NodeId, VirtualNode};

use super::AriaReferences;
use super::name::{Context, Source, Walk, flatten};
use super::role::first_child_named;
use crate::DocumentState;

impl DocumentState {
    /// The accessible description of `node`, from the first of these that applies, even when it
    /// gives `""`.
    ///
    /// - `aria-describedby`, when it refers to an element.
    /// - `aria-description`, when it is not blank.
    /// - The first `caption` of a `table`, the content of a `summary` and the `value` of a
    ///   button-like `input`, each unless it already gave the name.
    /// - `title`, unless it already gave the name.
    ///
    /// `""` for a node that is not an element and an unknown id.
    #[must_use]
    pub fn accessible_description(&self, node: NodeId) -> String {
        let Some(element) = self.tree.get(node).filter(|node| node.is_element()) else {
            return String::new();
        };
        self.description_of(node, element, || {
            self.role(node)
                .map_or(Source::Other, |role| self.name_and_source(node, role).1)
        })
    }

    /// [`Self::accessible_description`] of an element, with the step that gave its name, which is
    /// asked for only when a later step needs it.
    pub(super) fn description_of(
        &self,
        node: NodeId,
        element: &VirtualNode,
        name_source: impl FnOnce() -> Source,
    ) -> String {
        let text = self.description_text(node, element, name_source);
        flatten(&text).trim_matches(' ').to_owned()
    }

    fn description_text(
        &self,
        node: NodeId,
        element: &VirtualNode,
        name_source: impl FnOnce() -> Source,
    ) -> String {
        let attribute = |name| element.attributes().get(name).map(AttributeValue::text);
        if self
            .tree
            .aria_elements(node, "aria-describedby")
            .is_some_and(|references| !references.is_empty())
        {
            return Walk::new(self, node)
                .referenced(node, "aria-describedby", Context::default())
                .unwrap_or_default();
        }
        if let Some(text) =
            attribute("aria-description").filter(|text| !text.trim_ascii().is_empty())
        {
            return text;
        }
        let source = name_source();
        self.host_description(node, element, source)
            .or_else(|| {
                attribute("title").filter(|title| !title.is_empty() && source != Source::Title)
            })
            .unwrap_or_default()
    }

    /// The description that the element rules of HTML-AAM give `node`, unless the step it reads
    /// is `name_source`, the one that gave the name.
    fn host_description(
        &self,
        node: NodeId,
        element: &VirtualNode,
        name_source: Source,
    ) -> Option<String> {
        if !element.in_html_namespace() {
            return None;
        }
        let mut walk = Walk::new(self, node);
        match element.local_name() {
            "table" if name_source != Source::Alternative => {
                let caption = first_child_named(&self.tree, element, "caption")?;
                Some(walk.reach(caption, Context::default()).text)
            }
            "summary" if name_source != Source::Content => {
                Some(walk.content(node, Context::default(), false).text)
            }
            "input"
                if name_source != Source::Value
                    && matches!(
                        input_kind(element),
                        InputKind::Submit | InputKind::Reset | InputKind::Button
                    ) =>
            {
                element.attributes().get("value").map(AttributeValue::text)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::page;
    use rstest::rstest;

    /// The accessible description of the element `t` of `markup`.
    fn description_of(markup: &str) -> String {
        let (document, ids) = page(markup);
        document.accessible_description(ids["t"])
    }

    #[rstest]
    #[case::referenced_texts(
        r#"<input id="t" aria-describedby="a b"><p id="a">A</p><p id="b">B</p>"#,
        "A B"
    )]
    #[case::hidden_reference(r#"<input id="t" aria-describedby="a"><p id="a" hidden>A</p>"#, "A")]
    #[case::unmatched_ids_fall_to_the_description(
        r#"<input id="t" aria-describedby="x" aria-description="d">"#,
        "d"
    )]
    #[case::empty_reference_ignores_title(
        r#"<input id="t" aria-describedby="a" title="T"><p id="a"></p>"#,
        ""
    )]
    #[case::labelledby_inside_is_not_followed(
        r#"<input id="t" aria-describedby="a"><p id="a" aria-labelledby="b">A</p><p id="b">B</p>"#,
        "A"
    )]
    fn aria_describedby_gives_the_text_of_the_elements_it_refers_to(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(description_of(markup), want);
    }

    #[rstest]
    #[case::blank_aria_description_falls_to_title(
        r#"<button id="t" aria-description="  " title="T">B</button>"#,
        "T"
    )]
    #[case::title_describes_a_button_named_by_content(
        r#"<button id="t" title="T">B</button>"#,
        "T"
    )]
    #[case::title_that_gave_the_name_is_not_the_description(
        r#"<div id="t" role="group" title="T"></div>"#,
        ""
    )]
    #[case::flattened_and_trimmed(
        r#"<button id="t" aria-description=" a  b&#10;c ">B</button>"#,
        "a b c"
    )]
    fn aria_description_and_title_describe_in_that_order(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(description_of(markup), want);
    }

    #[test]
    fn a_text_node_and_an_unknown_id_have_no_description() {
        let (document, ids) = page(r#"<button id="t">x</button>"#);
        let text = document.tree().first_child(ids["t"]).unwrap();

        assert_eq!(document.accessible_description(text), "");
        assert_eq!(document.accessible_description(9999), "");
    }

    #[rstest]
    #[case::caption_of_a_labelled_table(
        r#"<table id="t" aria-label="n"><caption>C1</caption><caption>C2</caption></table>"#,
        "C1"
    )]
    #[case::caption_that_named_the_table_falls_to_title(
        r#"<table id="t" title="T"><caption>C</caption></table>"#,
        "T"
    )]
    #[case::empty_caption_ignores_title(
        r#"<table id="t" aria-label="n" title="T"><caption></caption></table>"#,
        ""
    )]
    #[case::summary_content_of_a_labelled_summary(
        r#"<details><summary id="t" aria-label="n">S</summary></details>"#,
        "S"
    )]
    #[case::summary_that_named_itself_is_not_described_by_content(
        r#"<details><summary id="t">S</summary></details>"#,
        ""
    )]
    #[case::button_value_of_a_labelled_input(
        r#"<input id="t" type="button" value="v" aria-label="n">"#,
        "v"
    )]
    #[case::submit_value_of_a_labelled_input(
        r#"<input id="t" type="submit" value="v" aria-label="n">"#,
        "v"
    )]
    #[case::reset_value_of_a_labelled_input(
        r#"<input id="t" type="reset" value="v" aria-label="n">"#,
        "v"
    )]
    #[case::value_that_named_the_input_falls_to_title(
        r#"<input id="t" type="button" value="v" title="T">"#,
        "T"
    )]
    #[case::submit_without_value_is_described_by_title(
        r#"<input id="t" type="submit" title="T">"#,
        "T"
    )]
    #[case::aria_description_wins_over_the_caption(
        r#"<table id="t" aria-label="n" aria-description="d"><caption>C</caption></table>"#,
        "d"
    )]
    fn an_element_rule_of_html_describes_unless_it_gave_the_name(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(description_of(markup), want);
    }
}
