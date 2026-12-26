// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Test helpers that the tests of several modules share.

#![allow(clippy::unwrap_used, clippy::float_cmp)]

use crate::element::*;
use crate::event_sink::{EventSink, Reveal};
use crate::input::{InputRequest, TextControlLayout};
use crate::pointer::{mouse_target, pressed_target};
use crate::scrollbar::Scrollbars;
use gpui::point;
use gpui::prelude::*;
use gpui::size;
use gpui::{App, MouseUpEvent, ScrollHandle, Window, px};
use gpui::{BorderStyle, Bounds, Hsla, Pixels, Point, Quad};
use gpui::{Context, Render, TestAppContext, VisualTestContext};
use inca_document::EventPayload;
use inca_document::TextControlState;
use inca_node::LineBreaks;
use inca_node::tree::AttributeValue;
use inca_node::tree::{NodeId, VirtualTree};
use inca_style::StyleCache;
use inca_style::set_style;
use inca_style::spec::{StyleSpec, build_spec, wheel_axes};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub(crate) fn num(n: f64) -> AttributeValue {
    AttributeValue::Number(n)
}

pub(crate) fn text(s: &str) -> AttributeValue {
    AttributeValue::String(s.to_owned())
}

/// `(event, target, mouse_target, pressed_target)` of each report.
// State of one test.
#[allow(clippy::disallowed_types)]
pub(crate) type Calls = Rc<RefCell<Vec<(String, NodeId, Option<NodeId>, Option<NodeId>)>>>;

// Records what the tracker reports; a release is `"release"`.
// State of one test.
#[allow(clippy::disallowed_types)]
#[derive(Clone)]
pub(crate) struct Probe {
    pub(crate) tracks: bool,
    pub(crate) calls: Calls,
    /// `(event, Window::default_prevented)` at each `pointer_input`.
    pub(crate) prevented: Rc<RefCell<Vec<(String, bool)>>>,
    /// The event whose `pointer_input` calls `Window::prevent_default`, as a canceled listener does.
    pub(crate) cancels: Option<&'static str>,
    /// `(event, payload)` of each `pointer_input` and `fire`.
    pub(crate) payloads: Rc<RefCell<Vec<(String, EventPayload)>>>,
    pub(crate) layouts: Rc<RefCell<HashMap<NodeId, NodeLayout>>>,
    pub(crate) handles: Rc<RefCell<HashMap<NodeId, ScrollHandle>>>,
    /// The tree the view renders, read for `wheel_axes`.
    pub(crate) tree: Rc<RefCell<VirtualTree>>,
    /// The text state of each `input` node.
    pub(crate) text_controls: Rc<RefCell<HashMap<NodeId, TextControlState>>>,
    /// Where the last frame drew the text of each `input` node.
    pub(crate) layouts_of_text_controls: Rc<RefCell<HashMap<NodeId, TextControlLayout>>>,
    /// The requests the platform's text input sent.
    pub(crate) requests: Rc<RefCell<Vec<(NodeId, InputRequest)>>>,
    /// The reveal each text control waits for, taken by the next frame.
    pub(crate) reveals: Rc<RefCell<HashMap<NodeId, Reveal>>>,
    /// The node whose focus handle `focus_handle` gives.
    pub(crate) focus: Rc<RefCell<Option<(NodeId, gpui::FocusHandle)>>>,
    /// The mode the view renders its scrollbars in.
    pub(crate) mode: Scrollbars,
    /// The mode the view renders in once set, in place of `mode`.
    pub(crate) mode_now: Rc<Cell<Option<Scrollbars>>>,
    /// The `(node, hovered)` of each `hover_changed`.
    pub(crate) hovers: Rc<RefCell<Vec<(NodeId, bool)>>>,
    /// The `(call, node)` of each `bar_pressed` and `bar_released`.
    pub(crate) bars: Rc<RefCell<Vec<(String, NodeId)>>>,
    /// How many times the view rendered.
    pub(crate) renders: Rc<Cell<usize>>,
    /// The `(call, node)` of each report of a popup; the node of `rows` is the row count.
    pub(crate) popups: Rc<RefCell<Vec<(&'static str, u32)>>>,
}

impl EventSink for Probe {
    fn tracks_pointer(&self) -> bool {
        self.tracks
    }

