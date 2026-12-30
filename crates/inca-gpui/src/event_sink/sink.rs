// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The sink that receives the events a dispatch fires.

use crate::a11y::A11yRequest;
use crate::element::NodeLayout;
use crate::input::{InputRequest, TextControlLayout};
use gpui::{App, MouseUpEvent, Window};
use inca_document::{EventPayload, TextControlState};
use inca_node::tree::NodeId;

/// How a text control scrolls to show its caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reveal {
    /// By the least distance that brings the caret's row inside the visible part of the box.
    Nearest,
    /// To the place where the caret's row is the first visible row.
    Top,
}

/// What [`crate::element`] needs from something that can dispatch a native
/// event.
/// An implementor provides `tracks_pointer`, `fire`, `focus_handle`, `scroll_handle` and
/// `wheel_axes`. A report defaults to doing nothing, and a read to `None` or an empty layout.
pub trait EventSink {
    /// Whether the containers report the pointer. The render path asks once
    /// per frame. With `true`, every container that is neither inert nor invisible becomes a
    /// pointer target, which gives it a hitbox and a hover state.
    fn tracks_pointer(&self) -> bool;

    /// Fires `event` at `start`, with `start` as its target. The event runs a
    /// capture pass over the ancestors of `start`, then a bubble pass that
    /// reaches the ancestors when its kind bubbles. `preventDefault()` calls
    /// from passive listeners are ignored. Returns whether a listener
    /// prevented the default action.
    fn fire(
        &self,
        start: NodeId,
        event: &str,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) -> bool;

    /// The handle to track this node's focus with, if it's focusable.
    fn focus_handle(&self, node_id: NodeId) -> Option<gpui::FocusHandle>;

    /// Tracks this node's scroll offset. A scroll container (`hidden`, `scroll` or `auto` on
    /// either axis) gets one. After the `wheel` listeners ran, the
    /// wheel step goes to the innermost container under the pointer that can
    /// move, and is not applied after `preventDefault()`.
    fn scroll_handle(&self, node_id: NodeId) -> Option<gpui::ScrollHandle>;

    /// The axes along which a wheel step can scroll `node_id` now, read from
    /// the live tree (see [`inca_style::wheel_axes`]). `None` when the node is unknown,
    /// detached, hidden or inert, or invisible and not the document element. A shown container
    /// with neither `scroll` nor `auto` overflow gives `false` on both axes.
    fn wheel_axes(&self, node_id: NodeId) -> Option<inca_style::WheelAxes>;

    /// Forgets every recorded layout. Called before each frame's tree is
    /// built, so only nodes laid out in the new frame have a record.
    fn clear_layout(&self) {}

    /// Records the box `node_id` was laid out in. Called during prepaint for
    /// each displayed child of a container, as the frame is drawn.
    fn record_layout(&self, _node_id: NodeId, _layout: NodeLayout) {}

    /// Reports a pointer move to `position`, in window coordinates. Called
    /// for every pointer move in the window, buttons held included, before
    /// any container reports. `cx` lets the sink schedule work for the end
    /// of the current update.
    fn pointer_moved(&self, _position: gpui::Point<gpui::Pixels>, _cx: &mut App) {}

    /// Reports that the pointer left the window. The next
    /// [`EventSink::pointer_moved`] starts a new measurement.
    fn pointer_left(&self) {}

    /// Reports the window's modifier keys after a change. The sink fires
    /// `keydown` for each modifier pressed and `keyup` for each released, at
    /// the focused node or the root.
    fn modifiers_changed(&self, _modifiers: gpui::Modifiers, _window: &mut Window, _cx: &mut App) {}

    /// Reports that `node_id` became hovered or stopped being hovered, as
    /// `gpui` decides it. The sink fires the pointer and mouse `over`, `out`,
    /// `enter` and `leave` events for the net change once the current update
    /// ends.
    fn hover_changed(&self, _node_id: NodeId, _hovered: bool, _window: &mut Window, _cx: &mut App) {
    }

    /// Reports `node_id` as the deepest container under the pointer for the
    /// pointer move being handled, before the move itself is reported. The
    /// sink fires the hover events for it at once.
    fn pointer_over(&self, _node_id: NodeId, _window: &mut Window, _cx: &mut App) {}

