// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scene the tests of the popup of a `select` run on, driven by the platform's input.

use std::rc::Rc;

use gpui::{
    Bounds, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext,
};
use inca_document::EventTargetId;
use inca_node::NodeId;
use inca_node::form::selected_options;

use super::fake_script::{FakeScript, Walked, fake_dispatcher};
use super::keys::{send_key, send_key_down};
use crate::test_support::{append, at, body_of, create, mount_active};
use crate::{Cells, EventDispatcher};

/// The events a press, a choice, a focus move and a hover fire.
const EVENTS: &[&str] = &[
    "pointerdown",
    "mousedown",
    "focus",
    "blur",
    "pointerup",
    "mouseup",
    "click",
    "auxclick",
    "contextmenu",
    "input",
    "change",
    "keydown",
    "keypress",
    "keyup",
    "wheel",
    "pointermove",
    "mousemove",
    "pointerover",
    "pointerenter",
    "pointerout",
    "pointerleave",
    "mouseover",
    "mouseenter",
    "mouseout",
    "mouseleave",
];

/// A `select` of 100px by 20px with options under `body`, and a `div` below it that spans the
/// window.
pub(crate) struct SelectScene {
    pub(crate) dispatcher: EventDispatcher,
    pub(crate) cells: Rc<Cells>,
    pub(crate) fake: Rc<FakeScript>,
    pub(crate) cx: VisualTestContext,
    pub(crate) select: NodeId,
    pub(crate) other: NodeId,
    pub(crate) options: Vec<NodeId>,
}

pub(crate) fn select_scene(cx: &mut TestAppContext, count: usize) -> SelectScene {
    let (dispatcher, cells, fake) = fake_dispatcher();
    let body = body_of(&cells);
    let element = |tag: &str, style: &str, parent: NodeId| {
        let node = create(&cells, tag);
        cells.document.with_mut(
            |document, (node, style): (NodeId, String)| {
                document
                    .set_attribute(node, "style", style.as_str())
                    .unwrap();
            },
            (node, style.to_owned()),
        );
        append(&cells, parent, node);
        node
    };
    let select = element("select", "width: 100px; height: 20px", body);
    let other = element("div", "height: 200px", body);
    let options = (0..count)
        .map(|_| element("option", "", select))
        .collect::<Vec<_>>();
    let window = mount_active(cx, &dispatcher, body);
    let mut s = SelectScene {
        dispatcher,
        cells,
        fake,
        cx: VisualTestContext::from_window(window.into(), cx),
        select,
        other,
        options,
    };
    s.draw();
    s.fake.take();
    s
}

