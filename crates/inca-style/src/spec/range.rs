// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The element spec of a range `input`: the state its slider is drawn from, and the size of the
//! native control.

use super::{ColorSpec, ElementTag};
use inca_node::form::{
    InputKind, Limits, input_kind, is_actually_disabled, parse_float, sanitize_value,
};
use inca_node::tree::{NodeId, VirtualTree};
use inca_node::{Direction, directionality};

/// The width, in px, of a range with no size of its own, measured in Chromium 153.
pub const RANGE_WIDTH_PX: f32 = 129.0;
/// The height, in px, of a range with no size of its own, measured in Chromium 153.
pub const RANGE_HEIGHT_PX: f32 = 16.0;
/// The width, in px, that the thumb of a range takes along its track.
const THUMB_SLOT_PX: f32 = 16.0;
/// The diameter, in px, of the thumb of a range.
pub const THUMB_PX: f32 = 14.0;

/// The distance, in px, that the center of the thumb travels in a content box `width` wide.
fn thumb_travel(width: f32) -> f32 {
    (width - THUMB_SLOT_PX).max(0.0)
}

/// The x of the center of the thumb in the content box from `left`, `width` wide, at `position`
/// from the minimum (0) to the maximum (1). With `rtl` the minimum is at the right.
#[must_use]
pub fn thumb_center(left: f32, width: f32, position: f32, rtl: bool) -> f32 {
    let along = THUMB_SLOT_PX / 2.0 + thumb_travel(width) * position;
    if rtl {
        left + width - along
    } else {
        left + along
    }
}

/// Where `x` lies along the travel of the thumb in the content box from `left`, `width` wide, from
/// the left end (0) to the right end (1).
#[must_use]
pub fn thumb_fraction(left: f32, width: f32, x: f32) -> f64 {
    let travel = f64::from(thumb_travel(width));
    if travel <= 0.0 {
        return 0.0;
    }
    let along = f64::from(x) - f64::from(left) - f64::from(THUMB_SLOT_PX) / 2.0;
    (along / travel).clamp(0.0, 1.0)
}

/// What the pointer does with a range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangePointer {
    /// Neither over the input nor pressing it.
    Away,
    /// Over the input.
    Hovering,
    /// Pressing the input, wherever the pointer is.
    Pressing {
        /// Whether the pointer is over the input.
        hovered: bool,
    },
}

/// The state a range `input` is drawn from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangeSpec {
    /// Where the value lies from the minimum (0) to the maximum (1).
    pub position: f32,
    /// `true` while the input is disabled, by itself or by a `fieldset`.
    pub disabled: bool,
    /// The used `accent-color`; `None` is `auto`.
    pub accent: Option<ColorSpec>,
    /// Whether the minimum is at the right.
    pub rtl: bool,
    /// `false` with `appearance: none`, which draws the thumb alone.
    pub track: bool,
    /// What the pointer does with the input.
    pub pointer: RangePointer,
}