    fn fire(
        &self,
        start: NodeId,
        event: &str,
        payload: &EventPayload,
        _: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.payloads
            .borrow_mut()
            .push((event.to_owned(), payload.clone()));
        self.calls
            .borrow_mut()
            .push((format!("fire {event}"), start, mouse_target(cx), None));
        false
    }

    fn focus_handle(&self, id: NodeId) -> Option<gpui::FocusHandle> {
        let focus = self.focus.borrow();
        let (node, handle) = focus.as_ref()?;
        (*node == id).then(|| handle.clone())
    }

    fn scroll_handle(&self, id: NodeId) -> Option<ScrollHandle> {
        Some(self.handles.borrow_mut().entry(id).or_default().clone())
    }

    fn wheel_axes(&self, id: NodeId) -> Option<inca_style::WheelAxes> {
        wheel_axes(&self.tree.borrow(), &StyleCache::new(), id)
    }

    fn clear_layout(&self) {
        self.layouts.borrow_mut().clear();
    }

    fn record_layout(&self, id: NodeId, layout: NodeLayout) {
        self.layouts.borrow_mut().insert(id, layout);
    }

    fn pointer_input(
        &self,
        event: &str,
        target: NodeId,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        let button = match payload {
            EventPayload::Mouse(mouse) => mouse.button,
            _ => 0,
        };
        self.calls.borrow_mut().push((
            event.to_owned(),
            target,
            mouse_target(cx),
            pressed_target(cx, button),
        ));
        self.prevented
            .borrow_mut()
            .push((event.to_owned(), window.default_prevented()));
        self.payloads
            .borrow_mut()
            .push((event.to_owned(), payload.clone()));
        if self.cancels == Some(event) {
            window.prevent_default();
        }
    }

    fn pointer_released(
        &self,
        _: &MouseUpEvent,
        pressed: Option<NodeId>,
        released: NodeId,
        _: &mut Window,
        _: &mut App,
    ) {
        self.calls
            .borrow_mut()
            .push(("release".to_owned(), released, Some(released), pressed));
    }

    fn hover_changed(&self, id: NodeId, hovered: bool, _: &mut Window, _: &mut App) {
        self.hovers.borrow_mut().push((id, hovered));
    }

    fn bar_pressed(&self, id: NodeId, _: &EventPayload, _: &mut Window, _: &mut App) {
        self.bars.borrow_mut().push(("bar_pressed".to_owned(), id));
    }

    fn bar_released(&self, id: NodeId, _: &EventPayload, _: &mut Window, _: &mut App) {
        self.bars.borrow_mut().push(("bar_released".to_owned(), id));
    }

    fn bar_drag(&self, id: NodeId, active: bool, window: &mut Window, _: &mut App) {
        let name = if active { "bar_drag" } else { "bar_drag_end" };
        self.bars.borrow_mut().push((name.to_owned(), id));
        if !active {
            // A restyle at the end of a drag requests a redraw.
            window.refresh();
        }
    }

    fn popup_highlight(&self, _: NodeId, option: NodeId, _: &mut Window, _: &mut App) {
        self.popups.borrow_mut().push(("highlight", option));
    }

    fn popup_choose(&self, _: NodeId, option: NodeId, _: &mut Window, _: &mut App) {
        self.popups.borrow_mut().push(("choose", option));
    }

    fn popup_pressed(&self, payload: &EventPayload, _: &mut Window, _: &mut App) {
        if let EventPayload::Mouse(mouse) = payload {
            let button = u32::from(mouse.button);
            self.popups.borrow_mut().push(("pressed", button));
        }
    }

    fn popup_rows(&self, _: NodeId, shown: usize) {
        let shown = u32::try_from(shown).unwrap();
        self.popups.borrow_mut().push(("rows", shown));
    }

    fn text_control(&self, id: NodeId) -> Option<TextControlState> {
        self.text_controls.borrow().get(&id).cloned()
    }

    fn text_control_layout(&self, id: NodeId) -> TextControlLayout {
        self.layouts_of_text_controls
            .borrow()
            .get(&id)
            .cloned()
            .unwrap_or_default()
    }

