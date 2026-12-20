// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The mounted app: its load, the snapshot of its tree, the input of the window, and the settling
//! after each input.

use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyWindowHandle, App, Modifiers, TestAppContext, VisualTestContext, WindowHandle};
use inca_gpui::Scrollbars;
use inca_jsenv::stderr_reporter;
use inca_window::{Cells, EventDispatcher};

use crate::app::{Failure, HostedApp, start};
use crate::config;
use crate::dev;
use crate::snapshot::{Node, drawn_box, snapshot};

/// An app mounted in a test window.
///
/// The window, config, menu and sizing are the ones `run_bundle` sets up.
/// Every input method settles the app before it returns, so a following
/// [`Harness::snapshot`] sees the result.
pub struct Harness {
    pub(crate) cx: VisualTestContext,
    pub(crate) window: WindowHandle<HostedApp>,
    pub(super) cells: Rc<Cells>,
}

impl Harness {
    /// Mounts the bundle `source`, read from `entry_path`, in a window of
    /// `cx` and settles it.
    ///
    /// # Panics
    ///
    /// Panics when the bundle fails to start, for example by throwing, or when
    /// the window cannot open.
    pub fn load(cx: &mut TestAppContext, entry_path: &str, source: &str) -> Self {
        let config = config::read(Path::new(entry_path));
        let window = cx
            .update(|cx| start(cx, entry_path, source, config, stderr_reporter()))
            .unwrap_or_else(|failure| panic!("the bundle failed to start: {failure:?}"));
        let cells = cx
            .update(|cx| window.read_with(cx, |app, _| Rc::clone(&app.session.cells)))
            .expect("the window just opened");
        let mut harness = Self {
            cx: VisualTestContext::from_window(window.into(), cx),
            window,
            cells,
        };
        harness.settle();
        harness
    }

    /// The node tree as it is now, with the boxes of the last drawn frame.
    ///
    /// # Panics
    ///
    /// Panics when the document has no drawn document element.
    #[must_use]
    pub fn snapshot(&self) -> Node {
        self.cells
            .window
            .with_viewing(
                &self.cells.document,
                |window, document, ()| snapshot(document, &mut |id| drawn_box(window, id)),
                (),
            )
            .expect("the document has a drawn document element")
    }

    /// Reports `modifiers` as the modifier keys held now, with caps lock off,
    /// until the next activation or deactivation. [`Modifiers::none`] reports
    /// every key released. No key event is sent apart from the ones the app
    /// derives from the change.
    pub fn set_modifiers(&mut self, modifiers: Modifiers) {
        self.cx.simulate_modifiers_change(modifiers);
        self.settle();
    }

    /// Reports the window active. The app sees the activation: `window`
    /// receives `focus`, and the focused node receives `focus` and `focusin`
    /// again. The held modifier keys are reported released, with no key
    /// event.
    ///
    /// [`Harness::load`] leaves the window inactive.
    ///
    /// # Panics
    ///
    /// Panics when the window is already active.
    pub fn activate_window(&mut self) {
        assert!(!self.is_window_active(), "the window is already active");
        self.cx.update(|window, _| window.activate_window());
        self.settle();
    }

    /// Reports the window inactive. The app sees the deactivation: `window`
    /// receives `blur`. The held modifier keys are reported released, with
    /// no key event.
    ///
    /// # Panics
    ///
    /// Panics when the window is not active.
    pub fn deactivate_window(&mut self) {
        assert!(self.is_window_active(), "the window is not active");
        self.cx.deactivate_window();
        self.settle();
    }

    fn is_window_active(&mut self) -> bool {
        self.cx.update(|window, _| window.is_window_active())
    }

    /// Turns the event loop until no ready task is left, then runs the app's pending JS jobs, the
    /// frame callbacks the app requested and a window draw, as a `waitIdle` request does, so
    /// [`Harness::snapshot`] reads current bounds. A frame callback requested by a frame
    /// callback, and a timer a job sets, run on the next call.
    ///
    /// # Panics
    ///
    /// Panics when no window is open.
    pub fn settle(&mut self) {
        self.cx.run_until_parked();
        let window = self.window;
        let outcome = self.cx.cx.update(|cx| dev::settle(window, cx));
        expect_done(outcome);
    }

