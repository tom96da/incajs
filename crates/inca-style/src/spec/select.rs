// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The element spec of a `select`: the label it shows, the rows of its popup and the defaults of
//! the native control, which are measured in Chromium 153.

use std::sync::Arc;

use super::parse::style_spec_from_props;
use super::{
    AppearanceSpec, ColorSpec, DisplaySpec, ElementTag, LengthSpec, StyleSpec, computed_display,
    is_display_none, is_invisible,
};
use crate::StyleCache;
use inca_node::form::{is_actually_disabled, is_selected, option_label, options, shown_label};
use inca_node::tree::{NodeId, VirtualTree};

/// The state a `select` is drawn from.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectSpec {
    /// The label the control shows, empty with nothing selected.
    pub label: Arc<str>,
    /// The label of every option, which the width of the control holds.
    pub labels: Vec<Arc<str>>,
    /// `false` with `appearance: none`.
    pub native: bool,
    /// `true` while the control is disabled, by itself or by a `fieldset`.
    pub disabled: bool,
    /// The width is `auto` under a parent that would stretch it.
    pub fit_width: bool,
    /// The popup, while it is open.
    pub popup: Option<PopupSpec>,
}

/// The open popup of a `select`.
#[derive(Debug, Clone, PartialEq)]
pub struct PopupSpec {
    /// The rows in tree order.
    pub rows: Vec<PopupRow>,
    /// The option whose row is highlighted.
    pub highlighted: Option<NodeId>,
}

/// One row of a popup.
#[derive(Debug, Clone, PartialEq)]
pub struct PopupRow {
    /// The `option` or `optgroup` of the row.
    pub id: NodeId,
    pub label: Arc<str>,
    /// `false` for a used `visibility` other than `visible`: the row is blank.
    pub visible: bool,
    pub kind: RowKind,
}

/// What a row of a popup is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// The heading of an `optgroup`.
    Group {
        /// The group is disabled.
        disabled: bool,
    },
    /// An option.
    Option {
        selected: bool,
        disabled: bool,
        /// The option sits in an `optgroup`.
        indented: bool,
    },
}

/// `text` on one line.
fn one_line(text: &str) -> Arc<str> {
    text.replace(['\n', '\r'], " ").into()
}

/// The tag of `id` when it is an HTML `select`. `None` for any other node.
pub(super) fn tag(
    tree: &VirtualTree,
    cache: &StyleCache,
    id: NodeId,
    appearance: Option<AppearanceSpec>,
) -> Option<ElementTag> {
    let node = tree.get(id).filter(|node| node.is_html("select"))?;
    let list = options(tree, id);
    let width = style_spec_from_props(&cache.computed_style(tree, id)).width;
    let parent_display = node
        .parent()
        .and_then(|parent| computed_display(tree, cache, parent));
    let popup = tree
        .popup()
        .filter(|popup| popup.select == id)
        .map(|popup| PopupSpec {
            rows: rows(tree, cache, id),
            highlighted: popup.highlighted,
        });
    Some(ElementTag::Select(SelectSpec {
        label: one_line(&shown_label(tree, id)),
        labels: list
            .iter()
            .map(|&option| one_line(&option_label(tree, option)))
            .collect(),
        native: appearance != Some(AppearanceSpec::None),
        disabled: is_actually_disabled(tree, id),
        fit_width: matches!(width, None | Some(LengthSpec::Auto))
            && !matches!(parent_display, Some(DisplaySpec::Flex | DisplaySpec::Grid)),
        popup,
    }))
}

/// The `optgroup` of the `option` `option` of `select`.
fn group_of(tree: &VirtualTree, select: NodeId, option: NodeId) -> Option<NodeId> {
    tree.ancestors(option)
        .skip(1)
        .take_while(|&ancestor| ancestor != select)
        .find(|&ancestor| {
            tree.get(ancestor)
                .is_some_and(|node| node.is_html("optgroup"))
        })
}

