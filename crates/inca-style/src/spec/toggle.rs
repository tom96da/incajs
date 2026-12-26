// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The element spec of a checkbox and a radio button: which of the two boxes an `input` builds,
//! and the size rules of the native control.

use super::{AppearanceSpec, ColorSpec, DisplaySpec, EdgesSpec, ElementTag, LengthSpec, StyleSpec};
use inca_node::form::{InputKind, input_kind, is_actually_disabled, is_checked, is_indeterminate};
use inca_node::tree::{NodeId, VirtualTree};

/// The width and height, in px, of a native control with no size of its own, measured in
/// Chromium 153.
pub const CONTROL_PX: f32 = 13.0;

/// Which control a [`ToggleSpec`] draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleKind {
    /// A checkbox.
    Checkbox,
    /// A radio button.
    Radio,
}

/// The state a checkbox or radio button is drawn from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToggleSpec {
    /// Which control is drawn.
    pub kind: ToggleKind,
    /// `true` while the control is checked.
    pub checked: bool,
    /// `false` for a radio button.
    pub indeterminate: bool,
    /// `true` while the control is disabled, by itself or by a `fieldset`.
    pub disabled: bool,
    /// The used `accent-color`; `None` is `auto`.
    pub accent: Option<ColorSpec>,
}

/// The tag of `id` when it is an HTML checkbox or radio button: a plain box with
/// `appearance: none`, else the control. `None` for any other node.
pub(super) fn tag(
    tree: &VirtualTree,
    id: NodeId,
    appearance: Option<AppearanceSpec>,
    accent: Option<ColorSpec>,
) -> Option<ElementTag> {
    let node = tree.get(id).filter(|node| node.is_html("input"))?;
    let kind = match input_kind(node) {
        InputKind::Checkbox => ToggleKind::Checkbox,
        InputKind::Radio => ToggleKind::Radio,
        _ => return None,
    };
    if appearance == Some(AppearanceSpec::None) {
        return Some(ElementTag::Container);
    }
    Some(ElementTag::Toggle(ToggleSpec {
        kind,
        checked: is_checked(tree, id),
        // `is_indeterminate` is also true for a radio button group with no checked member.
        indeterminate: kind == ToggleKind::Checkbox && is_indeterminate(tree, id),
        disabled: is_actually_disabled(tree, id),
        accent,
    }))
}

/// Drops the box decoration of the `style` of a native control.
pub(super) fn drop_decoration(style: &mut StyleSpec) {
    style.background = None;
    style.border_width = None;
    style.border_color = None;
    style.corner_radius = None;
    style.padding = EdgesSpec::default();
}

/// Gives the `style` of a native control under a parent of `parent_display` the size `width` by
/// `height` px and the minimum size that goes with it.
pub(super) fn native_size(
    style: &mut StyleSpec,
    parent_display: Option<DisplaySpec>,
    width: f32,
    height: f32,
) {
    let min_width = min_side(style.min_width, style.width, style.max_width, width);
    let min_height = min_side(style.min_height, style.height, style.max_height, height);
    style.min_width = min_width;
    style.min_height = min_height;
    // A flex or grid parent gives an `auto` width its own size, a block parent would fill it.
    if matches!(style.width, None | Some(LengthSpec::Auto))
        && !matches!(parent_display, Some(DisplaySpec::Flex | DisplaySpec::Grid))
    {
        style.width = Some(LengthSpec::Px(f64::from(width)));
    }
}