    /// Runs `step` as one automation request does, then settles.
    pub(super) fn drive(
        &mut self,
        step: impl FnOnce(
            WindowHandle<HostedApp>,
            AnyWindowHandle,
            &mut App,
            &EventDispatcher,
        ) -> Result<(), Failure>,
    ) {
        let window = self.window;
        let outcome = self.cx.cx.update(|cx| {
            let dispatcher = window
                .update(cx, |app, _, _| app.session.dispatcher.clone())
                .map_err(dev::closed)?;
            step(window, AnyWindowHandle::from(window), cx, &dispatcher)
        });
        expect_done(outcome);
        self.settle();
    }

    /// Runs `step` as [`Harness::drive`] does, after settling as the `type` request does, so the
    /// step reaches the node that pending work focuses.
    pub(super) fn drive_text(
        &mut self,
        step: impl FnOnce(
            WindowHandle<HostedApp>,
            AnyWindowHandle,
            &mut App,
            &EventDispatcher,
        ) -> Result<(), Failure>,
    ) {
        self.drive(|window, any, cx, dispatcher| {
            dev::settle(window, cx)?;
            step(window, any, cx, dispatcher)
        });
    }

    /// Makes every render after this call take `mode` as the platform's scrollbar setting, until
    /// the next call, then settles. The test platform shows classic bars until this is called.
    pub fn scrollbars(&mut self, mode: Scrollbars) {
        self.cx.update(|_, cx| Scrollbars::set_for_tests(cx, mode));
        self.settle();
    }

    /// Moves the fake clock forward by `by`, runs the timers that fall due, then
    /// settles. A repeating timer runs once per call, whatever `by` is.
    pub fn advance_clock(&mut self, by: Duration) {
        self.cx.executor().advance_clock(by);
        self.settle();
    }
}

