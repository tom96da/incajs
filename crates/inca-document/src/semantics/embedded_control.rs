// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The value that an embedded control gives the name of the element that holds it.

use inca_node::tree::{AttributeValue, NodeId, VirtualNode, VirtualTree};

use super::AriaReferences;
use super::implicit_role::{Named, display_size};
use super::name::{Context, Part, Source, Walk};
use super::roles::Role;

impl Walk<'_> {
    /// The value of `id` as an embedded control, when it is not the root and its role is
    /// `textbox`, `combobox`, `listbox` or a range. `Some` also for an empty value.
    pub(super) fn embedded_control(
        &mut self,
        id: NodeId,
        node: &VirtualNode,
        role: Option<Role>,
        cx: Context,
    ) -> Option<Part> {
        if id == self.root {
            return None;
        }
        let text = match role? {
            Role::Textbox if node.is_html("input") => self.input_value(id),
            Role::Textbox => self.text_of(id),
            Role::Combobox | Role::Listbox => self.chosen_option(id, node, cx),
            Role::Meter | Role::Progressbar | Role::Scrollbar | Role::Slider | Role::Spinbutton => {
                let attribute = |name| node.attributes().get(name).map(AttributeValue::text);
                attribute("aria-valuetext")
                    .or_else(|| attribute("aria-valuenow"))
                    .unwrap_or_else(|| {
                        if node.is_html("input") {
                            self.input_value(id)
                        } else if node.is_html("progress") || node.is_html("meter") {
                            attribute("value").unwrap_or_default()
                        } else {
                            String::new()
                        }
                    })
            }
            _ => return None,
        };
        Some(Part::new(text, Source::Control))
    }

    /// The value of the `input` `id` as `value` reads it.
    fn input_value(&self, id: NodeId) -> String {
        self.state
            .text_control(id)
            .map_or_else(String::new, |state| state.value().to_owned())
    }

    fn text_of(&self, id: NodeId) -> String {
        self.state.tree.text_content(id).unwrap_or_default()
    }

    /// The text alternative of the chosen option of a `combobox` or `listbox`.
    fn chosen_option(&mut self, id: NodeId, node: &VirtualNode, cx: Context) -> String {
        let state = self.state;
        let tree = &state.tree;
        if node.is_html("input") {
            return self.input_value(id);
        }
        if node.is_html("select") {
            let mut options = Vec::new();
            list_of_options(tree, id, false, &mut options);
            let has = |option: NodeId, name| {
                tree.get(option)
                    .is_some_and(|node| node.attributes().contains_key(name))
            };
            let disabled = |option: NodeId| {
                has(option, "disabled")
                    || tree
                        .ancestors(option)
                        .skip(1)
                        .find_map(|ancestor| {
                            let node = tree.get(ancestor)?;
                            (node.is_html("select") || node.is_html("optgroup"))
                                .then(|| node.is_html("optgroup") && has(ancestor, "disabled"))
                        })
                        .unwrap_or(false)
            };
            let mut selected = options.iter().filter(|&&option| has(option, "selected"));
            let chosen: Vec<NodeId> = if node.attributes().contains_key("multiple") {
                selected.copied().collect()
            } else {
                selected
                    .next_back()
                    .or_else(|| {
                        options
                            .iter()
                            .find(|&&option| !disabled(option))
                            .filter(|_| display_size(node) == 1)
                    })
                    .into_iter()
                    .copied()
                    .collect()
            };
            return chosen
                .into_iter()
                .map(|option| self.option_text(option, cx))
                .collect::<Vec<_>>()
                .join(" ");
        }
        let controlled = tree.aria_elements(id, "aria-controls").unwrap_or_default();
        std::iter::once(id)
            .chain(controlled)
            .flat_map(|scope| {
                tree.subtree(scope)
                    .into_iter()
                    .skip(usize::from(scope == id))
            })
            .find(|&option| {
                tree.get(option).is_some_and(|node| {
                    node.attributes()
                        .get("aria-selected")
                        .is_some_and(|value| value.text().trim_ascii().eq_ignore_ascii_case("true"))
                }) && state.role_with(option, Named::Without) == Some(Role::Option)
            })
            .map(|option| self.option_text(option, cx))
            .unwrap_or_default()
    }

    /// The text alternative of the chosen `option`, reached from its control.
    fn option_text(&mut self, option: NodeId, cx: Context) -> String {
        let cx = Context {
            referenced: false,
            ..cx
        };
        self.reach(option, cx).text
    }
}