/// Whether no node from `id`, an `option` or `optgroup` of `select`, up to the `select` has
/// `display: none`.
#[must_use]
pub fn is_displayed_in(tree: &VirtualTree, cache: &StyleCache, select: NodeId, id: NodeId) -> bool {
    !tree
        .ancestors(id)
        .take_while(|&ancestor| ancestor != select)
        .any(|ancestor| is_display_none(tree, cache, ancestor))
}

/// The `optgroup`s and `option`s of `select` that have a row in its popup, in tree order. A group
/// has one when it is displayed and holds an option of the `select`, an option when it is
/// displayed.
#[must_use]
pub fn popup_row_ids(tree: &VirtualTree, cache: &StyleCache, select: NodeId) -> Vec<NodeId> {
    let mut ids = Vec::new();
    let mut heading = None;
    let displayed = |id| is_displayed_in(tree, cache, select, id);
    for option in options(tree, select) {
        let group = group_of(tree, select, option);
        if group != heading {
            heading = group;
            ids.extend(group.filter(|&group| displayed(group)));
        }
        if displayed(option) {
            ids.push(option);
        }
    }
    ids
}

/// The rows of the popup of `select`.
fn rows(tree: &VirtualTree, cache: &StyleCache, select: NodeId) -> Vec<PopupRow> {
    let row = |id| {
        let node = tree.get(id);
        let (label, kind) = if node.is_some_and(|node| node.is_html("optgroup")) {
            let label = node
                .and_then(|node| node.attributes().get("label"))
                .map_or_default(inca_node::AttributeValue::text);
            let disabled = is_actually_disabled(tree, id);
            (label, RowKind::Group { disabled })
        } else {
            let kind = RowKind::Option {
                selected: is_selected(tree, id),
                disabled: is_actually_disabled(tree, id),
                indented: group_of(tree, select, id).is_some(),
            };
            (option_label(tree, id), kind)
        };
        PopupRow {
            id,
            label: one_line(&label),
            visible: !is_invisible(tree, cache, id),
            kind,
        }
    };
    popup_row_ids(tree, cache, select)
        .into_iter()
        .map(row)
        .collect()
}