    fn record_text_control(&self, id: NodeId, layout: TextControlLayout) {
        self.layouts_of_text_controls
            .borrow_mut()
            .insert(id, layout);
    }

    fn input_request(&self, id: NodeId, request: InputRequest, _: &mut Window, _: &mut App) {
        self.requests.borrow_mut().push((id, request));
    }

    fn take_caret_reveal(&self, id: NodeId) -> Option<Reveal> {
        self.reveals.borrow_mut().remove(&id)
    }
}

pub(crate) struct ProbeView(pub(crate) Probe);

impl Render for ProbeView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.renders.set(self.0.renders.get() + 1);
        let mode = self.0.mode_now.get().unwrap_or(self.0.mode);
        render_tree(
            &self.0.tree.borrow(),
            &StyleCache::new(),
            0,
            &self.0,
            mode,
            None,
        )
        .unwrap()
    }
}

// State of one test.
#[allow(clippy::disallowed_types)]
pub(crate) struct Scene {
    pub(crate) cx: VisualTestContext,
    pub(crate) calls: Calls,
    pub(crate) prevented: Rc<RefCell<Vec<(String, bool)>>>,
    pub(crate) payloads: Rc<RefCell<Vec<(String, EventPayload)>>>,
    pub(crate) focus: Rc<RefCell<Option<(NodeId, gpui::FocusHandle)>>>,
}

pub(crate) fn probe() -> Probe {
    Probe {
        tracks: true,
        calls: Calls::default(),
        prevented: Rc::default(),
        cancels: None,
        payloads: Rc::default(),
        layouts: Rc::default(),
        handles: Rc::default(),
        tree: Rc::default(),
        text_controls: Rc::default(),
        layouts_of_text_controls: Rc::default(),
        requests: Rc::default(),
        reveals: Rc::default(),
        focus: Rc::default(),
        mode: Scrollbars::Overlay,
        mode_now: Rc::default(),
        hovers: Rc::default(),
        bars: Rc::default(),
        renders: Rc::default(),
        popups: Rc::default(),
    }
}

/// A probe whose view renders `tree`.
// State of one test.
#[allow(clippy::disallowed_types)]
pub(crate) fn probe_of(tree: VirtualTree) -> Probe {
    Probe {
        tree: Rc::new(RefCell::new(tree)),
        ..probe()
    }
}

// Node 0 (200x200) holds node 1 (100x100), which holds node 2 (50x50),
// all at the origin.
pub(crate) fn probe_tree(cx: &mut TestAppContext, tracks: bool) -> Scene {
    let mut tree = VirtualTree::new();
    let ids: Vec<_> = (0..3).map(|_| tree.create_node("div").unwrap()).collect();
    for (id, side) in ids.iter().zip([200.0, 100.0, 50.0]) {
        set_style(&mut tree, *id, "width", side).unwrap();
        set_style(&mut tree, *id, "height", side).unwrap();
    }
    tree.append_child(ids[0], ids[1]).unwrap();
    tree.append_child(ids[1], ids[2]).unwrap();
    let mut probe = probe_of(tree);
    probe.tracks = tracks;
    let calls = Rc::clone(&probe.calls);
    let prevented = Rc::clone(&probe.prevented);
    let payloads = Rc::clone(&probe.payloads);
    let focus = Rc::clone(&probe.focus);
    let window = cx.add_window(|_, _| ProbeView(probe));
    cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    Scene {
        cx: VisualTestContext::from_window(window.into(), cx),
        calls,
        prevented,
        payloads,
        focus,
    }
}

/// The entities of type `T` that [`capture_entities`] collected.
// State of one test.
#[allow(clippy::disallowed_types)]
pub(crate) type Entities<T> = Rc<RefCell<Vec<gpui::Entity<T>>>>;

/// Every entity of type `T` created from now on, in creation order. Call it before the first draw
/// of the window.
// State of one test.
#[allow(clippy::disallowed_types)]
pub(crate) fn capture_entities<T: 'static>(cx: &mut TestAppContext) -> Entities<T> {
    let entities = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&entities);
    cx.update(|cx: &mut App| {
        cx.observe_new(move |_: &mut T, _, cx| seen.borrow_mut().push(cx.entity()))
            .detach();
    });
    entities
}

