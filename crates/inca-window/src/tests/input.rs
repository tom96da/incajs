// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The test scene of the input dispatch: an `input` and a `button` in an active window, and the
//! helpers that log and compare the events they receive.

#![allow(clippy::unwrap_used)]

use crate::test_support::{TestRoot, append, body_of, cells, create};
use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Keystroke, Modifiers, MouseButton, MouseDownEvent, Pixels, PlatformInput,
    Point, TestAppContext, VisualTestContext, WindowHandle,
};
use inca_document::TextControlState;
use inca_document::View as _;
use inca_document::{EventPayload, EventTargetId, MousePayload, flags_of};
use inca_gpui::{EventSink, InputRequest};
use inca_jsfence::ScopedCell;
use inca_node::{AttributeValue, NodeId};
use serde_json::{Value, json};

use crate::tests::{FakeScript, Walked, at, fake_dispatcher_on};
use crate::{Cells, EventDispatcher};

type Rule = Box<dyn Fn(&Walked) -> bool>;
/// The rules a walk runs.
// A scope takes no closure that is not `Send`.
#[allow(clippy::disallowed_types)]
type Rules = Rc<std::cell::RefCell<Vec<Rule>>>;

/// A walk the fake script took and the value of the input when it did.
struct Logged {
    walked: Walked,
    value: String,
}

/// An `input` holding a value (100 px wide, 6 px per char, from x 0) and a `button`, under a `div`
/// in an active window. [`input_scene`] runs the dispatch on a fake script.
pub(crate) struct InputScene {
    pub(crate) window: WindowHandle<TestRoot>,
    pub(crate) dispatcher: EventDispatcher,
    pub(crate) fake: Rc<FakeScript>,
    pub(crate) cells: Rc<Cells>,
    pub(crate) parent: NodeId,
    pub(crate) input: NodeId,
    pub(crate) button: NodeId,
    logged: Rc<ScopedCell<Vec<Logged>>>,
    recorded: ScopedCell<Option<(NodeId, Vec<String>)>>,
    window_blur: Cell<bool>,
    rules: Rules,
}

/// The nodes of a scene, with `value` in the input.
fn tree(cells: &Cells, tag: &str, value: &str) -> [NodeId; 3] {
    let root = body_of(cells);
    let [parent, input, button] = ["div", tag, "button"].map(|tag| {
        cells.document.with_mut(
            |document, tag: String| document.create_node(&tag).unwrap(),
            tag.to_owned(),
        )
    });
    append(cells, root, parent);
    append(cells, parent, input);
    append(cells, parent, button);
    cells.document.with_mut(
        |document, input| document.set_style_prop(input, "width", 100.0).unwrap(),
        input,
    );
    cells.document.with_mut(
        |document, input| document.set_style_prop(input, "text_size", 10.0).unwrap(),
        input,
    );
    cells.document.with_mut(
        |document, (input, value): (_, String)| document.seed_text_control_value(input, &value),
        (input, value.to_owned()),
    );
    [parent, input, button]
}

/// A scene whose script is a fake.
pub(crate) fn input_scene(cx: &mut TestAppContext, value: &str) -> InputScene {
    scene_of(cx, "input", value)
}

/// A scene like [`input_scene`] whose text control is a `textarea`. The node is still named
/// `input` in the scene.
pub(crate) fn textarea_scene(cx: &mut TestAppContext, value: &str) -> InputScene {
    scene_of(cx, "textarea", value)
}

fn scene_of(cx: &mut TestAppContext, tag: &str, value: &str) -> InputScene {
    let (cells, _wake) = cells();
    let [parent, input, button] = tree(&cells, tag, value);
    let (dispatcher, fake) = fake_dispatcher_on(&cells);
    let logged: Rc<ScopedCell<Vec<Logged>>> = Rc::new(ScopedCell::new(Vec::new()));
    let rules = Rules::default();
    {
        let (cells, logged, rules) = (Rc::clone(&cells), Rc::clone(&logged), Rc::clone(&rules));
        fake.on_walk(move |walked| {
            let value = {
                cells.document.with(
                    |document, input| {
                        document
                            .text_control(input)
                            .map_or_else(String::new, |state| state.value().to_owned())
                    },
                    input,
                )
            };
            let entry = Logged {
                walked: walked.clone(),
                value,
            };
            logged.with_mut(std::vec::Vec::push, entry);
            rules
                .borrow()
                .iter()
                .fold(false, |canceled, rule| rule(walked) | canceled)
        });
    }
    let window = cx.add_window(|_, _| TestRoot {
        cells: Rc::clone(&cells),
        node: parent,
        dispatcher: dispatcher.clone(),
    });
    cx.update_window(window.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
        window.activate_window();
    })
    .unwrap();
    InputScene {
        window,
        dispatcher,
        fake,
        cells,
        parent,
        input,
        button,
        logged,
        recorded: ScopedCell::new(None),
        window_blur: Cell::new(false),
        rules,
    }
}