/// Appends the options of the `select` subtree below `id` in tree order. An option inside a
/// `select`, `hr`, `option`, `datalist` or nested `optgroup` is not one of them.
fn list_of_options(tree: &VirtualTree, id: NodeId, in_optgroup: bool, options: &mut Vec<NodeId>) {
    for &child in tree.get(id).map_or(&[][..], VirtualNode::children) {
        let Some(node) = tree.get(child) else {
            continue;
        };
        if node.is_html("option") {
            options.push(child);
        }
        let optgroup = node.is_html("optgroup");
        let skipped = ["select", "hr", "option", "datalist"]
            .into_iter()
            .any(|name| node.is_html(name))
            || (optgroup && in_optgroup);
        if !skipped {
            list_of_options(tree, child, in_optgroup || optgroup, options);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::{RecordingView, name_of, page};
    use rstest::rstest;

    #[rstest]
    #[case::input(r#"<input value="5">"#)]
    #[case::textarea("<textarea>5</textarea>")]
    #[case::textbox_role(r#"<span role="textbox" aria-label="number of times">5</span>"#)]
    #[case::select("<select><option>5</option></select>")]
    #[case::input_list(r#"<input value="5" list="d"><datalist id="d"></datalist>"#)]
    fn an_embedded_control_in_a_label_gives_its_value(#[case] control: &str) {
        let markup = format!(
            r#"<input type="checkbox" id="t"><label for="t">Flash the screen {control} times</label>"#
        );

        assert_eq!(name_of(&markup), "Flash the screen 5 times");
    }

    #[rstest]
    #[case::scrollbar(r#"<div role="scrollbar" aria-valuenow="3"></div>"#, "a 3 b")]
    #[case::progressbar(r#"<div role="progressbar" aria-valuenow="3"></div>"#, "a 3 b")]
    #[case::slider(r#"<div role="slider" aria-valuenow="3"></div>"#, "a 3 b")]
    #[case::valuetext(
        r#"<div role="spinbutton" aria-valuetext="three" aria-valuenow="3"></div>"#,
        "a three b"
    )]
    #[case::slider_without_value(r#"<div role="slider"></div>"#, "a b")]
    #[case::progress(r#"<progress value="3"></progress>"#, "a 3 b")]
    #[case::meter(r#"<meter value="3"></meter>"#, "a 3 b")]
    #[case::range(r#"<input type="range" value="3">"#, "a 3 b")]
    #[case::number(r#"<input type="number" value="3">"#, "a 3 b")]
    #[case::two_selected(
        r"<select><option selected>x</option><option selected>y</option></select>",
        "a y b"
    )]
    #[case::first_enabled(
        r"<select><option disabled>x</option><option>y</option></select>",
        "a y b"
    )]
    #[case::first_enabled_outside_a_disabled_optgroup(
        r"<select><optgroup disabled><option>x</option></optgroup><option>y</option></select>",
        "a y b"
    )]
    #[case::first_enabled_outside_a_div_in_a_disabled_optgroup(
        r"<select><optgroup disabled><div><option>x</option></div></optgroup><option>y</option></select>",
        "a y b"
    )]
    #[case::first_option_of_a_disabled_select(
        r"<select disabled><option>x</option></select>",
        "a x b"
    )]
    #[case::first_option_of_an_optgroup(
        r"<select><optgroup><option>x</option></optgroup></select>",
        "a x b"
    )]
    #[case::option_aria_label(r#"<select><option aria-label="L">x</option></select>"#, "a L b")]
    #[case::option_label(r#"<select><option label="L">x</option></select>"#, "a L b")]
    #[case::option_empty_label(r#"<select><option label="">x</option></select>"#, "a x b")]
    #[case::option_hidden_text(
        r"<select><option>x<span hidden>y</span></option></select>",
        "a x b"
    )]
    #[case::display_size_above_one(r#"<select size="4"><option>x</option></select>"#, "a b")]
    #[case::display_size_zero(r#"<select size="0"><option>x</option></select>"#, "a b")]
    #[case::negative_size(r#"<select size="-1"><option>x</option></select>"#, "a x b")]
    #[case::multiple(
        r"<select multiple><option selected>x</option><option>y</option><option selected>z</option></select>",
        "a x z b"
    )]
    #[case::listbox_selected(
        r#"<div role="listbox"><div role="option" aria-selected="true">x</div></div>"#,
        "a x b"
    )]
    #[case::listbox_selected_aria_label(
        r#"<div role="listbox"><div role="option" aria-selected="true" aria-label="L">x</div></div>"#,
        "a L b"
    )]
    #[case::listbox_without_selected(
        r#"<div role="listbox"><div role="option">x</div></div>"#,
        "a b"
    )]
    #[case::combobox_controls(r#"<div role="combobox" aria-controls="l"></div>"#, "a x b")]
    #[case::combobox_text(r#"<div role="combobox">x</div>"#, "a b")]
    #[case::aria_label(r#"<input aria-label="L" value="x">"#, "a x b")]
    fn an_embedded_control_in_content_gives_its_value(#[case] control: &str, #[case] want: &str) {
        let markup = format!(
            r#"<button id="t">a{control}b</button><div id="l" role="listbox"><div role="option" aria-selected="true">x</div></div>"#
        );

        assert_eq!(name_of(&markup), want);
    }

    #[test]
    fn a_textbox_root_is_not_named_by_its_value() {
        assert_eq!(name_of(r#"<input id="t" value="v">"#), "");
    }

    #[rstest]
    #[case::select("select", "")]
    #[case::hr("hr", "")]
    #[case::datalist("datalist", "")]
    #[case::option("option", " disabled")]
    #[case::nested_optgroup("optgroup", "")]
    fn an_option_inside_a_skipped_element_is_not_an_option_of_the_select(
        #[case] tag: &str,
        #[case] attributes: &str,
    ) {
        let (mut document, ids) = page(&format!(
            r#"<button id="t">a<select id="s"></select>b</button><div><optgroup id="g"></optgroup><{tag} id="b"{attributes}></{tag}><option id="x">x</option><option id="y">y</option></div>"#
        ));
        let view = RecordingView::default();
        document.append_child(&view, ids["s"], ids["g"]).unwrap();
        document.append_child(&view, ids["g"], ids["b"]).unwrap();
        document.append_child(&view, ids["b"], ids["x"]).unwrap();
        document.append_child(&view, ids["s"], ids["y"]).unwrap();

        assert_eq!(document.accessible_name(ids["t"]), "a y b");
    }
}