/// Fills the parts that `style` leaves unset with those of a native `select`. The author's
/// decoration stays.
pub(super) fn native_select_style(style: &mut StyleSpec, disabled: bool) {
    let (border, background) = if disabled {
        (
            ColorSpec {
                rgb: 0x76_7676,
                alpha: 82,
            },
            ColorSpec::opaque(0xf8_f8f8),
        )
    } else {
        (ColorSpec::opaque(0x76_7676), ColorSpec::opaque(0xff_ffff))
    };
    style.border_width.get_or_insert(1.0);
    style.border_color.get_or_insert(border);
    style.background.get_or_insert(background);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::spec::{ElementSpec, build_spec};
    use crate::tests::Fixture;
    use crate::{set_style, set_style_text};
    use inca_node::tree::SelectPopup;

    /// A `select` under the fixture's root with one `option` per label of `labels`.
    fn select(f: &mut Fixture, labels: &[&str]) -> (NodeId, Vec<NodeId>) {
        let id = f.add(f.root, "select", "s");
        let options = labels.iter().map(|label| option(f, id, label)).collect();
        (id, options)
    }

    fn option(f: &mut Fixture, parent: NodeId, label: &str) -> NodeId {
        let id = f.add(parent, "option", label);
        f.attr(id, "label", label);
        id
    }

    fn built(f: &Fixture, id: NodeId) -> ElementSpec {
        build_spec(&f.tree, &f.cache, id).unwrap()
    }

    fn select_of(spec: &ElementSpec) -> SelectSpec {
        match &spec.tag {
            ElementTag::Select(select) => select.clone(),
            tag => panic!("not a select: {tag:?}"),
        }
    }

    fn open(f: &mut Fixture, select: NodeId, highlighted: Option<NodeId>) {
        f.tree.set_popup(Some(SelectPopup {
            select,
            highlighted,
            pending: None,
        }));
    }

    #[test]
    fn a_select_builds_the_labels_it_shows() {
        let mut f = Fixture::new();
        let (id, options) = select(&mut f, &["a", "long"]);
        f.tree.set_selectedness(options[1], true, false);

        let spec = built(&f, id);
        let want = SelectSpec {
            label: "long".into(),
            labels: vec!["a".into(), "long".into()],
            native: true,
            disabled: false,
            fit_width: true,
            popup: None,
        };
        assert_eq!(select_of(&spec), want);
        assert_eq!(spec.children, []);
    }

    #[rstest]
    #[case::multiple("multiple", "")]
    #[case::size("size", "3")]
    fn a_list_box_builds_the_same_control(#[case] name: &str, #[case] value: &str) {
        let mut f = Fixture::new();
        let (id, _) = select(&mut f, &["a"]);
        f.attr(id, name, value);

        assert!(select_of(&built(&f, id)).native);
        assert_eq!(built(&f, id).children, []);
    }

    #[rstest]
    #[case::block_parent("block", "", true)]
    #[case::flex_parent("flex", "", false)]
    #[case::grid_parent("grid", "", false)]
    #[case::author_width("block", "50px", false)]
    #[case::auto_width("block", "auto", true)]
    fn a_select_fits_its_width_only_where_auto_would_stretch(
        #[case] display: &str,
        #[case] width: &str,
        #[case] want: bool,
    ) {
        let mut f = Fixture::new();
        set_style(&mut f.tree, f.root, "display", display).unwrap();
        let (id, _) = select(&mut f, &["a"]);
        if !width.is_empty() {
            set_style(&mut f.tree, id, "width", width).unwrap();
        }

        assert_eq!(select_of(&built(&f, id)).fit_width, want);
    }

    #[rstest]
    #[case::enabled(false, 0x76_7676, 255, 0xff_ffff)]
    #[case::disabled(true, 0x76_7676, 82, 0xf8_f8f8)]
    fn a_plain_select_takes_the_native_frame_and_background(
        #[case] disabled: bool,
        #[case] rgb: u32,
        #[case] alpha: u8,
        #[case] background: u32,
    ) {
        let mut f = Fixture::new();
        let (id, _) = select(&mut f, &["a"]);
        if disabled {
            f.attr(id, "disabled", "");
        }

        let style = built(&f, id).style;
        assert_eq!(style.border_width, Some(1.0));
        assert_eq!(style.border_color, Some(ColorSpec { rgb, alpha }));
        assert_eq!(style.background, Some(ColorSpec::opaque(background)));
        assert_eq!(style.corner_radius, None);
    }

    #[test]
    fn an_author_decoration_of_a_select_is_kept() {
        let mut f = Fixture::new();
        let (id, _) = select(&mut f, &["a"]);
        set_style_text(
            &mut f.tree,
            id,
            "background: #ff0000; border-width: 2px; border-radius: 4px; padding: 10px",
        )
        .unwrap();

        let style = built(&f, id).style;
        assert_eq!(style.background, Some(ColorSpec::opaque(0xff_0000)));
        assert_eq!(style.border_width, Some(2.0));
        assert_eq!(style.corner_radius, Some(4.0));
        assert_eq!(style.padding.top, Some(10.0));
    }

    #[test]
    fn a_border_color_alone_colors_the_default_frame() {
        let mut f = Fixture::new();
        let (id, _) = select(&mut f, &["a"]);
        set_style(&mut f.tree, id, "border_color", "#0000ff").unwrap();

        let style = built(&f, id).style;
        assert_eq!(style.border_width, Some(1.0));
        assert_eq!(style.border_color, Some(ColorSpec::opaque(0x00_00ff)));
    }

    #[test]
    fn a_select_without_appearance_has_no_native_frame_or_background() {
        let mut f = Fixture::new();
        let (id, _) = select(&mut f, &["a"]);
        set_style(&mut f.tree, id, "appearance", "none").unwrap();

        let spec = built(&f, id);
        assert!(!select_of(&spec).native);
        assert_eq!(spec.style.border_width, None);
        assert_eq!(spec.style.background, None);
    }

    #[rstest]
    #[case::enabled("", None)]
    #[case::disabled("disabled", Some(0.7))]
    #[case::disabled_without_appearance("disabled appearance", Some(0.7))]
    #[case::disabled_with_an_opacity("disabled opacity", Some(0.5))]
    fn the_user_agent_dims_a_disabled_select(#[case] set: &str, #[case] opacity: Option<f64>) {
        let mut f = Fixture::new();
        let (id, _) = select(&mut f, &["a"]);
        if set.contains("disabled") {
            f.attr(id, "disabled", "");
        }
        if set.contains("appearance") {
            set_style(&mut f.tree, id, "appearance", "none").unwrap();
        }
        if set.contains("opacity") {
            set_style(&mut f.tree, id, "opacity", 0.5).unwrap();
        }

        let style = built(&f, id).style;
        assert_eq!(style.opacity, opacity);
        assert_eq!(
            style.text_color,
            opacity.map(|_| ColorSpec::opaque(0x80_8080))
        );
        assert_eq!(style.text_size, Some(13.333_333));
        assert_eq!(style.margin, crate::spec::EdgesSpec::default());
    }

    #[test]
    fn a_popup_lists_headings_and_options_with_their_states() {
        let mut f = Fixture::new();
        let (id, options) = select(&mut f, &["a"]);
        let group = f.add(id, "optgroup", "g");
        f.attr(group, "label", "group");
        f.attr(group, "disabled", "");
        let inner = option(&mut f, group, "b");
        let none = option(&mut f, id, "none");
        set_style(&mut f.tree, none, "display", "none").unwrap();
        let hidden = option(&mut f, id, "hidden");
        f.attr(hidden, "hidden", "");
        let blank = option(&mut f, id, "blank");
        set_style(&mut f.tree, blank, "visibility", "hidden").unwrap();
        f.tree.set_selectedness(options[0], true, false);
        open(&mut f, id, Some(options[0]));

        let popup = select_of(&built(&f, id)).popup.unwrap();
        let option_row = |selected, disabled, indented| RowKind::Option {
            selected,
            disabled,
            indented,
        };
        let rows: Vec<_> = popup
            .rows
            .iter()
            .map(|row| (row.id, &*row.label, row.visible, row.kind))
            .collect();
        assert_eq!(
            rows,
            [
                (options[0], "a", true, option_row(true, false, false)),
                (group, "group", true, RowKind::Group { disabled: true }),
                (inner, "b", true, option_row(false, true, true)),
                (blank, "blank", false, option_row(false, false, false)),
            ]
        );
        assert_eq!(popup.highlighted, Some(options[0]));
    }

    #[rstest]
    #[case::group_with_display_none("optgroup", "display")]
    #[case::group_with_hidden("optgroup", "hidden")]
    #[case::wrapper_around_a_group("group in a div", "display")]
    #[case::wrapper_around_an_option("option in a div", "display")]
    fn a_popup_leaves_out_what_is_under_a_node_not_displayed(
        #[case] shape: &str,
        #[case] by: &str,
    ) {
        let mut f = Fixture::new();
        let (id, _) = select(&mut f, &[]);
        let outer = match shape {
            "optgroup" => f.add(id, "optgroup", "g"),
            _ => f.add(id, "div", "d"),
        };
        let parent = match shape {
            "group in a div" => f.add(outer, "optgroup", "g"),
            _ => outer,
        };
        option(&mut f, parent, "gone");
        let after = option(&mut f, id, "after");
        if by == "hidden" {
            f.attr(outer, "hidden", "");
        } else {
            set_style(&mut f.tree, outer, "display", "none").unwrap();
        }
        open(&mut f, id, None);

        let popup = select_of(&built(&f, id)).popup.unwrap();

        let rows: Vec<_> = popup.rows.iter().map(|row| row.id).collect();
        assert_eq!(rows, [after]);
    }
}
