// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes the scroll tests run on and the builders of their scroll containers.

#![allow(clippy::unwrap_used, dead_code, unused_imports)]

pub use std::rc::Rc;

pub use super::rig::{self as wiring, Rig, Wired};
pub use gpui::{
    Bounds, Context, Pixels, Point, Render, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, Window, point, prelude::*, px,
};
pub use inca_gpui::{EventSink, NodeLayout, Scrollbars};
pub use inca_jsenv::{Engine, EngineError};
pub use inca_node::NodeId;
pub use inca_window::test_support::render;

pub use inca_style::set_style;

pub struct Root {
    host: Rig,
    dispatcher: inca_window::EventDispatcher,
    /// The mode the scrollbars are rendered in.
    mode: Scrollbars,
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.dispatcher.begin_frame(window, cx);
        let top = self
            .host
            .document
            .with(|host, ()| host.tree().document_element().unwrap(), ());
        let element = render(&self.host.document, top, &self.dispatcher, self.mode);
        // The walk records only the children of the top element, which is 100x100.
        let bounds = Bounds::new(Point::default(), gpui::size(px(100.), px(100.)));
        let (border, scroll) = (px(0.), Point::default());
        let layout = NodeLayout {
            bounds,
            border,
            scroll,
            gutter: gpui::Size::default(),
        };
        self.dispatcher.record_layout(top, layout);
        element
    }
}

pub struct Scene {
    pub host: Rig,
    pub engine: Rc<Engine>,
    pub dispatcher: Wired,
    pub cx: VisualTestContext,
    pub reported: wiring::Reported,
}

impl Scene {
    /// Renders the top element of `host` after running `js`, which registers listeners.
    pub fn new(cx: &mut TestAppContext, host: Rig, js: &str) -> Self {
        Self::with_bindings(cx, host, js, "")
    }

    /// Like [`Self::new`], with the scrollbars rendered in `mode`.
    pub fn in_mode(cx: &mut TestAppContext, host: Rig, js: &str, mode: Scrollbars) -> Self {
        Self::build(cx, host, js, "", mode)
    }

    /// Like [`Self::new`], with `before_draw` run before the first draw.
    pub fn with_bindings(cx: &mut TestAppContext, host: Rig, js: &str, before_draw: &str) -> Self {
        Self::build(cx, host, js, before_draw, Scrollbars::Overlay)
    }

    fn build(
        cx: &mut TestAppContext,
        host: Rig,
        js: &str,
        before_draw: &str,
        mode: Scrollbars,
    ) -> Self {
        let engine = wiring::engine_for(&host);
        engine.eval::<()>("globalThis.ran = [];").unwrap();
        engine.eval::<()>(js).unwrap();
        engine.eval::<()>(before_draw).unwrap();
        let (report, reported) = wiring::capture_reporter();
        let dispatcher = host.dispatcher(&engine, report);
        // The drawn `html` fills the window, so the window is the 100x100 viewport.
        let window = cx.open_window(gpui::size(px(100.), px(100.)), |_, _| Root {
            host: host.clone(),
            dispatcher: dispatcher.dispatcher().clone(),
            mode,
        });
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
        Self {
            host,
            engine,
            dispatcher,
            cx: VisualTestContext::from_window(window.into(), cx),
            reported,
        }
    }

    /// One wheel event over the top-left corner; a negative `y` scrolls down.
    pub fn wheel(&mut self, y: f32) {
        self.wheel_at(10., y);
    }

    /// Like [`Self::wheel`], with the pointer `pointer_y` from the top.
    fn wheel_at(&mut self, pointer_y: f32, y: f32) {
        self.wheel_delta(pointer_y, ScrollDelta::Pixels(point(px(0.), px(y))));
    }