impl InputScene {
    pub(crate) fn in_window<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&Self, &mut gpui::Window, &mut App) -> R,
    ) -> R {
        cx.update_window(self.window.into(), |_, window, cx| f(self, window, cx))
            .unwrap()
    }

    pub(crate) fn draw(&self, cx: &mut TestAppContext) {
        self.in_window(cx, |_, window, cx| window.draw(cx).clear(cx));
    }

    pub(crate) fn focus(&self, cx: &mut TestAppContext, node: NodeId) {
        self.cells
            .document
            .with_mut(|document, node| document.request_focus(node, false), node);
        self.draw(cx);
        cx.run_until_parked();
    }

    /// Dispatches the space-separated keystrokes and returns whether the last one was handled.
    pub(crate) fn key(&self, cx: &mut TestAppContext, keys: &str) -> bool {
        let mut handled = false;
        for key in keys.split(' ') {
            let keystroke =
                Keystroke::parse_with_os(key, cx.read(|cx| cx.platform_info().os)).unwrap();
            handled = self.in_window(cx, |_, window, cx| window.dispatch_keystroke(keystroke, cx));
        }
        cx.run_until_parked();
        self.draw(cx);
        handled
    }

    /// Sends the release of `key` through the window.
    pub(crate) fn key_up(&self, cx: &mut TestAppContext, key: &'static str) {
        let keystroke = Keystroke::parse(key).unwrap();
        self.in_window(cx, |_, window, cx| {
            window.dispatch_event(
                gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }),
                cx,
            );
        });
        cx.run_until_parked();
    }

    /// Whether the input holds user validity.
    pub(crate) fn user_valid(&self) -> bool {
        user_valid(&self.cells, self.input)
    }

    pub(crate) fn request(&self, cx: &mut TestAppContext, request: InputRequest) {
        self.in_window(cx, |scene, window, cx| {
            scene
                .dispatcher
                .input_request(scene.input, request, window, cx);
        });
    }

    pub(crate) fn deactivate(&self, cx: &mut TestAppContext) {
        self.in_window(cx, |scene, window, cx| {
            scene.dispatcher.window_activated(false, window, cx);
        });
    }

    /// Presses the left button at `to` and deactivates the window before a frame is drawn.
    pub(crate) fn press_and_deactivate(&self, cx: &mut TestAppContext, to: Point<Pixels>) {
        VisualTestContext::from_window(self.window.into(), cx).simulate_mouse_move(
            to,
            None,
            Modifiers::none(),
        );
        self.draw(cx);
        self.in_window(cx, |scene, window, cx| {
            let press = MouseDownEvent {
                position: to,
                click_count: 1,
                ..MouseDownEvent::default()
            };
            window.dispatch_event(PlatformInput::MouseDown(press), cx);
            scene.dispatcher.window_activated(false, window, cx);
        });
        cx.run_until_parked();
    }

    /// Sends the raw pointer `event` to `node`.
    pub(crate) fn pointer(
        &self,
        cx: &mut TestAppContext,
        event: &str,
        node: NodeId,
        mouse: MousePayload,
    ) {
        let payload = EventPayload::Mouse(mouse);
        self.in_window(cx, |scene, window, cx| {
            scene
                .dispatcher
                .pointer_input(event, node, &payload, window, cx);
        });
    }

    pub(crate) fn press(&self, cx: &mut TestAppContext, x: f32, shift: bool) {
        self.pointer(cx, "mousedown", self.input, mouse_of(x, 0, shift));
    }

    pub(crate) fn release(&self, cx: &mut TestAppContext, x: f32) {
        self.pointer(cx, "mouseup", self.input, mouse_of(x, 0, false));
    }

    pub(crate) fn state(&self) -> TextControlState {
        self.cells.document.with(
            |document, input| document.text_control(input).unwrap().clone(),
            self.input,
        )
    }

    /// Selects `anchor` to `focus` in the input.
    pub(crate) fn select(&self, anchor: usize, focus: usize) {
        self.cells.document.with_mut(
            |document, (input, anchor, focus)| {
                document.select_text_control_bytes(input, anchor, focus);
            },
            (self.input, anchor, focus),
        );
    }

    /// Writes `value` into the input, which a write of `value` does for a script.
    pub(crate) fn write_value(&self, value: &str) {
        write_value(&self.cells, self.input, value);
    }

    /// Sets the attribute `name` of the text control to `value` and draws a frame.
    pub(crate) fn set_valued(&self, cx: &mut TestAppContext, name: &str, value: &str) {
        self.cells.document.with_mut(
            |document, (input, name, value): (_, String, String)| {
                document
                    .set_attribute(input, &name, value.as_str())
                    .unwrap();
            },
            (self.input, name.to_owned(), value.to_owned()),
        );
        self.draw(cx);
    }

    /// The vertical scroll offset of the text control, 0 at the top and negative below.
    pub(crate) fn scrolled(&self) -> f32 {
        f32::from(self.cells.window.with(
            |window, input| window.scroll_handle(input).offset().y,
            self.input,
        ))
    }

    /// The node that holds the focus.
    pub(crate) fn focused(&self, cx: &mut TestAppContext) -> Option<NodeId> {
        self.in_window(cx, |scene, window, cx| scene.cells.focused_node(window, cx))
    }

    /// Takes the layout the last frame recorded for the text control.
    pub(crate) fn layout(&self) -> inca_gpui::TextControlLayout {
        self.dispatcher.text_control_layout(self.input)
    }

    pub(crate) fn set_attribute(&self, name: &str) {
        self.cells.document.with_mut(
            |document, (input, name): (_, String)| {
                document.set_attribute(input, &name, true).unwrap();
            },
            (self.input, name.to_owned()),
        );
    }

    /// Moves the input into a `fieldset` with `disabled`.
    pub(crate) fn disable_by_fieldset(&self) {
        let fieldset = create(&self.cells, "fieldset");
        self.cells.document.with_mut(
            |document, fieldset| document.set_attribute(fieldset, "disabled", true).unwrap(),
            fieldset,
        );
        append(&self.cells, self.parent, fieldset);
        append(&self.cells, fieldset, self.input);
    }
}