/// A 100x100 root styled `root_props` that holds a 300x300 child (node 1).
pub(crate) fn bar_tree(root_props: &[(&str, &str)]) -> VirtualTree {
    let mut tree = VirtualTree::new();
    let root = boxed(&mut tree, None, 100., 100.);
    for (key, value) in root_props {
        set_style(&mut tree, root, *key, *value).unwrap();
    }
    boxed(&mut tree, Some(root), 300., 300.);
    tree
}

/// A 200x200 root (node 0) that holds a 100x100 scroller styled `props` (node 1) and a 50x50
/// sibling (node 3) below it. The scroller holds a 300x300 child (node 2).
pub(crate) fn nested_bar_tree(props: &[(&str, &str)]) -> VirtualTree {
    let mut tree = VirtualTree::new();
    let root = boxed(&mut tree, None, 200., 200.);
    let scroller = boxed(&mut tree, Some(root), 100., 100.);
    for (key, value) in props {
        set_style(&mut tree, scroller, *key, *value).unwrap();
    }
    boxed(&mut tree, Some(scroller), 300., 300.);
    boxed(&mut tree, Some(root), 50., 50.);
    tree
}

/// A window that renders the probe's tree in the probe's mode, drawn once.
pub(crate) struct BarScene {
    pub(crate) probe: Probe,
    pub(crate) cx: VisualTestContext,
}

impl BarScene {
    pub(crate) fn new(cx: &mut TestAppContext, mode: Scrollbars, tree: VirtualTree) -> Self {
        Self::with_probe(
            cx,
            Probe {
                mode,
                ..probe_of(tree)
            },
        )
    }

    pub(crate) fn with_probe(cx: &mut TestAppContext, probe: Probe) -> Self {
        let view = probe.clone();
        let window = cx.add_window(|_, _| ProbeView(view));
        let mut scene = Self {
            probe,
            cx: VisualTestContext::from_window(window.into(), cx),
        };
        scene.frame();
        scene
    }

    pub(crate) fn frame(&mut self) {
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// Focuses `TEXTAREA`, whose focus handle the probe gives, and draws.
    pub(crate) fn focus(&mut self) {
        let handle = self.cx.update(|_, cx| cx.focus_handle());
        *self.probe.focus.borrow_mut() = Some((TEXTAREA, handle.clone()));
        self.cx.update(|window, cx| handle.focus(window, cx));
        self.frame();
    }

    /// The `(x, y, width, height)` in pixels of each quad the last frame painted.
    pub(crate) fn quads(&mut self) -> Vec<(f32, f32, f32, f32)> {
        self.cx.update(|window, _| {
            let scale = window.scale_factor();
            window
                .painted_quads()
                .iter()
                .map(|quad| scaled(&quad.bounds, scale))
                .collect()
        })
    }

    /// The `(x, y, width, height)` in pixels of each underline the last frame painted.
    pub(crate) fn underlines(&mut self) -> Vec<(f32, f32, f32, f32)> {
        self.cx.update(|window, _| {
            let scale = window.scale_factor();
            window
                .painted_underlines()
                .iter()
                .map(|underline| scaled(&underline.bounds, scale))
                .collect()
        })
    }

    /// How many callbacks the window ran for the next frame it was asked for.
    pub(crate) fn next_frame_requests(&mut self) -> usize {
        self.cx.update(Window::simulate_next_frame)
    }

    /// The scroll handle of `node`, which the first frame created.
    pub(crate) fn handle(&self, node: NodeId) -> ScrollHandle {
        self.probe.handles.borrow()[&node].clone()
    }

    /// Moves the pointer to `(x, y)` with no button held.
    pub(crate) fn move_to(&mut self, (x, y): (f32, f32)) {
        self.cx
            .simulate_mouse_move(point(px(x), px(y)), None, gpui::Modifiers::none());
    }

    /// Moves the pointer to `(x, y)` with the left button held.
    pub(crate) fn drag_to(&mut self, (x, y): (f32, f32)) {
        self.cx.simulate_mouse_move(
            point(px(x), px(y)),
            gpui::MouseButton::Left,
            gpui::Modifiers::none(),
        );
    }

    pub(crate) fn press(&mut self, (x, y): (f32, f32), button: gpui::MouseButton) {
        self.cx
            .simulate_mouse_down(point(px(x), px(y)), button, gpui::Modifiers::none());
    }

    pub(crate) fn release(&mut self, (x, y): (f32, f32), button: gpui::MouseButton) {
        self.cx
            .simulate_mouse_up(point(px(x), px(y)), button, gpui::Modifiers::none());
    }

    /// One wheel step of `delta` at `(x, y)`, then a draw.
    pub(crate) fn wheel(&mut self, at: (f32, f32), delta: f32) {
        self.wheel_undrawn(at, delta);
        self.frame();
    }

    /// One wheel step of `delta` at `(x, y)`. The window draws what the step refreshes.
    pub(crate) fn wheel_undrawn(&mut self, (x, y): (f32, f32), delta: f32) {
        self.cx.simulate_event(gpui::ScrollEvent {
            position: point(px(x), px(y)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(delta))),
            ..Default::default()
        });
    }