/// A scene of a closed, focused `select` with options labeled `labels`, the one at `from`
/// selected.
pub(crate) fn closed_at(
    cx: &mut TestAppContext,
    labels: &[&'static str],
    from: usize,
) -> SelectScene {
    let mut s = select_scene(cx, labels.len());
    for (option, label) in s.options.clone().into_iter().zip(labels) {
        s.set_attribute(option, "label", label);
    }
    s.cells.document.with_mut(
        |document, (select, from)| {
            document.set_selected_index(select, Some(from));
            document.request_focus(select, false);
        },
        (s.select, from),
    );
    s.draw();
    s.fake.take();
    s
}

impl SelectScene {
    /// Draws a frame and runs what it queued.
    pub(crate) fn draw(&mut self) {
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
        self.cx.run_until_parked();
    }

    /// A point inside the `select`.
    pub(crate) fn on_select() -> Point<Pixels> {
        at(10.0, 10.0)
    }

    /// A point on the `div`, clear of the popup.
    pub(crate) fn outside() -> Point<Pixels> {
        at(300.0, 100.0)
    }

    /// The box of the open popup.
    pub(crate) fn popup_bounds(&mut self) -> Bounds<Pixels> {
        let selector = format!("popup-{}", self.select).leak();
        self.cx.debug_bounds(selector).unwrap()
    }

    /// The center of the popup row of the option at `index`.
    pub(crate) fn row(&mut self, index: usize) -> Point<Pixels> {
        let selector = format!("popup-row-{}", self.options[index]).leak();
        self.cx.debug_bounds(selector).unwrap().center()
    }

    pub(crate) fn down(&mut self, position: Point<Pixels>, button: MouseButton) {
        self.cx
            .simulate_mouse_down(position, button, Modifiers::none());
        self.draw();
    }

    pub(crate) fn up(&mut self, position: Point<Pixels>, button: MouseButton) {
        self.cx
            .simulate_mouse_up(position, button, Modifiers::none());
        self.draw();
    }

    pub(crate) fn move_to(&mut self, position: Point<Pixels>) {
        self.cx
            .simulate_mouse_move(position, None, Modifiers::none());
        self.draw();
    }

    pub(crate) fn wheel(&mut self, position: Point<Pixels>) {
        self.wheel_by(position, -1.0);
    }

    /// Turns the wheel by `lines` lines on the vertical axis.
    pub(crate) fn wheel_by(&mut self, position: Point<Pixels>, lines: f32) {
        self.cx.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Lines(gpui::point(0.0, lines)),
            ..ScrollEvent::default()
        });
        self.draw();
    }

    /// Presses `key`, or releases it when `up` is true.
    pub(crate) fn send(&mut self, key: &str, up: bool) {
        let dispatcher = self.dispatcher.clone();
        self.cx
            .update(|window, cx| send_key(&dispatcher, key, up, window, cx));
        self.draw();
    }

    /// Sends a later `keydown` of a held `key`, with the repeat flag set to `repeat`.
    pub(crate) fn hold(&mut self, key: &str, repeat: bool) {
        let dispatcher = self.dispatcher.clone();
        self.cx
            .update(|window, cx| send_key_down(&dispatcher, key, repeat, window, cx));
        self.draw();
    }

    /// Opens the popup with a click on the `select`, and forgets its events.
    pub(crate) fn open(&mut self) {
        self.down(Self::on_select(), MouseButton::Left);
        self.up(Self::on_select(), MouseButton::Left);
        self.fake.take();
    }

    /// Presses and releases `key`.
    pub(crate) fn key(&mut self, key: &str) {
        for up in [false, true] {
            let dispatcher = self.dispatcher.clone();
            self.cx
                .update(|window, cx| send_key(&dispatcher, key, up, window, cx));
        }
        self.draw();
    }

    /// The events at the `select` and the `div` since the last call.
    pub(crate) fn walks(&self) -> Vec<Walked> {
        self.fake
            .take()
            .into_iter()
            .filter(|walked| {
                EVENTS.contains(&walked.name.as_str())
                    && [self.select, self.other]
                        .map(EventTargetId::Node)
                        .contains(&walked.target)
            })
            .collect()
    }

    /// [`Self::walks`] as `type@target`.
    pub(crate) fn events(&self) -> Vec<String> {
        self.walks().iter().map(Walked::label).collect()
    }

    /// The names of [`Self::walks`] that are one of `names`.
    pub(crate) fn only(&self, names: &[&str]) -> Vec<String> {
        let mut walked = self.names();
        walked.retain(|name| names.contains(&name.as_str()));
        walked
    }

    /// The names of [`Self::walks`].
    pub(crate) fn names(&self) -> Vec<String> {
        self.walks().into_iter().map(|walked| walked.name).collect()
    }

    pub(crate) fn is_open(&self) -> bool {
        self.dispatcher.popup().is_some()
    }

    /// The positions of the selected options.
    pub(crate) fn selected(&self) -> Vec<usize> {
        let chosen = self.cells.document.with(
            |document, select| selected_options(document.tree(), select),
            self.select,
        );
        chosen
            .iter()
            .filter_map(|id| self.options.iter().position(|option| option == id))
            .collect()
    }

    /// The position of the highlighted option.
    pub(crate) fn highlighted(&self) -> Option<usize> {
        let highlighted = self.dispatcher.popup()?.highlighted?;
        self.options
            .iter()
            .position(|&option| option == highlighted)
    }

    pub(crate) fn set_attribute(&mut self, node: NodeId, name: &'static str, value: &'static str) {
        self.cells.document.with_mut(
            |document, (node, name, value)| document.set_attribute(node, name, value).unwrap(),
            (node, name, value),
        );
        self.draw();
    }

    /// Puts a new `tag` before the option at `at`, holding the `held` options from there on.
    pub(crate) fn insert_before_option(&mut self, tag: &str, at: usize, held: usize) {
        let node = create(&self.cells, tag);
        append(&self.cells, self.select, node);
        for (index, option) in self.options.clone().into_iter().enumerate().skip(at) {
            let parent = if index < at + held { node } else { self.select };
            append(&self.cells, parent, option);
        }
        self.draw();
    }
}