/// Starts the log and records `events` at `node`.
pub(crate) fn record(s: &InputScene, node: NodeId, events: &[&str]) {
    s.logged.with_mut(|logged, ()| logged.clear(), ());
    let events = events.iter().map(|&event| event.to_owned()).collect();
    s.recorded
        .with_mut(|recorded, new| *recorded = new, Some((node, events)));
}

/// Adds a `["window blur"]` row to the log for each `blur` at the window.
pub(crate) fn record_window_blur(s: &InputScene) {
    s.window_blur.set(true);
}

/// The row of a walk: `[type, inputType, data, isComposing, cancelable, value]`, the fields an
/// event has not read as `null`.
fn row_of(logged: &Logged) -> Value {
    let walked = &logged.walked;
    let (input_type, data, composing, kind) = match &walked.payload {
        EventPayload::Input(input) => (
            Some(input.input_type.as_str()),
            input.data.as_deref(),
            Some(input.is_composing),
            Some(input.input_type),
        ),
        EventPayload::Composition { data } => (None, Some(data.as_str()), None, None),
        EventPayload::Key(key) => (None, None, Some(key.is_composing), None),
        _ => (None, None, None, None),
    };
    let cancelable = flags_of(&walked.name, kind).cancelable;
    row(
        &walked.name,
        input_type,
        data,
        composing,
        cancelable,
        &logged.value,
    )
}

/// Takes the rows logged so far.
pub(crate) fn log(s: &InputScene) -> Vec<Value> {
    let logged = s.logged.with_mut(|logged, ()| std::mem::take(logged), ());
    s.recorded.with(
        |recorded, (logged, window_blur): (Vec<Logged>, bool)| {
            logged
                .iter()
                .filter_map(|entry| {
                    let walked = &entry.walked;
                    if window_blur
                        && walked.target == EventTargetId::Window
                        && walked.name == "blur"
                    {
                        return Some(json!(["window blur"]));
                    }
                    let (node, events) = recorded.as_ref()?;
                    let hit = walked.target == EventTargetId::Node(*node)
                        && events.contains(&walked.name);
                    hit.then(|| row_of(entry))
                })
                .collect()
        },
        (logged, s.window_blur.get()),
    )
}