    /// Reports one `mousedown`, `mouseup`, `mousemove` or `wheel` (`event`)
    /// once every container has reported itself. `target` is the deepest
    /// container under the pointer, or the root when none is. The sink
    /// dispatches the event along the path of `target` and runs its default
    /// action. A `mousedown`, `mouseup` or `mousemove` is preceded by the
    /// pointer event of the input. Both go to the node holding a pointer
    /// capture, else to `target`. A `mousedown` focuses the nearest
    /// focusable node on the path and leaves the focus alone when a listener
    /// prevented the default or the `pointerdown` was canceled.
    fn pointer_input(
        &self,
        _event: &str,
        _target: NodeId,
        _payload: &EventPayload,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    /// Reports a mouse button release right after its `mouseup`.
    /// `event.click_count` is the click count of the press of the same
    /// button, and the release's own count when `pressed` is `None`.
    /// `pressed` is the deepest container under the press of the same
    /// button, and `None` when no such press is recorded. `released` is the
    /// deepest container under the release, or the root when none is. The
    /// sink fires `click` for the left button, `auxclick` for the others and
    /// `dblclick` after the second `click`, at the nearest common ancestor of
    /// the two containers. With `pressed` `None`, nothing fires.
    fn pointer_released(
        &self,
        _event: &MouseUpEvent,
        _pressed: Option<NodeId>,
        _released: NodeId,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    /// Reports a key press (`up` false) or release before any other key
    /// listener of the window runs. The sink dispatches `keydown` or `keyup`,
    /// and `keypress` after an uncanceled `keydown` of a key that types a
    /// character, to the focused node, or to the root when none is focused,
    /// then runs the default action unless a listener prevented it. Tab and
    /// Shift+Tab move focus; Control, Alt or Meta cancel the move. On a
    /// focused enabled button or input button, Enter clicks it on press. Space
    /// clicks it, or a checkbox or radio button, on release. Enter at any other
    /// `input` tries to submit its form. It clicks the default button of the form when there is
    /// one, and else submits a form with one blocking field when the type is a text type. The
    /// arrows step through a radio button group.
    /// A pending Space press ends at an Enter click, a Space key down, a Space
    /// key up or when the control loses focus. While a mouse press on the
    /// focused control is held, Space up also clicks it, once. A click, the
    /// mouse release or the control losing focus ends the hold. When a
    /// listener prevented the default, the sink calls `Window::prevent_default`
    /// and `App::stop_propagation`. At a focused `textarea` or an `input` that
    /// takes text the default action edits it, and an edit key counts as
    /// handled.
    fn key_input(
        &self,
        _keystroke: &gpui::Keystroke,
        _up: bool,
        _payload: &EventPayload,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    /// Reports a mouse button press on a scrollbar of the container `node_id`. The sink fires
    /// `pointerdown` and `mousedown` at the container, and `pointermove` for a button that is
    /// not the first held. It focuses nothing and records no press, so no `click` follows.
    fn bar_pressed(
        &self,
        _node_id: NodeId,
        _payload: &EventPayload,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    /// Reports the release of a press that [`EventSink::bar_pressed`] reported. The sink fires
    /// `pointerup` and `mouseup` at the container, and `pointermove` for a button that is not
    /// the last released. It fires no `click`.
    fn bar_released(
        &self,
        _node_id: NodeId,
        _payload: &EventPayload,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    /// Reports that a drag of the thumb of the container `node_id` started (`active`) or ended.
    /// Until it ends, the sink fires no `pointermove`, `mousemove` or hover event, and `:hover`
    /// stays on the container. The end of the drag that holds the freeze fires the boundary
    /// events that the pointer's position now calls for; the end of another container's drag
    /// changes nothing.
    fn bar_drag(&self, _node_id: NodeId, _active: bool, _window: &mut Window, _cx: &mut App) {}

    /// The text state of the text control `node_id`, `None` for any other node.
    fn text_control(&self, _node_id: NodeId) -> Option<TextControlState> {
        None
    }

    /// Where the last frame drew the text of `node_id`; empty before one did.
    fn text_control_layout(&self, _node_id: NodeId) -> TextControlLayout {
        TextControlLayout::default()
    }

    /// Stores where the frame being drawn put the text of `node_id`.
    fn record_text_control(&self, _node_id: NodeId, _layout: TextControlLayout) {}

    /// Carries a call of the platform's text input for the focused `input` or `textarea`
    /// `node_id`: an insertion, a composition, the end of a composition or a
    /// selection. A `disabled` control applies a selection only. A `readonly` one
    /// also reports typed text as `beforeinput` while no composition runs.
    fn input_request(
        &self,
        _node_id: NodeId,
        _request: InputRequest,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    /// Reports that the pointer moved over the row of the enabled `option` in the popup of
    /// `select`.
    fn popup_highlight(
        &self,
        _select: NodeId,
        _option: NodeId,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    /// Reports a release of the primary or the secondary button over the row of the enabled
    /// `option` in the popup of `select`.
    fn popup_choose(&self, _select: NodeId, _option: NodeId, _window: &mut Window, _cx: &mut App) {}

    /// Reports a press of any button over a popup. The press reaches no node.
    fn popup_pressed(&self, _payload: &EventPayload, _window: &mut Window, _cx: &mut App) {}

    /// Reports a release of any button over a popup, before [`Self::popup_choose`]. The release
    /// reaches no node.
    fn popup_released(&self, _payload: &EventPayload, _window: &mut Window, _cx: &mut App) {}

    /// Reports how many rows of the popup of `select` its height shows. Called in prepaint.
    fn popup_rows(&self, _select: NodeId, _shown: usize) {}

    /// Reports an action that assistive technology asked `node_id` to take.
    fn a11y_action(
        &self,
        _node_id: NodeId,
        _request: A11yRequest,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    /// Takes the reveal that `node_id` waits for: how the next frame scrolls the multi-line text
    /// control to its caret. `None` when none is pending.
    fn take_caret_reveal(&self, _node_id: NodeId) -> Option<Reveal> {
        None
    }
}