/// The used minimum of one axis: `min` when it is a length, else the content size capped by the
/// author's `size` and `max`, since a minimum beats a maximum in the layout.
fn min_side(
    min: Option<LengthSpec>,
    size: Option<LengthSpec>,
    max: Option<LengthSpec>,
    content: f32,
) -> Option<LengthSpec> {
    if let Some(LengthSpec::Px(_)) = min {
        return min;
    }
    let px = [size, max]
        .into_iter()
        .filter_map(|length| match length {
            Some(LengthSpec::Px(px)) => Some(px),
            _ => None,
        })
        .fold(f64::from(content), f64::min);
    Some(LengthSpec::Px(px))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unnecessary_wraps, clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::spec::{ElementSpec, build_spec};
    use crate::tests::{Fixture, sides};
    use crate::{StyleCache, set_style};

    const PX13: Option<LengthSpec> = Some(LengthSpec::Px(13.0));

    fn px(value: f64) -> Option<LengthSpec> {
        Some(LengthSpec::Px(value))
    }

    /// An `input` of `kind` under the fixture's root, styled `props`.
    fn input(f: &mut Fixture, kind: &str, props: &[(&str, &str)]) -> NodeId {
        let id = f.add(f.root, "input", "t");
        f.attr(id, "type", kind);
        for (key, value) in props {
            set_style(&mut f.tree, id, *key, *value).unwrap();
        }
        id
    }

    fn built(f: &Fixture, id: NodeId) -> ElementSpec {
        build_spec(&f.tree, &f.cache, id).unwrap()
    }

    fn toggle_of(spec: &ElementSpec) -> ToggleSpec {
        match spec.tag {
            ElementTag::Toggle(toggle) => toggle,
            ref tag => panic!("not a toggle: {tag:?}"),
        }
    }

    #[rstest]
    #[case::checkbox("checkbox", &[], ToggleKind::Checkbox, false, false)]
    #[case::checkbox_in_capitals("CHECKBOX", &[], ToggleKind::Checkbox, false, false)]
    #[case::checked("checkbox", &["checked"], ToggleKind::Checkbox, true, false)]
    #[case::disabled("checkbox", &["disabled"], ToggleKind::Checkbox, false, true)]
    #[case::radio("radio", &[], ToggleKind::Radio, false, false)]
    #[case::checked_radio("radio", &["checked"], ToggleKind::Radio, true, false)]
    fn a_checkbox_and_a_radio_button_build_a_toggle(
        #[case] input_type: &str,
        #[case] attributes: &[&str],
        #[case] kind: ToggleKind,
        #[case] checked: bool,
        #[case] disabled: bool,
    ) {
        let mut f = Fixture::new();
        let id = input(&mut f, input_type, &[]);
        for name in attributes {
            f.attr(id, name, "");
        }

        assert_eq!(
            toggle_of(&built(&f, id)),
            ToggleSpec {
                kind,
                checked,
                indeterminate: false,
                disabled,
                accent: None,
            }
        );
    }

    #[rstest]
    #[case::in_the_fieldset("div", true)]
    #[case::in_the_first_legend("legend", false)]
    fn a_disabled_fieldset_disables_a_checkbox_outside_its_first_legend(
        #[case] holder: &str,
        #[case] disabled: bool,
    ) {
        let mut f = Fixture::new();
        let fieldset = f.add(f.root, "fieldset", "f");
        f.attr(fieldset, "disabled", "");
        let holder = f.add(fieldset, holder, "h");
        let id = f.add(holder, "input", "t");
        f.attr(id, "type", "checkbox");

        assert_eq!(toggle_of(&built(&f, id)).disabled, disabled);
    }

    #[rstest]
    #[case::checkbox("checkbox", true)]
    #[case::radio_group_with_no_checked_member("radio", false)]
    fn only_a_checkbox_is_indeterminate(#[case] input_type: &str, #[case] want: bool) {
        let mut f = Fixture::new();
        let id = input(&mut f, input_type, &[]);
        f.tree.set_indeterminate(id, true);

        assert_eq!(toggle_of(&built(&f, id)).indeterminate, want);
    }

    #[rstest]
    #[case::inherit("inherit")]
    #[case::unknown("nonee")]
    fn an_unread_appearance_keeps_the_native_control(#[case] value: &str) {
        let mut f = Fixture::new();
        let id = input(&mut f, "checkbox", &[("appearance", value)]);
        let spec = built(&f, id);

        toggle_of(&spec);
        assert_eq!((spec.style.width, spec.style.min_height), (PX13, PX13));
    }

    #[rstest]
    #[case::none("none", false)]
    #[case::auto("auto", true)]
    #[case::checkbox("checkbox", true)]
    #[case::base("base", true)]
    #[case::base_select("base-select", true)]
    #[case::textfield("textfield", true)]
    #[case::menulist_button("menulist-button", true)]
    fn only_appearance_none_builds_a_plain_box(#[case] value: &str, #[case] native: bool) {
        let mut f = Fixture::new();
        let id = input(&mut f, "checkbox", &[("appearance", value)]);
        let tag = built(&f, id).tag;

        assert_eq!(matches!(tag, ElementTag::Toggle(_)), native);
        assert_eq!(tag == ElementTag::Container, !native);
    }

    #[rstest]
    #[case::div("div", "none")]
    #[case::text_input("input", "none")]
    #[case::text_input_checkbox("input", "checkbox")]
    fn appearance_changes_no_tag_of_another_element(#[case] tag: &str, #[case] value: &str) {
        let mut f = Fixture::new();
        let id = f.add(f.root, tag, "t");
        let plain = built(&f, id).tag;
        set_style(&mut f.tree, id, "appearance", value).unwrap();

        assert_eq!(built(&f, id).tag, plain);
    }

    const BOXED: [(&str, &str); 6] = [
        ("background", "#ff0000"),
        ("border_width", "2px"),
        ("border_color", "#0000ff"),
        ("corner_radius", "4px"),
        ("padding", "5px"),
        ("opacity", "0.5"),
    ];

    #[test]
    fn a_native_control_drops_its_box_decoration() {
        let mut f = Fixture::new();
        let id = input(&mut f, "checkbox", &BOXED);
        let style = built(&f, id).style;

        assert_eq!(
            (
                style.background,
                style.border_width,
                style.border_color,
                style.corner_radius,
                sides(style.padding)
            ),
            (None, None, None, None, [None; 4])
        );
    }

    #[test]
    fn a_native_control_keeps_its_margin_and_opacity() {
        let mut f = Fixture::new();
        let id = input(&mut f, "checkbox", &BOXED);
        let style = built(&f, id).style;

        assert_eq!(
            (sides(style.margin), style.opacity),
            ([px(3.0), px(3.0), px(3.0), px(4.0)], Some(0.5))
        );
    }

    #[test]
    fn a_plain_box_keeps_its_style_and_gets_no_size() {
        let mut f = Fixture::new();
        let mut props = BOXED.to_vec();
        props.push(("appearance", "none"));
        let id = input(&mut f, "checkbox", &props);
        let style = built(&f, id).style;

        assert!(style.background.is_some() && style.border_color.is_some());
        assert_eq!(
            (
                style.border_width,
                style.corner_radius,
                sides(style.padding)
            ),
            (Some(2.0), Some(4.0), [Some(5.0); 4])
        );
        assert_eq!(
            [style.width, style.height, style.min_width, style.min_height],
            [None; 4]
        );
    }

    #[rstest]
    #[case::no_size(&[], PX13, None)]
    #[case::auto_width(&[("width", "auto")], PX13, None)]
    #[case::width(&[("width", "30px")], px(30.0), None)]
    #[case::height(&[("height", "30px")], PX13, px(30.0))]
    fn a_native_control_takes_13_px_of_width_under_a_block_parent(
        #[case] props: &[(&str, &str)],
        #[case] width: Option<LengthSpec>,
        #[case] height: Option<LengthSpec>,
    ) {
        let mut f = Fixture::new();
        let id = input(&mut f, "checkbox", props);
        let style = built(&f, id).style;

        assert_eq!((style.width, style.height), (width, height));
    }

    #[test]
    fn a_native_control_at_the_root_is_13_px_wide() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("input").unwrap();
        tree.set_attribute(id, "type", "radio").unwrap();

        let style = build_spec(&tree, &StyleCache::new(), id).unwrap().style;

        assert_eq!(style.width, PX13);
    }

    #[rstest]
    #[case::flex("flex", "", None)]
    #[case::flex_with_auto_width("flex", "auto", Some(LengthSpec::Auto))]
    #[case::grid("grid", "", None)]
    #[case::grid_with_auto_width("grid", "auto", Some(LengthSpec::Auto))]
    #[case::block("block", "", PX13)]
    #[case::not_displayed("none", "", PX13)]
    fn a_flex_or_grid_parent_leaves_the_width_of_a_native_control_alone(
        #[case] display: &str,
        #[case] width: &str,
        #[case] want: Option<LengthSpec>,
    ) {
        let mut f = Fixture::new();
        set_style(&mut f.tree, f.root, "display", display).unwrap();
        let id = input(&mut f, "checkbox", &[("width", width)]);

        assert_eq!(built(&f, id).style.width, want);
    }

    #[rstest]
    #[case::no_size(&[], PX13, PX13)]
    #[case::larger_width(&[("width", "30px")], PX13, PX13)]
    #[case::smaller_width(&[("width", "5px")], px(5.0), PX13)]
    #[case::smaller_height(&[("height", "5px")], PX13, px(5.0))]
    #[case::author_minimum(&[("min_width", "0px")], px(0.0), PX13)]
    #[case::smaller_max_width(&[("max_width", "5px")], px(5.0), PX13)]
    #[case::smaller_max_height(&[("max_height", "5px")], PX13, px(5.0))]
    #[case::max_below_the_width(&[("width", "30px"), ("max_width", "8px")], px(8.0), PX13)]
    fn a_native_control_is_never_squeezed_below_its_own_size(
        #[case] props: &[(&str, &str)],
        #[case] min_width: Option<LengthSpec>,
        #[case] min_height: Option<LengthSpec>,
    ) {
        let mut f = Fixture::new();
        let id = input(&mut f, "checkbox", props);
        let style = built(&f, id).style;

        assert_eq!((style.min_width, style.min_height), (min_width, min_height));
    }

    #[rstest]
    #[case::native("auto")]
    #[case::plain("none")]
    fn an_input_toggle_builds_no_children(#[case] appearance: &str) {
        let mut f = Fixture::new();
        let id = input(&mut f, "checkbox", &[("appearance", appearance)]);
        f.add(id, "div", "c");

        assert_eq!(built(&f, id).children, []);
    }
}