/// The tag of `id` when it is an HTML range `input`, with `track` set unless `native` is false.
/// `None` for any other node.
pub(super) fn tag(
    tree: &VirtualTree,
    id: NodeId,
    native: bool,
    accent: Option<ColorSpec>,
) -> Option<ElementTag> {
    let node = tree
        .get(id)
        .filter(|node| node.is_html("input") && input_kind(node) == InputKind::Range)?;
    let value = sanitize_value(node, tree.control_value(id), &str::to_owned);
    let limits = Limits::of(node, InputKind::Range);
    let (min, max) = (limits.min.unwrap_or(0.0), limits.max.unwrap_or(100.0));
    let value = parse_float(&value).unwrap_or(min);
    // Halved, so that the span of two huge limits stays finite.
    let span = max / 2.0 - min / 2.0;
    #[allow(clippy::cast_possible_truncation)]
    let position = if span > 0.0 {
        ((value / 2.0 - min / 2.0) / span).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let pointer = if tree.is_active(id) {
        RangePointer::Pressing {
            hovered: tree.is_hovered(id),
        }
    } else if tree.is_hovered(id) {
        RangePointer::Hovering
    } else {
        RangePointer::Away
    };
    Some(ElementTag::Range(RangeSpec {
        position,
        disabled: is_actually_disabled(tree, id),
        accent,
        rtl: directionality(tree, id) == Direction::Rtl,
        track: native,
        pointer,
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::float_cmp)]

    use rstest::rstest;

    use super::*;
    use crate::spec::{ElementSpec, LengthSpec, OutlineStyleSpec, build_spec};
    use crate::tests::{Fixture, sides};
    use crate::{set_style, set_style_text};

    /// An `input` of `type="range"` under the fixture's root, with `attributes`.
    fn input(f: &mut Fixture, attributes: &[(&str, &str)]) -> NodeId {
        let id = f.add(f.root, "input", "t");
        f.attr(id, "type", "range");
        for (name, value) in attributes {
            f.attr(id, name, *value);
        }
        id
    }

    fn built(f: &Fixture, id: NodeId) -> ElementSpec {
        build_spec(&f.tree, &f.cache, id).unwrap()
    }

    fn range_of(spec: &ElementSpec) -> RangeSpec {
        match spec.tag {
            ElementTag::Range(range) => range,
            ref tag => panic!("not a range: {tag:?}"),
        }
    }

    const UNUSED: RangeSpec = RangeSpec {
        position: 0.5,
        disabled: false,
        accent: None,
        rtl: false,
        track: true,
        pointer: RangePointer::Away,
    };

    #[test]
    fn a_range_never_used_builds_a_range_at_its_default() {
        let mut f = Fixture::new();
        let id = input(&mut f, &[]);

        assert_eq!(range_of(&built(&f, id)), UNUSED);
    }

    #[rstest]
    #[case::value(&[], "25", 0.25)]
    #[case::limits(&[("min", "10"), ("max", "20")], "12", 0.2)]
    #[case::above_the_maximum(&[], "400", 1.0)]
    #[case::no_span(&[("min", "5"), ("max", "3")], "4", 0.0)]
    #[case::huge_limits(&[("min", "-1e308"), ("max", "1e308")], "0", 0.5)]
    fn the_position_is_that_of_the_sanitized_value(
        #[case] attributes: &[(&str, &str)],
        #[case] value: &str,
        #[case] position: f32,
    ) {
        let mut f = Fixture::new();
        let id = input(&mut f, attributes);
        f.tree.set_control_value(id, value, false);

        assert_eq!(range_of(&built(&f, id)).position, position);
    }

    #[test]
    fn a_range_spec_takes_the_state_of_its_input() {
        let mut f = Fixture::new();
        let id = input(&mut f, &[("disabled", ""), ("dir", "rtl")]);
        set_style(&mut f.tree, id, "accent_color", "#ff0000").unwrap();

        assert_eq!(
            range_of(&built(&f, id)),
            RangeSpec {
                disabled: true,
                accent: Some(ColorSpec::opaque(0xff_0000)),
                rtl: true,
                ..UNUSED
            }
        );
    }

    #[rstest]
    #[case::left_to_right(116.0, false, 43.0)]
    #[case::right_to_left(116.0, true, 93.0)]
    #[case::narrower_than_the_slot_right_to_left(10.0, true, 12.0)]
    fn the_thumb_center_lies_along_its_travel(
        #[case] width: f32,
        #[case] rtl: bool,
        #[case] want: f32,
    ) {
        assert_eq!(thumb_center(10.0, width, 0.25, rtl), want);
    }

    #[rstest]
    #[case::hovered(true, false, RangePointer::Hovering)]
    #[case::on_the_pressed_path(false, true, RangePointer::Pressing { hovered: false })]
    #[case::pressed_and_hovered(true, true, RangePointer::Pressing { hovered: true })]
    fn a_range_spec_reads_the_pointer_state(
        #[case] hovered: bool,
        #[case] pressed: bool,
        #[case] want: RangePointer,
    ) {
        let mut f = Fixture::new();
        let id = input(&mut f, &[]);
        let path = [id, f.root];
        if hovered {
            f.tree.set_hover_path(&path);
        }
        if pressed {
            f.tree.set_active_path(&path);
        }

        assert_eq!(range_of(&built(&f, id)).pointer, want);
    }

    const BOXED: &str = "background: #ff0000; border-width: 2px; padding: 5px";

    #[rstest]
    #[case::native("auto", true)]
    #[case::none("none", false)]
    fn appearance_none_swaps_the_track_for_the_author_box(
        #[case] appearance: &str,
        #[case] native: bool,
    ) {
        let mut f = Fixture::new();
        let id = input(&mut f, &[]);
        set_style_text(
            &mut f.tree,
            id,
            &format!("{BOXED}; appearance: {appearance}"),
        )
        .unwrap();
        f.add(id, "div", "c");

        let spec = built(&f, id);

        assert_eq!(range_of(&spec).track, native);
        assert_eq!(spec.style.background.is_none(), native);
        assert_eq!(spec.style.border_width, (!native).then_some(2.0));
        assert_eq!(sides(spec.style.padding), [(!native).then_some(5.0); 4]);
        assert_eq!(spec.children, []);
    }

    const fn px(value: f64) -> LengthSpec {
        LengthSpec::Px(value)
    }

    #[rstest]
    #[case::native("auto")]
    #[case::none("none")]
    fn a_range_takes_the_native_box_metrics_under_either_appearance(#[case] appearance: &str) {
        let mut f = Fixture::new();
        let id = input(&mut f, &[]);
        set_style(&mut f.tree, id, "appearance", appearance).unwrap();

        let style = built(&f, id).style;

        assert_eq!(
            (
                sides(style.margin),
                style.width,
                style.min_width,
                style.min_height
            ),
            (
                [Some(px(2.0)); 4],
                Some(px(129.0)),
                Some(px(129.0)),
                Some(px(16.0))
            )
        );
    }

    #[test]
    fn an_author_size_beats_the_size_of_a_range() {
        let mut f = Fixture::new();
        let id = input(&mut f, &[]);
        set_style_text(&mut f.tree, id, "width: 60px; height: 8px").unwrap();

        let style = built(&f, id).style;

        assert_eq!(
            [style.width, style.height, style.min_width, style.min_height],
            [px(60.0), px(8.0), px(60.0), px(8.0)].map(Some)
        );
    }

    #[test]
    fn a_focused_range_gets_the_focus_ring_with_no_offset() {
        let mut f = Fixture::new();
        let id = input(&mut f, &[]);
        f.tree.set_focus(Some(id));
        f.tree.set_focus_indicated(true);

        let outline = built(&f, id).style.outline.unwrap();

        assert_eq!(
            (outline.width, outline.style, outline.offset),
            (1.0, OutlineStyleSpec::Auto, 0.0)
        );
    }
}