/// Panics with the message of a failed step.
fn expect_done(outcome: Result<(), Failure>) {
    outcome.unwrap_or_else(|failure| panic!("{failure:?}"));
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]

    use super::*;
    use crate::snapshot::Bounds;
    use crate::tests::{
        REPEATED, TEST_ENTRY_PATH, body_of, eval_f64, eval_string, id_where, load_listening, log,
        node,
    };
    use gpui::{point, px};
    use inca_node::NodeId;

    /// A 100x50 box holding a text leaf.
    const MOUNTED: &str = r"
            const n = __inca_native__;
            const box = n.createNode('div')[0].__node_id;
            n.setStyle(box, 'width', 100);
            n.setStyle(box, 'height', 50);
            n.appendChild(n.bodyElement(n.documentNodeId()), box);
            const label = n.createNode('#text')[0].__node_id;
            n.setCharacterData(label, 'hi');
            n.appendChild(box, label);
        ";

    /// The box a script reads for node `id`.
    fn layout_of(h: &Harness, id: NodeId) -> Bounds {
        let rect: Vec<f32> = serde_json::from_str(&eval_string(
            h,
            &format!("JSON.stringify(__inca_native__.layoutOf({id}))"),
        ))
        .unwrap();
        Bounds {
            x: rect[0],
            y: rect[1],
            width: rect[2],
            height: rect[3],
        }
    }

    #[gpui::test]
    fn load_settles_the_layout_to_the_viewport(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, MOUNTED);

        let width = eval_f64(
            &h,
            r"
                __inca_native__.layoutOf(
                    __inca_native__.linkedNode(__inca_native__.documentNodeId(), 'first', true)
                )[2]
                ",
        );
        let viewport =
            h.cx.update(|window, _| f64::from(f32::from(window.viewport_size().width)));

        assert_eq!(width, viewport);
    }

    #[gpui::test]
    fn load_mounts_the_bundle_and_reports_bounds(cx: &mut TestAppContext) {
        let h = Harness::load(cx, TEST_ENTRY_PATH, MOUNTED);

        let snap = h.snapshot();
        let boxed = snap
            .find(&|n| n.children.iter().any(|c| c.text.is_some()))
            .unwrap();
        let b = boxed.bounds.unwrap();
        assert_eq!((b.width, b.height), (100.0, 50.0));
        assert_eq!(boxed.children[0].text.as_deref(), Some("hi"));
    }

    #[gpui::test]
    fn snapshot_bounds_of_an_element_and_a_text_node_are_their_layout(cx: &mut TestAppContext) {
        let h = Harness::load(cx, TEST_ENTRY_PATH, MOUNTED);

        let snap = h.snapshot();
        let boxed = snap
            .find(&|n| n.children.iter().any(|c| c.text.is_some()))
            .unwrap();
        let text = &boxed.children[0];

        assert_eq!(
            (boxed.bounds, text.bounds),
            (Some(layout_of(&h, boxed.id)), Some(layout_of(&h, text.id)))
        );
    }

    #[gpui::test]
    #[should_panic(expected = "the bundle failed to start")]
    fn load_panics_when_the_bundle_throws(cx: &mut TestAppContext) {
        Harness::load(cx, TEST_ENTRY_PATH, "throw new Error('boom');");
    }

    #[gpui::test]
    #[should_panic(expected = "the document has a drawn document element")]
    fn snapshot_panics_without_a_drawn_document_element(cx: &mut TestAppContext) {
        let h = Harness::load(cx, TEST_ENTRY_PATH, "");
        h.cells.document.with_mut(
            |document, ()| {
                let mut tree = inca_node::VirtualTree::new();
                let [root, style] =
                    ["#document", "style"].map(|tag| tree.create_node(tag).unwrap());
                tree.append_child(root, style).unwrap();
                tree.set_document(root);
                *document = inca_document::DocumentState::from_tree(tree);
            },
            (),
        );
        let _ = h.snapshot();
    }

    #[gpui::test]
    fn the_snapshot_of_a_new_app_is_html_over_body_alone(cx: &mut TestAppContext) {
        let h = Harness::load(cx, TEST_ENTRY_PATH, "");

        let snap = h.snapshot();

        assert_eq!(snap.tag, "html");
        assert_eq!(
            snap.children
                .iter()
                .map(|n| n.tag.as_str())
                .collect::<Vec<_>>(),
            ["body"]
        );
    }

    #[gpui::test]
    fn settle_flushes_a_microtask_mount(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, "");
        let before = body_of(&h.snapshot()).children.len();
        h.window
            .read_with(&h.cx, |app, _| {
                app.session
                    .engine
                    .eval::<()>(
                        r"
                        Promise.resolve().then(() => {
                            const n = __inca_native__;
                            const d = n.createNode('div')[0].__node_id;
                            n.setStyle(d, 'width', 40);
                            n.setStyle(d, 'height', 20);
                            n.appendChild(n.bodyElement(n.documentNodeId()), d);
                        });
                        ",
                    )
                    .unwrap();
            })
            .unwrap();
        assert_eq!(body_of(&h.snapshot()).children.len(), before);

        h.settle();

        let snap = h.snapshot();
        let body = body_of(&snap);
        assert_eq!(body.children.len(), before + 1);
        assert_eq!(body.children[before].bounds.unwrap().width, 40.0);
    }

    const SCROLLER: &str = r"
            const n = __inca_native__;
            const c = n.createNode('div')[0].__node_id;
            n.setStyle(c, 'width', 100);
            n.setStyle(c, 'height', 50);
            n.setStyle(c, 'overflow_y', 'scroll');
            n.setStyle(c, 'overflow_x', 'scroll');
            n.appendChild(n.bodyElement(n.documentNodeId()), c);
            const label = n.createNode('#text')[0].__node_id;
            n.setCharacterData(label, 'hi');
            n.appendChild(c, label);
            const inner = n.createNode('div')[0].__node_id;
            n.setStyle(inner, 'width', 300);
            n.setStyle(inner, 'height', 300);
            n.appendChild(c, inner);
            globalThis.inner = inner;
            globalThis.log = [];
            globalThis.cb = {
                0: (e) => {
                    globalThis.log.push(`${e.deltaX}:${e.deltaY}`);
                },
            };
            listen(c, 'wheel', 0);
        ";

    fn id_y(h: &mut Harness, id: NodeId) -> f32 {
        h.snapshot()
            .find(&|n| n.id == id)
            .unwrap()
            .bounds
            .unwrap()
            .y
    }

    #[gpui::test]
    fn scroll_on_a_text_leaf_scrolls_its_container(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, SCROLLER);
        let leaf = id_where(&mut h, |n| n.text.is_some());
        let inner = node(&h, "inner");
        let before = id_y(&mut h, inner);

        h.scroll(leaf, 0.0, -20.0);

        assert_eq!(id_y(&mut h, inner), before - 20.0);
    }

    #[gpui::test]
    fn scroll_passes_both_deltas_to_the_wheel_event(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, SCROLLER);
        let container = id_where(&mut h, |n| n.children.iter().any(|c| c.text.is_some()));

        h.scroll(container, -25.0, -20.0);

        assert_eq!(log(&h), "25:20");
    }

    #[gpui::test]
    fn click_aims_at_content_scrolled_out_of_its_viewport(cx: &mut TestAppContext) {
        let mut h = Harness::load(
            cx,
            TEST_ENTRY_PATH,
            r"
                const n = __inca_native__;
                const c = n.createNode('div')[0].__node_id;
                n.setStyle(c, 'width', 100);
                n.setStyle(c, 'height', 50);
                n.setStyle(c, 'overflow_y', 'scroll');
                n.appendChild(n.bodyElement(n.documentNodeId()), c);
                const spacer = n.createNode('div')[0].__node_id;
                n.setStyle(spacer, 'width', 100);
                n.setStyle(spacer, 'height', 200);
                n.appendChild(c, spacer);
                const target = n.createNode('div')[0].__node_id;
                n.setStyle(target, 'width', 100);
                n.setStyle(target, 'height', 40);
                n.appendChild(c, target);
                ",
        );
        let container = id_where(&mut h, |n| {
            n.children
                .iter()
                .any(|c| c.bounds.is_some_and(|b| b.height == 40.0))
        });
        let target = id_where(&mut h, |n| n.bounds.is_some_and(|b| b.height == 40.0));
        h.scroll(container, 0.0, -100.0);

        let at = h.center_of(target);

        let view = h
            .snapshot()
            .find(&|n| n.id == container)
            .unwrap()
            .bounds
            .unwrap();
        assert!(f32::from(at.y) > view.y + view.height);
    }

    #[gpui::test]
    fn click_on_a_node_that_was_not_drawn_uses_its_ancestor(cx: &mut TestAppContext) {
        let h = Harness::load(
            cx,
            TEST_ENTRY_PATH,
            r"
                const n = __inca_native__;
                const hidden = n.createNode('div')[0].__node_id;
                n.setStyle(hidden, 'width', 60);
                n.setStyle(hidden, 'height', 30);
                n.setStyle(hidden, 'display', 'none');
                n.appendChild(n.bodyElement(n.documentNodeId()), hidden);
                const inner = n.createNode('div')[0].__node_id;
                n.setStyle(inner, 'width', 10);
                n.setStyle(inner, 'height', 10);
                n.appendChild(hidden, inner);
                ",
        );
        let snap = h.snapshot();
        let body = body_of(&snap);
        let hidden = &body.children[0];
        let inner = hidden.children[0].id;
        assert_eq!(hidden.bounds, None);
        let ancestor = body.bounds.unwrap();

        let at = h.center_of(inner);

        assert_eq!(
            at,
            point(
                px(ancestor.x + ancestor.width / 2.0),
                px(ancestor.y + ancestor.height / 2.0)
            )
        );
    }

    #[gpui::test]
    fn set_modifiers_reports_the_held_modifier_keys(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, REPEATED);

        h.set_modifiers(Modifiers::shift());

        assert_eq!(log(&h), "keydown:Shift:false");
    }

    #[gpui::test]
    fn set_modifiers_none_releases_the_held_keys(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, REPEATED);

        h.set_modifiers(Modifiers::shift());
        h.set_modifiers(Modifiers::none());

        assert_eq!(log(&h), "keydown:Shift:false,keyup:Shift:false");
    }

    /// A `box` with `focus` and `blur` listeners on the window that log their type.
    const WINDOWED: &str = r"
            const n = __inca_native__;
            const box = n.createNode('div')[0].__node_id;
            n.setStyle(box, 'width', 100);
            n.setStyle(box, 'height', 50);
            n.appendChild(n.bodyElement(n.documentNodeId()), box);
            globalThis.log = [];
            globalThis.cb = {
                0: (e) => {
                    globalThis.log.push(e.type);
                },
            };
            listen(n.windowTargetId(), 'focus', 0);
            listen(n.windowTargetId(), 'blur', 0);
        ";

    /// A focused `box` with `focus` and `focusin` listeners that log `type`.
    const FOCUSED: &str = r"
            const n = __inca_native__;
            const box = n.createNode('div')[0].__node_id;
            n.setStyle(box, 'width', 100);
            n.setStyle(box, 'height', 50);
            n.setAttribute(box, 'tabindex', '0');
            n.appendChild(n.bodyElement(n.documentNodeId()), box);
            globalThis.log = [];
            globalThis.cb = {
                0: (e) => {
                    globalThis.log.push(e.type);
                },
            };
            listen(box, 'focus', 0);
            listen(box, 'focusin', 0);
            n.focusNode(box);
        ";

    #[gpui::test]
    fn activate_window_refocuses_the_focused_node(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, FOCUSED);
        assert_eq!(log(&h), "focus,focusin");

        h.activate_window();

        assert_eq!(log(&h), "focus,focusin,focus,focusin");
    }

    #[gpui::test]
    fn activate_window_reports_the_window_active(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, WINDOWED);

        h.activate_window();

        assert_eq!(log(&h), "focus");
    }

    #[gpui::test]
    fn deactivate_window_reports_the_window_inactive(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, WINDOWED);

        h.activate_window();
        h.deactivate_window();

        assert_eq!(log(&h), "focus,blur");
    }

    #[gpui::test]
    #[should_panic(expected = "the window is not active")]
    fn deactivate_window_panics_on_an_inactive_window(cx: &mut TestAppContext) {
        Harness::load(cx, TEST_ENTRY_PATH, "").deactivate_window();
    }

    #[gpui::test]
    #[should_panic(expected = "the window is already active")]
    fn activate_window_panics_on_an_active_window(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, "");
        h.activate_window();
        h.activate_window();
    }

    #[gpui::test]
    fn activate_window_reports_no_modifier_key_held(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, REPEATED);

        h.set_modifiers(Modifiers::shift());
        h.activate_window();
        h.set_modifiers(Modifiers::none());

        assert_eq!(log(&h), "keydown:Shift:false");
    }

    #[gpui::test]
    fn deactivate_window_reports_no_modifier_key_held(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, REPEATED);

        h.activate_window();
        h.set_modifiers(Modifiers::shift());
        h.deactivate_window();
        h.set_modifiers(Modifiers::none());

        assert_eq!(log(&h), "keydown:Shift:false");
    }

    #[gpui::test]
    #[should_panic(expected = "no window is open")]
    fn settle_panics_once_the_window_has_closed(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, "");
        h.cx.update(|window, _| window.remove_window());
        h.settle();
    }

    #[gpui::test]
    fn advance_clock_runs_a_due_timer_before_it_returns(cx: &mut TestAppContext) {
        let mut h = Harness::load(
            cx,
            TEST_ENTRY_PATH,
            r"
            globalThis.ticks = 0;
            setTimeout(() => {
                globalThis.ticks += 1;
            }, 100);
            ",
        );

        h.advance_clock(Duration::from_millis(99));
        assert_eq!(eval_f64(&h, "globalThis.ticks"), 0.0);
        h.advance_clock(Duration::from_millis(1));
        assert_eq!(eval_f64(&h, "globalThis.ticks"), 1.0);
    }

    #[gpui::test]
    fn settle_runs_a_pending_frame_callback_once(cx: &mut TestAppContext) {
        let mut h = Harness::load(
            cx,
            TEST_ENTRY_PATH,
            r"
            globalThis.frames = 0;
            requestAnimationFrame(() => {
                globalThis.frames += 1;
            });
            ",
        );

        h.settle();

        assert_eq!(eval_f64(&h, "globalThis.frames"), 1.0);
    }

    #[gpui::test]
    fn settle_runs_a_zero_timer_that_eval_set_before_it(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, "globalThis.fired = 0;");
        h.window
            .read_with(&h.cx, |app, _| {
                app.session
                    .engine
                    .eval::<()>("setTimeout(() => { globalThis.fired = 1; }, 0);")
                    .unwrap();
            })
            .unwrap();
        assert_eq!(eval_f64(&h, "globalThis.fired"), 0.0);

        h.settle();

        assert_eq!(eval_f64(&h, "globalThis.fired"), 1.0);
    }

    #[gpui::test]
    fn a_zero_timer_a_microtask_set_fires_at_the_second_settle(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, "globalThis.fired = 0;");
        h.window
            .read_with(&h.cx, |app, _| {
                app.session
                    .engine
                    .eval::<()>(
                        r"
                        Promise.resolve().then(() => {
                            setTimeout(() => { globalThis.fired = 1; }, 0);
                        });
                        ",
                    )
                    .unwrap();
            })
            .unwrap();

        h.settle();
        assert_eq!(eval_f64(&h, "globalThis.fired"), 0.0);

        h.settle();
        assert_eq!(eval_f64(&h, "globalThis.fired"), 1.0);
    }

    #[gpui::test]
    fn settle_leaves_a_nested_frame_request_to_the_next_settle(cx: &mut TestAppContext) {
        let mut h = Harness::load(
            cx,
            TEST_ENTRY_PATH,
            r"
            globalThis.frames = 0;
            requestAnimationFrame(() => {
                requestAnimationFrame(() => {
                    globalThis.frames += 1;
                });
            });
            ",
        );
        assert_eq!(eval_f64(&h, "globalThis.frames"), 0.0);

        h.settle();

        assert_eq!(eval_f64(&h, "globalThis.frames"), 1.0);
        h.settle();
        assert_eq!(eval_f64(&h, "globalThis.frames"), 1.0);
    }

    const BARRED: &str = r"
            const n = __inca_native__;
            const c = n.createNode('div')[0].__node_id;
            n.setStyle(c, 'width', 100);
            n.setStyle(c, 'height', 50);
            n.setStyle(c, 'overflow_y', 'scroll');
            n.appendChild(n.bodyElement(n.documentNodeId()), c);
            const inner = n.createNode('div')[0].__node_id;
            n.setStyle(inner, 'width', 50);
            n.setStyle(inner, 'height', 300);
            n.appendChild(c, inner);
            globalThis.bar = c;
        ";

    fn client(h: &Harness) -> f64 {
        eval_f64(
            h,
            "__inca_native__.nodeHandle(globalThis.bar)[0].clientWidth",
        )
    }

    #[gpui::test]
    fn scrollbars_overlay_reserves_no_strip(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, BARRED);

        h.scrollbars(Scrollbars::Overlay);

        assert_eq!(client(&h), 100.0);
    }

    #[gpui::test]
    fn scrollbars_classic_after_overlay_reserves_the_strip(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, BARRED);
        h.scrollbars(Scrollbars::Overlay);

        h.scrollbars(Scrollbars::Classic);

        assert_eq!(client(&h), 85.0);
    }
}