    /// One wheel event with `delta`, then a draw so offsets are clamped.
    pub fn wheel_delta(&mut self, pointer_y: f32, delta: ScrollDelta) {
        self.cx.simulate_event(ScrollEvent {
            position: point(px(10.), px(pointer_y)),
            delta,
            ..Default::default()
        });
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// Runs `code` in the app's JS context.
    pub fn js(&self, code: &str) {
        self.engine.eval::<()>(code).unwrap();
    }

    pub fn offset(&self, node: NodeId) -> Point<Pixels> {
        self.dispatcher.scroll_handle(node).unwrap().offset()
    }

    pub fn draw(&mut self) {
        self.cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    /// Draws one frame without a refresh.
    pub fn frame(&mut self) {
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    pub fn ran(&self) -> String {
        self.engine.eval("JSON.stringify(ran)").unwrap()
    }
}

/// JS registering `f`, a function source, as a listener of `event` on `node`.
pub fn listen(node: NodeId, event: &str, f: &str, capture: bool, passive: bool) -> String {
    format!("__inca_test_listen__({node}, '{event}', {f}, {capture}, {passive});\n")
}

/// JS registering `f` as a `wheel` listener of `node`.
pub fn on_wheel(node: NodeId, f: &str) -> String {
    listen(node, "wheel", f, false, false)
}

/// The document element of `host`, the top element a [`Scene`] draws.
pub fn top(host: &Rig) -> NodeId {
    inca_window::test_support::html_of(&host.cells)
}

/// Adds a div 100 wide and `height` high under `parent`, or under `body` when there is none.
pub fn add_div(host: &mut Rig, parent: Option<NodeId>, height: f64, scrolls: bool) -> NodeId {
    let parent = parent.unwrap_or_else(|| wiring::body_of(&host.cells));
    let node = wiring::create(&host.cells, "div");
    host.document.with_mut(
        |document, (node, height, scrolls)| {
            document.set_style_prop(node, "width", 100.0).unwrap();
            document.set_style_prop(node, "height", height).unwrap();
            if scrolls {
                document
                    .set_style_prop(node, "overflow_y", "scroll")
                    .unwrap();
            }
        },
        (node, height, scrolls),
    );
    wiring::append(&host.cells, parent, node);
    node
}

/// Sets the style prop `key` of `html`, the top element.
pub fn style_html(host: &Rig, key: &str, value: &str) {
    let html = top(host);
    set_prop(host, html, key, value);
}

/// Sets the style prop `key` of `node`.
pub fn set_prop(host: &Rig, node: NodeId, key: &str, value: &str) {
    host.document.with_mut(
        |document, (node, key, value): (NodeId, String, String)| {
            document.set_style_prop(node, &key, value.as_str()).unwrap();
        },
        (node, key.to_owned(), value.to_owned()),
    );
}

/// `html` styled with `styles` over a `body` that holds a div of each height of `children`.
/// Returns the rig with `html`.
pub fn page(styles: &[(&str, &str)], children: &[f64]) -> (Rig, NodeId) {
    let mut host = Rig::default();
    for (key, value) in styles {
        style_html(&host, key, value);
    }
    for &height in children {
        add_div(&mut host, None, height, false);
    }
    let html = top(&host);
    (host, html)
}

/// A container under `body` scrolls 100px over a 300px child. Returns the rig with
/// `[container, child]`.
pub fn one_container() -> (Rig, [NodeId; 2]) {
    let mut host = Rig::default();
    let container = add_div(&mut host, None, 100.0, true);
    let child = add_div(&mut host, Some(container), 300.0, false);
    (host, [container, child])
}

/// A container under `body` scrolls 200px over an inner container, which scrolls 200px over a
/// 300px child, and a filler takes the rest of the outer container. Returns the rig with
/// `[outer, inner, child, filler]`.
pub fn nested_containers() -> (Rig, [NodeId; 4]) {
    let mut host = Rig::default();
    let outer = add_div(&mut host, None, 100.0, true);
    let inner = add_div(&mut host, Some(outer), 100.0, true);
    let child = add_div(&mut host, Some(inner), 300.0, false);
    let filler = add_div(&mut host, Some(outer), 200.0, false);
    (host, [outer, inner, child, filler])
}

/// A container under `body` at 100x100 with `styles` over a 300x300 child. Returns the rig with
/// the container.
pub fn styled_container(styles: &[(&str, &str)]) -> (Rig, NodeId) {
    let mut host = Rig::default();
    let container = add_div(&mut host, None, 100.0, false);
    for (key, value) in styles {
        set_prop(&host, container, key, value);
    }
    let child = add_div(&mut host, Some(container), 300.0, false);
    host.document.with_mut(
        |document, child| document.set_style_prop(child, "width", 300.0).unwrap(),
        child,
    );
    (host, container)
}
