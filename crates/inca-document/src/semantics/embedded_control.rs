// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The value that an embedded control gives the name of the element that holds it.

use inca_node::form::{pending_option, selected_options};
use inca_node::tree::{AttributeValue, NodeId, NodeKind, VirtualNode};

use super::AriaReferences;
use super::implicit_role::Named;
use super::name::{Context, Part, Source, Walk};
use super::roles::Role;
use crate::text_controls::{is_password_input, password_mask};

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
            Role::Textbox if node.text_control().is_some() => self.input_value(id, node),
            Role::Textbox => self.text_of(id),
            role @ (Role::Combobox | Role::Listbox) => self.chosen_option(id, node, role, cx),
            Role::Meter | Role::Progressbar | Role::Scrollbar | Role::Slider | Role::Spinbutton => {
                let attribute = |name| node.attributes().get(name).map(AttributeValue::text);
                attribute("aria-valuetext")
                    .or_else(|| attribute("aria-valuenow"))
                    .unwrap_or_else(|| {
                        if node.is_html("input") {
                            self.input_value(id, node)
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

    /// The value of the text control `id` as `value` reads it, masked for a password.
    fn input_value(&self, id: NodeId, node: &VirtualNode) -> String {
        let value = self.state.text_control_value(id);
        if is_password_input(node) {
            password_mask(&value)
        } else {
            value
        }
    }

    /// The text of the accessibility descendants of `id`, in order.
    fn text_of(&self, id: NodeId) -> String {
        let tree = &self.state.tree;
        self.state
            .accessibility_subtree(id)
            .into_iter()
            .filter(|&id| !self.omits(id))
            .filter_map(|id| tree.get(id))
            .filter(|node| node.kind() == NodeKind::Text)
            .map(VirtualNode::data)
            .collect()
    }

    /// The text alternative of the chosen option of a `combobox` or `listbox`.
    fn chosen_option(&mut self, id: NodeId, node: &VirtualNode, role: Role, cx: Context) -> String {
        let state = self.state;
        let tree = &state.tree;
        if node.is_html("input") {
            return self.input_value(id, node);
        }
        if node.is_html("select") {
            // A `combobox` shows the option that a key moved to in its open popup.
            let pending = (role == Role::Combobox)
                .then(|| pending_option(tree, id))
                .flatten();
            let chosen = pending.map_or_else(|| selected_options(tree, id), |option| vec![option]);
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
                state
                    .accessibility_subtree(scope)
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
            .map_or_default(|option| self.option_text(option, cx))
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::{RecordingView, name_of, page, type_into};
    use rstest::rstest;

    #[rstest]
    #[case::text_that_is_no_number("abc", "a b")]
    #[case::number("12", "a 12 b")]
    fn an_embedded_number_gives_the_value_a_script_reads(#[case] typed: &str, #[case] want: &str) {
        let (mut document, ids) = page(r#"<label id="t">a <input id="n" type="number"> b</label>"#);
        document.seed_text_control_value(ids["n"], "");
        type_into(&mut document, ids["n"], typed);

        assert_eq!(document.accessible_name(ids["t"]), want);
    }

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

    #[rstest]
    #[case::owned_into_it(
        r#"<button id="t">a<span role="textbox" aria-owns="x"></span>b</button><span id="x">5</span>"#,
        "a 5 b"
    )]
    #[case::owned_out_of_it(
        r#"<button id="t">a<span role="textbox"><span id="x">5</span></span>b</button><div aria-owns="x"></div>"#,
        "a b"
    )]
    fn an_embedded_textbox_gives_the_text_of_its_accessibility_children(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::combobox("", "a y b")]
    #[case::listbox("multiple", "a x b")]
    fn an_open_combobox_select_gives_the_option_a_key_moved_to(
        #[case] attributes: &str,
        #[case] want: &str,
    ) {
        let (mut document, ids) = page(&format!(
            r#"<button id="t">a<select id="s" {attributes}><option selected>x</option><option id="y">y</option></select>b</button>"#
        ));
        assert!(document.open_popup(ids["s"]));
        assert!(document.highlight(ids["y"], true));

        assert_eq!(document.accessible_name(ids["t"]), want);
    }

    #[test]
    fn a_pending_option_that_left_the_select_names_nothing() {
        let (mut document, ids) = page(
            r#"<button id="t">a<select id="s"><option selected>x</option><option id="y">y</option></select>b</button>"#,
        );
        assert!(document.open_popup(ids["s"]));
        assert!(document.highlight(ids["y"], true));
        let _released = document.remove_child(&RecordingView::default(), ids["s"], ids["y"]);

        assert_eq!(document.accessible_name(ids["t"]), "a x b");
    }

    #[test]
    fn an_owned_option_can_be_the_chosen_one() {
        let name = name_of(concat!(
            r#"<button id="t">a<div role="combobox" aria-owns="l"></div>b</button>"#,
            r#"<div id="l" role="listbox"><div role="option" aria-selected="true">x</div></div>"#,
        ));

        assert_eq!(name, "a x b");
    }

    #[test]
    fn an_embedded_password_gives_its_mask() {
        let name = name_of(concat!(
            r#"<div id="l">Pin <input type="password" role="textbox" value="ab"></div>"#,
            r#"<button id="t" aria-labelledby="l"></button>"#,
        ));

        assert_eq!(name, "Pin \u{2022}\u{2022}");
    }

    #[test]
    fn an_embedded_textarea_gives_the_value_it_holds_and_not_its_children() {
        let (mut document, ids) =
            page(r#"<button id="t">a<textarea id="x">child</textarea>b</button>"#);
        document.set_text_control_value(ids["x"], "typed");

        assert_eq!(document.accessible_name(ids["t"]), "a typed b");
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