    /// The events the probe saw, as `(event, target)` pairs.
    pub(crate) fn events(&self) -> Vec<(String, NodeId)> {
        let calls = self.probe.calls.borrow();
        calls.iter().map(|c| (c.0.clone(), c.1)).collect()
    }
}

fn scaled(bounds: &gpui::Bounds<gpui::ScaledPixels>, scale: f32) -> (f32, f32, f32, f32) {
    (
        bounds.origin.x.0 / scale,
        bounds.origin.y.0 / scale,
        bounds.size.width.0 / scale,
        bounds.size.height.0 / scale,
    )
}

pub(crate) fn boxed(tree: &mut VirtualTree, parent: Option<NodeId>, w: f64, h: f64) -> NodeId {
    let id = tree.create_node("div").unwrap();
    set_style(tree, id, "width", w).unwrap();
    set_style(tree, id, "height", h).unwrap();
    if let Some(parent) = parent {
        tree.append_child(parent, id).unwrap();
    }
    id
}

/// Bounds of a container styled `root_props` (first) and its `children`
/// (at most two), in node order.
pub(crate) fn layout(
    cx: &mut TestAppContext,
    root_props: &[(&str, AttributeValue)],
    children: &[&[(&str, AttributeValue)]],
) -> Vec<gpui::Bounds<Pixels>> {
    let mut tree = VirtualTree::new();
    let root = tree.create_node("div").unwrap();
    for (key, value) in root_props {
        set_style(&mut tree, root, *key, value.clone()).unwrap();
    }
    for props in children {
        let child = tree.create_node("div").unwrap();
        for (key, value) in *props {
            set_style(&mut tree, child, *key, value.clone()).unwrap();
        }
        tree.append_child(root, child).unwrap();
    }
    let probe = Probe {
        tracks: false,
        ..probe()
    };
    let cx = cx.add_empty_window();
    cx.draw(point(px(0.), px(0.)), size(px(800.), px(600.)), |_, _| {
        render_tree(&tree, &StyleCache::new(), root, &probe, probe.mode, None).unwrap()
    });
    ["node-0", "node-1", "node-2"][..=children.len()]
        .iter()
        .map(|name| cx.debug_bounds(name).unwrap())
        .collect()
}

pub(crate) fn mounted(
    cx: &mut TestAppContext,
    tree: VirtualTree,
) -> (Probe, gpui::AnyWindowHandle) {
    let probe = probe_of(tree);
    let view = probe.clone();
    let window = cx.add_window(|_, _| ProbeView(view));
    (probe, window.into())
}

