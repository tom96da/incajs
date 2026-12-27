// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The element rules of HTML-AAM that name an element from its labels, its attributes and its
//! captions.

use inca_node::form::{InputKind, input_kind};
use inca_node::tree::{AttributeValue, NodeId, NodeKind, VirtualNode};

use super::labels::is_labelable;
use super::name::{Context, Part, Source, Walk};
use super::role::first_child_named;

impl Walk<'_> {
    /// The host language label of `id`, from its `label` elements, then from the rule of its
    /// element kind.
    pub(super) fn host_label(
        &mut self,
        id: NodeId,
        node: &VirtualNode,
        cx: Context,
    ) -> Option<Part> {
        if cx.control.is_none() && is_labelable(node) {
            let names: Vec<String> = self
                .state
                .labels(id)
                .into_iter()
                .map(|label| {
                    let cx = Context {
                        label: Some(self.state.hidden_for(label, self.focused)),
                        control: Some(id),
                        referenced: false,
                        in_content: false,
                        in_alternative: false,
                        ..cx
                    };
                    self.reach(label, cx).text
                })
                .filter(|name| !name.is_empty())
                .collect();
            if !names.is_empty() {
                return Some(Part::new(names.join(" "), Source::Other));
            }
        }
        let attribute = |name| node.attributes().get(name).map(AttributeValue::text);
        let non_empty = |text: Option<String>| text.filter(|text| !text.is_empty());
        match node.local_name() {
            _ if !node.in_html_namespace() => None,
            "input" => match input_kind(node) {
                InputKind::Submit | InputKind::Reset | InputKind::Button => {
                    match (attribute("value"), input_kind(node)) {
                        (Some(value), _) => {
                            non_empty(Some(value)).map(|value| Part::new(value, Source::Value))
                        }
                        (None, InputKind::Submit) => Some(Part::new("Submit", Source::Other)),
                        (None, InputKind::Reset) => Some(Part::new("Reset", Source::Other)),
                        (None, _) => None,
                    }
                }
                InputKind::Image => attribute("alt")
                    .filter(|alt| !alt.trim_ascii().is_empty())
                    .map(|alt| Part::new(alt, Source::Other)),
                _ => None,
            },
            "img" => attribute("alt").map(|alt| Part::new(alt, Source::Other)),
            "area" => non_empty(attribute("alt")).map(|alt| Part::new(alt, Source::Other)),
            "option" | "optgroup" => {
                non_empty(attribute("label")).map(|label| Part::new(label, Source::Other))
            }
            "fieldset" => self.caption(node, "legend", cx),
            "table" => self.caption(node, "caption", cx),
            _ => None,
        }
    }

    /// The name that the first `name` child of `node` gives it.
    fn caption(&mut self, node: &VirtualNode, name: &str, cx: Context) -> Option<Part> {
        let child = first_child_named(&self.state.tree, node, name)?;
        let cx = Context {
            referenced: false,
            in_content: false,
            in_alternative: false,
            ..cx
        };
        let text = self.reach(child, cx).text;
        Part::new(text, Source::Alternative).non_empty()
    }

    /// The tooltip of `id`, its `title`, then the rules HTML-AAM puts after it.
    pub(super) fn tooltip(&mut self, id: NodeId, node: &VirtualNode, cx: Context) -> Option<Part> {
        let attribute = |name| {
            node.attributes()
                .get(name)
                .map(AttributeValue::text)
                .filter(|text| !text.is_empty())
        };
        if let Some(title) = attribute("title") {
            return Some(Part::new(title, Source::Title));
        }
        let placeholder = || {
            if node.is_html("textarea") {
                return attribute("placeholder").or_else(|| attribute("aria-placeholder"));
            }
            if !node.is_html("input") {
                return None;
            }
            match input_kind(node) {
                InputKind::Text
                | InputKind::Search
                | InputKind::Telephone
                | InputKind::Url
                | InputKind::Email
                | InputKind::Password
                | InputKind::Number => {
                    attribute("placeholder").or_else(|| attribute("aria-placeholder"))
                }
                InputKind::Image => Some("Submit".to_owned()),
                _ => None,
            }
        };
        if let Some(text) = placeholder() {
            return Some(Part::new(text, Source::Other));
        }
        if node.is_html("img") && !node.attributes().contains_key("alt") {
            let caption = self.figure_caption(id)?;
            let cx = Context {
                in_content: true,
                ..cx
            };
            return Part::new(self.reach(caption, cx).text, Source::Other).non_empty();
        }
        None
    }

    /// The first `figcaption` child of the nearest `figure` ancestor of the `img` `id`, when the
    /// `figure` holds no other content than the `img`, that caption and whitespace text.
    fn figure_caption(&self, id: NodeId) -> Option<NodeId> {
        let tree = &self.state.tree;
        let figure = tree.ancestors(id).skip(1).find(|&ancestor| {
            tree.get(ancestor)
                .is_some_and(|node| node.is_html("figure"))
        })?;
        let caption = first_child_named(tree, tree.get(figure)?, "figcaption")?;
        let other = tree.subtree(figure).into_iter().skip(1).any(|descendant| {
            let Some(node) = tree.get(descendant) else {
                return false;
            };
            descendant != id
                && !tree
                    .ancestors(descendant)
                    .any(|ancestor| ancestor == caption)
                && match node.kind() {
                    NodeKind::Text => !node.data().trim_ascii().is_empty(),
                    NodeKind::Element => true,
                    _ => false,
                }
        });
        (!other).then_some(caption)
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::name_of;
    use rstest::rstest;

    #[rstest]
    #[case::label_for(r#"<label for="t">L</label><input id="t">"#, "L")]
    #[case::enclosing_label(r#"<label>L<input id="t"></label>"#, "L")]
    #[case::two_labels(
        r#"<label for="t">A</label><input id="t"><label for="t">B</label>"#,
        "A B"
    )]
    #[case::hidden_label(r#"<label for="t" hidden>Name</label><input id="t">"#, "Name")]
    #[case::value_in_its_label(r#"<label>L<input id="t" value="v"></label>"#, "L")]
    #[case::button_in_its_label(r#"<label>L<button id="t">B</button></label>"#, "L")]
    #[case::image_in_its_label(r#"<label>L<input id="t" type="image" alt="A"></label>"#, "L")]
    fn a_labelable_element_is_named_by_its_labels(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::label_traversal(
        r#"<input id="t"><label for="t">a<input type="checkbox" id="c"></label><label for="c">C</label>"#,
        "a"
    )]
    #[case::labelledby(
        r#"<span role="button" id="t" aria-labelledby="c"></span><input type="checkbox" id="c"><label for="c">C</label>"#,
        "C"
    )]
    #[case::content(
        r#"<button id="t"><input type="checkbox" id="c"></button><label for="c">C</label>"#,
        "C"
    )]
    fn a_checkbox_reached_from_another_element_takes_its_label_outside_a_label(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::submit_value(r#"<input id="t" type="submit" value="v">"#, "v")]
    #[case::reset_value(r#"<input id="t" type="reset" value="v">"#, "v")]
    #[case::submit_empty_value(r#"<input id="t" type="submit" value="">"#, "")]
    #[case::submit(r#"<input id="t" type="submit">"#, "Submit")]
    #[case::reset(r#"<input id="t" type="reset">"#, "Reset")]
    #[case::submit_empty_value_title(r#"<input id="t" type="submit" value="" title="t">"#, "t")]
    #[case::submit_title(r#"<input id="t" type="submit" title="t">"#, "Submit")]
    #[case::button(r#"<input id="t" type="button">"#, "")]
    #[case::button_title(r#"<input id="t" type="button" title="t">"#, "t")]
    #[case::image_alt(r#"<input id="t" type="image" alt="a">"#, "a")]
    #[case::image_blank_alt_title(r#"<input id="t" type="image" alt="  " title="t">"#, "t")]
    #[case::image_blank_alt(r#"<input id="t" type="image" alt="  ">"#, "Submit")]
    #[case::image(r#"<input id="t" type="image">"#, "Submit")]
    fn a_button_input_is_named_by_its_value_or_its_default(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::img_alt(r#"<img id="t" alt="x">"#, "x")]
    #[case::img_empty_alt_title(r#"<img id="t" alt="" title="t">"#, "")]
    #[case::img_empty_alt_in_button(r#"<button id="t">a<img alt="" title="t"></button>"#, "a")]
    #[case::img_title(r#"<img id="t" title="t">"#, "t")]
    #[case::area_alt(r#"<area id="t" href="/" alt="x">"#, "x")]
    fn an_img_and_an_area_are_named_by_their_alt(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::label(r#"<select><option id="t" label="L">x</option></select>"#, "L")]
    #[case::aria_label(
        r#"<select><option id="t" label="L" aria-label="A">x</option></select>"#,
        "A"
    )]
    fn an_option_is_named_by_its_label_attribute(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::fieldset(
        r#"<fieldset id="t"><legend>A</legend><legend>B</legend></fieldset>"#,
        "A"
    )]
    #[case::table(r#"<table id="t"><caption>C</caption></table>"#, "C")]
    #[case::figure(r#"<figure id="t"><figcaption>F</figcaption></figure>"#, "")]
    #[case::summary(r#"<details><summary id="t">S</summary></details>"#, "S")]
    #[case::details(r#"<details id="t">x</details>"#, "")]
    fn an_element_is_named_by_its_first_caption_child(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(name_of(markup), want);
    }

    #[test]
    fn an_element_of_another_namespace_takes_no_html_element_rule() {
        assert_eq!(
            name_of(r#"<svg><area id="t" role="link" alt="x"></area></svg>"#),
            ""
        );
    }

    #[rstest]
    #[case::input_label(r#"<label for="t">L</label><input id="t" title="T">"#, "L")]
    #[case::input_title(r#"<input id="t" title="T" placeholder="P">"#, "T")]
    #[case::input_placeholder(r#"<input id="t" placeholder="P" aria-placeholder="A">"#, "P")]
    #[case::input_aria_placeholder(r#"<input id="t" aria-placeholder="A">"#, "A")]
    #[case::textarea_label(
        r#"<label for="t">L</label><textarea id="t" title="T"></textarea>"#,
        "L"
    )]
    #[case::textarea_title(r#"<textarea id="t" title="T" placeholder="P"></textarea>"#, "T")]
    #[case::textarea_placeholder(
        r#"<textarea id="t" placeholder="P" aria-placeholder="A"></textarea>"#,
        "P"
    )]
    #[case::textarea_aria_placeholder(r#"<textarea id="t" aria-placeholder="A"></textarea>"#, "A")]
    fn a_text_field_is_named_by_label_then_title_then_placeholder(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::alone(r#"<figure><img id="t"><figcaption>F</figcaption></figure>"#, "F")]
    #[case::whitespace(r#"<figure> <img id="t"> <figcaption>F</figcaption> </figure>"#, "F")]
    #[case::element(
        r#"<figure><img id="t"><figcaption>F</figcaption><p></p></figure>"#,
        ""
    )]
    #[case::text(r#"<figure><img id="t">x<figcaption>F</figcaption></figure>"#, "")]
    #[case::outside_a_figure(r#"<img id="t">"#, "")]
    #[case::no_caption(r#"<figure><img id="t"></figure>"#, "")]
    #[case::spaces(
        r#"<figure><img id="t"><figcaption>  a  </figcaption></figure>"#,
        " a "
    )]
    #[case::no_break_spaces(
        r#"<figure><img id="t"><figcaption>&nbsp;a&nbsp;</figcaption></figure>"#,
        "\u{a0}a\u{a0}"
    )]
    fn an_img_alone_in_a_figure_is_named_by_its_caption(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(name_of(markup), want);
    }
}