/// Takes the types of the rows logged so far.
pub(crate) fn types(s: &InputScene) -> Vec<String> {
    log(s)
        .iter()
        .map(|row| row[0].as_str().unwrap().to_owned())
        .collect()
}

/// The `type@target` of every walk the fake script took since the scene was made or [`record`]
/// last ran, whatever its target.
pub(crate) fn walked(s: &InputScene) -> Vec<String> {
    s.logged.with(
        |logged, ()| logged.iter().map(|entry| entry.walked.label()).collect(),
        (),
    )
}

/// Forgets the walks of the fake script so far.
pub(crate) fn forget(s: &InputScene) {
    s.logged.with_mut(|logged, ()| logged.clear(), ());
}

/// The nodes the first `event` walk skipped.
pub(crate) fn cut_of(s: &InputScene, event: &str) -> Vec<NodeId> {
    s.logged.with(
        |logged, event: String| {
            let entry = logged.iter().find(|entry| entry.walked.name == event);
            entry.unwrap().walked.cut.clone()
        },
        event.to_owned(),
    )
}

/// Runs `rule` on each walk of the fake script, which cancels the event when it returns true.
pub(crate) fn on_walk(s: &InputScene, rule: impl Fn(&Walked) -> bool + 'static) {
    s.rules.borrow_mut().push(Box::new(rule));
}

/// Runs `act` on the cells at each `event` walk at `node`, as a listener that calls a native does.
pub(crate) fn act_at(
    s: &InputScene,
    node: NodeId,
    event: &'static str,
    act: impl Fn(&Cells) + 'static,
) {
    let cells = Rc::clone(&s.cells);
    on_walk(s, move |walked| {
        if walked.name == event && walked.target == EventTargetId::Node(node) {
            act(&cells);
        }
        false
    });
}

/// Cancels each `event` at `node`.
pub(crate) fn cancel(s: &InputScene, node: NodeId, event: &str) {
    let event = event.to_owned();
    on_walk(s, move |walked| {
        walked.name == event && walked.target == EventTargetId::Node(node)
    });
}

/// Whether `input` holds user validity, for a listener that has only the cells.
pub(crate) fn user_valid(cells: &Cells, input: NodeId) -> bool {
    cells.document.with(
        |document, input| {
            let control = document.tree().control_state(input);
            control.is_some_and(inca_node::ControlState::has_user_validity)
        },
        input,
    )
}

/// Writes `value` into the text state of `input`, which a write of `value` does for a script.
pub(crate) fn write_value(cells: &Cells, input: NodeId, value: &str) {
    cells.document.with_mut(
        |document, (input, value): (_, String)| {
            document.set_text_control_value(input, &value);
        },
        (input, value.to_owned()),
    );
}

/// A mouse payload of `button` at window x `x` and y 5.
pub(crate) fn mouse_of(x: f32, button: u8, shift: bool) -> MousePayload {
    let modifiers = inca_document::Modifiers::none().set(inca_document::Modifiers::SHIFT, shift);
    MousePayload {
        button,
        ..MousePayload::at(x, 5.0, modifiers)
    }
}

/// A mouse payload of the left button at window `(x, y)`.
pub(crate) fn mouse_at(x: f32, y: f32) -> MousePayload {
    MousePayload::at(x, y, inca_document::Modifiers::none())
}

pub(crate) fn replace(text: &str) -> InputRequest {
    InputRequest::Replace {
        range: None,
        text: text.to_owned(),
    }
}

pub(crate) fn mark(text: &str) -> InputRequest {
    InputRequest::Mark {
        range: None,
        text: text.to_owned(),
        selected: None,
    }
}

/// Sets each of `names` on the input of `s`.
pub(crate) fn set_attributes(s: &InputScene, names: &[&str]) {
    for name in names {
        s.set_attribute(name);
    }
}

pub(crate) fn row(
    kind: &str,
    input_type: Option<&str>,
    data: Option<&str>,
    composing: Option<bool>,
    cancelable: bool,
    value: &str,
) -> Value {
    json!([kind, input_type, data, composing, cancelable, value])
}