pub(crate) fn frame(cx: &mut TestAppContext, window: gpui::AnyWindowHandle) {
    cx.update_window(window, |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
}

pub(crate) fn draw(cx: &mut gpui::VisualTestContext, tree: &VirtualTree, probe: &Probe) {
    cx.draw(point(px(0.), px(0.)), size(px(800.), px(600.)), |_, _| {
        render_tree(tree, &StyleCache::new(), 0, probe, probe.mode, None).unwrap()
    });
}

pub(crate) fn rect(x: f32, y: f32, w: f32, h: f32) -> gpui::Bounds<Pixels> {
    gpui::Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
}

pub(crate) fn style_of(props: &[(&str, AttributeValue)]) -> StyleSpec {
    let mut tree = VirtualTree::new();
    let id = tree.create_node("div").unwrap();
    for (key, value) in props {
        set_style(&mut tree, id, *key, value.clone()).unwrap();
    }
    build_spec(&tree, &StyleCache::new(), id).unwrap().style
}

pub(crate) fn at((x, y): (f32, f32)) -> Point<Pixels> {
    point(px(x), px(y))
}

pub(crate) fn report(event: &str, target: NodeId) -> (String, NodeId) {
    (event.to_owned(), target)
}

pub(crate) const LEAF: (f32, f32) = (10., 10.);

/// The node of the `textarea` that [`textarea_tree`] builds.
pub(crate) const TEXTAREA: NodeId = 1;

/// A tree of an 800x600 root (node 0) that holds one `textarea` (node 1) at text size 10, with 6 px
/// per char and 16 px rows, styled `props`. The root lets the `textarea` take its own size.
pub(crate) fn textarea_tree(props: &[(&str, AttributeValue)]) -> VirtualTree {
    textarea_tree_under(true, props)
}

/// [`textarea_tree`] with a root that lays its child out as a flex column when `flex`, and as a
/// block otherwise.
pub(crate) fn textarea_tree_under(flex: bool, props: &[(&str, AttributeValue)]) -> VirtualTree {
    let mut tree = VirtualTree::new();
    let root = boxed(&mut tree, None, 800., 600.);
    if flex {
        for (key, value) in [
            ("display", "flex"),
            ("flex_direction", "column"),
            ("align_items", "flex-start"),
        ] {
            set_style(&mut tree, root, key, value).unwrap();
        }
    }
    let id = tree.create_node("textarea").unwrap();
    tree.append_child(root, id).unwrap();
    set_style(&mut tree, id, "text_size", 10.0).unwrap();
    for (key, value) in props {
        set_style(&mut tree, id, *key, value.clone()).unwrap();
    }
    tree
}

/// The state of a multi-line control holding `value` with `anchor` to `focus` selected.
pub(crate) fn lines_state(value: &str, anchor: usize, focus: usize) -> TextControlState {
    TextControlState::with_text_in(LineBreaks::Keep, false, value, anchor, focus, &[])
}

/// A line of `len` bytes shaped with one 6 px glyph for each of `indices`, in stream order.
pub(crate) fn shaped(indices: &[usize], len: usize) -> gpui::LineLayout {
    let glyphs = indices
        .iter()
        .enumerate()
        .map(|(n, &index)| gpui::ShapedGlyph {
            id: gpui::GlyphId(0),
            position: point(px(6. * crate::input::count(n)), px(0.)),
            index,
            is_emoji: false,
        })
        .collect();
    gpui::LineLayout {
        width: px(6. * crate::input::count(indices.len())),
        runs: vec![gpui::ShapedRun {
            font_id: gpui::FontId(0),
            glyphs,
        }],
        len,
        ..Default::default()
    }
}

/// A probe over `tree` whose `TEXTAREA` holds `state`.
pub(crate) fn probe_holding(tree: VirtualTree, state: TextControlState) -> Probe {
    let probe = probe_of(tree);
    probe.text_controls.borrow_mut().insert(TEXTAREA, state);
    probe
}

/// One painted outline band, in window pixels. The four strips that `gpui` cuts a band into
/// count as one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Band {
    /// `(x, y, width, height)` of the outer edge.
    pub(crate) bounds: (f32, f32, f32, f32),
    pub(crate) width: f32,
    pub(crate) radius: f32,
    pub(crate) dashed: bool,
    pub(crate) color: Hsla,
}

/// The scale factor of the test window, which the quads carry.
pub(crate) fn scale_of(scene: &mut BarScene) -> f32 {
    scene.cx.update(|window, _| window.scale_factor())
}