/// The `keydown` row of a key typed at an input holding `value`.
pub(crate) fn keydown(composing: bool, value: &str) -> Value {
    row("keydown", None, None, Some(composing), true, value)
}

pub(crate) fn cancel_beforeinput(s: &InputScene) {
    cancel(s, s.input, "beforeinput");
}

/// The rows of an `Enter` at an input holding "x": `beforeinput` for a line break, then
/// `change`.
pub(crate) fn line_break_rows() -> Vec<Value> {
    vec![
        row(
            "beforeinput",
            Some("insertLineBreak"),
            None,
            Some(false),
            true,
            "x",
        ),
        row("change", None, None, None, false, "x"),
    ]
}

/// The text and selection of the input as `(value, selection, reversed)`.
pub(crate) fn edited(s: &InputScene) -> (String, std::ops::Range<usize>, bool) {
    let state = s.state();
    (
        state.value().to_owned(),
        state.selection(),
        state.reversed(),
    )
}

/// Limits the input of `s` to `max` UTF-16 units.
pub(crate) fn set_maxlength(s: &InputScene, max: &str) {
    s.cells.document.with_mut(
        |document, (input, max): (_, String)| {
            document
                .set_attribute(input, "maxlength", max.as_str())
                .unwrap();
        },
        (s.input, max.to_owned()),
    );
}

/// A range 200 px wide in the input scene.
pub(crate) fn range_scene(cx: &mut TestAppContext, attributes: &[(&str, &str)]) -> InputScene {
    let s = input_scene(cx, "");
    s.set_valued(cx, "type", "range");
    for (name, value) in attributes {
        s.set_valued(cx, name, value);
    }
    set_style(&s.cells, s.input, "width", 200.0);
    set_style(&s.cells, s.button, "width", 20.0);
    set_style(&s.cells, s.button, "height", 20.0);
    s.draw(cx);
    s
}

pub(crate) fn set_style(
    cells: &Cells,
    node: NodeId,
    name: &'static str,
    value: impl Into<AttributeValue>,
) {
    cells.document.with_mut(
        |document, (node, name, value)| document.set_style_prop(node, name, value).unwrap(),
        (node, name, value.into()),
    );
}

/// The window point `offset` px right of the left edge of `node`, on its middle line.
pub(crate) fn point_at(s: &InputScene, node: NodeId, offset: f32) -> Point<Pixels> {
    let area = s
        .cells
        .window
        .with(crate::WindowState::node_box, node)
        .unwrap();
    at(area.rect.x + offset, area.rect.y + area.rect.height / 2.0)
}

/// The point `offset` px right of the left edge of the input.
pub(crate) fn over(s: &InputScene, offset: f32) -> Point<Pixels> {
    point_at(s, s.input, offset)
}

pub(crate) fn settle(s: &InputScene, cx: &mut TestAppContext) {
    cx.run_until_parked();
    s.draw(cx);
    cx.run_until_parked();
}

pub(crate) fn down(
    s: &InputScene,
    cx: &mut TestAppContext,
    to: Point<Pixels>,
    button: MouseButton,
) {
    let mut visual = VisualTestContext::from_window(s.window.into(), cx);
    visual.simulate_mouse_move(to, None, Modifiers::none());
    visual.simulate_mouse_down(to, button, Modifiers::none());
    settle(s, cx);
}

pub(crate) fn drag(s: &InputScene, cx: &mut TestAppContext, to: Point<Pixels>) {
    let mut visual = VisualTestContext::from_window(s.window.into(), cx);
    visual.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    settle(s, cx);
}

pub(crate) fn up(s: &InputScene, cx: &mut TestAppContext, to: Point<Pixels>) {
    let mut visual = VisualTestContext::from_window(s.window.into(), cx);
    visual.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    settle(s, cx);
}

pub(crate) fn value(s: &InputScene) -> String {
    s.cells
        .document
        .with(inca_document::DocumentState::text_control_value, s.input)
}

/// The walks named in `names` since the last [`record`], as `type@target`.
pub(crate) fn seen(s: &InputScene, names: &[&str]) -> Vec<String> {
    walked(s)
        .into_iter()
        .filter(|label| names.contains(&label.split('@').next().unwrap()))
        .collect()
}

pub(crate) fn labels(node: NodeId, names: &[&str]) -> Vec<String> {
    names.iter().map(|name| format!("{name}@{node}")).collect()
}