/// Whether `quad` is a strip of a square solid band, which `gpui` paints filled with the
/// border color and masked to the strip.
pub(crate) fn is_plain_strip(quad: &Quad) -> bool {
    quad.border_widths.top.0 == 0.0 && quad.background.as_solid() == Some(quad.border_color)
}

pub(crate) fn band_of(quad: &Quad, scale: f32) -> Band {
    let bounds = quad.bounds;
    let mask = quad.content_mask.bounds.size;
    let width = if is_plain_strip(quad) {
        mask.width.min(mask.height).0
    } else {
        quad.border_widths.top.0
    };
    Band {
        bounds: (
            bounds.origin.x.0 / scale,
            bounds.origin.y.0 / scale,
            bounds.size.width.0 / scale,
            bounds.size.height.0 / scale,
        ),
        width: width / scale,
        radius: quad.corner_radii.top_left.0 / scale,
        dashed: quad.border_style == BorderStyle::Dashed,
        color: quad.border_color,
    }
}

/// The band strips with their place in the paint sequence.
pub(crate) fn indexed_band_quads(scene: &mut BarScene) -> Vec<(usize, Quad)> {
    let quads = scene.cx.update(|window, _| window.painted_quads());
    quads
        .into_iter()
        .enumerate()
        .filter(|(_, quad)| {
            (quad.background.is_transparent() && quad.border_widths.top.0 > 0.0)
                || is_plain_strip(quad)
        })
        .collect()
}

pub(crate) fn band_quads(scene: &mut BarScene) -> Vec<Quad> {
    indexed_band_quads(scene)
        .into_iter()
        .map(|(_, quad)| quad)
        .collect()
}

pub(crate) fn bands(scene: &mut BarScene) -> Vec<Band> {
    let scale = scale_of(scene);
    let mut bands: Vec<Band> = band_quads(scene)
        .iter()
        .map(|quad| band_of(quad, scale))
        .collect();
    bands.dedup();
    bands
}

pub(crate) fn scene_of(cx: &mut TestAppContext, tree: VirtualTree) -> BarScene {
    BarScene::new(cx, Scrollbars::Overlay, tree)
}

/// A 200x200 root with padding 20 (node 0) that holds a 50x50 child styled `props` (node 1),
/// at (20, 20).
pub(crate) fn tree_of(props: &[(&str, &str)]) -> VirtualTree {
    let mut tree = VirtualTree::new();
    let root = boxed(&mut tree, None, 200., 200.);
    set_style(&mut tree, root, "padding", 20.0).unwrap();
    let child = boxed(&mut tree, Some(root), 50., 50.);
    for (key, value) in props {
        set_style(&mut tree, child, *key, *value).unwrap();
    }
    tree
}

/// A root styled `root` that holds a `select` styled `props` with one option per label.
/// The `select` is node 1 and its option `i` is node `2 + i`.
pub(crate) fn select_page(
    root: &[(&str, &str)],
    props: &[(&str, &str)],
    labels: &[&str],
) -> VirtualTree {
    let mut tree = VirtualTree::new();
    let top = boxed(&mut tree, None, 400., 400.);
    for (key, value) in root {
        set_style(&mut tree, top, *key, *value).unwrap();
    }
    let select = tree.create_node("select").unwrap();
    tree.append_child(top, select).unwrap();
    for (key, value) in props {
        set_style(&mut tree, select, *key, *value).unwrap();
    }
    for label in labels {
        let option = tree.create_node("option").unwrap();
        tree.set_attribute(option, "label", *label).unwrap();
        tree.append_child(select, option).unwrap();
    }
    tree
}

pub(crate) fn open_popup(tree: &mut VirtualTree, highlighted: Option<NodeId>) {
    tree.set_popup(Some(inca_node::tree::SelectPopup {
        select: 1,
        highlighted,
        pending: None,
    }));
}

pub(crate) fn drawn(scene: &mut BarScene, selector: &'static str) -> Option<Bounds<Pixels>> {
    scene.cx.debug_bounds(selector)
}

pub(crate) fn select_box(scene: &BarScene) -> Bounds<Pixels> {
    scene.probe.layouts.borrow()[&1].bounds
}

pub(crate) const LABELS: [&str; 2] = ["a", "a much longer label"];
