// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The work a window owes before a frame and when it gains or loses focus.

use gpui::{App, Window};
use inca_document::EventPayload;

use crate::dispatch::EventDispatcher;
use crate::fire::with_screen;
use crate::focus::dispatch_transition;
use inca_document::EventTargetId;

impl EventDispatcher {
    /// Runs the work a window owes before it draws a frame: prints the warnings of the `<style>`
    /// sheets, syncs the modifier keys, applies a requested focus, writes the focus that style
    /// rules read and fires the resulting `focus`/`blur` events, frees the nodes nothing reaches,
    /// reveals the focused node, fires pending `scroll` events, closes the popup of a `select` that
    /// left the window, schedules the queued `select` and `selectionchange` events, and requests
    /// another frame while a focus request waits. Call it first in the window's render.
    pub fn begin_frame(&self, window: &mut Window, cx: &mut App) {
        self.cells
            .document
            .with_mut(|document, ()| document.report_sheet_warnings(), ());
        self.sync_modifiers(window, false);
        self.report_focus_moves(window, cx);
        self.release_orphans(window, cx);
        if self.cells.reveal_all() {
            window.request_animation_frame();
        }
        self.fire_scrolls(window, cx);
        self.close_popup_out_of_view(window, cx);
        self.schedule_selection_events(window, cx);
        // A refresh requested while drawing has no effect, so a listener's own focus changes need
        // the next frame.
        if self
            .cells
            .document
            .with(|document, ()| document.has_queued_focus_work(), ())
        {
            window.request_animation_frame();
        }
        self.hold_or_release_hover(window, cx);
    }

    /// Applies the queued focus requests and runs what each focus move owes: the `change` of the
    /// control left, the close of its popup and the `focus`/`blur` events.
    pub(crate) fn report_focus_moves(&self, window: &mut Window, cx: &mut App) {
        let transitions = self.cells.apply_focus(window, cx);
        for transition in &transitions {
            self.input_focus_moved(transition, window, cx);
            self.close_popup_of_blurred(transition, window, cx);
            dispatch_transition(transition, self, window, cx);
        }
    }

    /// Frees the orphans of the tree and tells the script with
    /// [`Script::release`]. What the script threw is reported and the frame
    /// goes on. Nodes the release leaves orphaned wait for the next frame,
    /// which this requests.
    fn release_orphans(&self, window: &mut Window, cx: &mut App) {
        let swept = self.cells.sweep_orphans();
        let Some(released) = swept else {
            return;
        };
        let entered = self.turn(window, cx, |_, _| self.script.release(&released));
        if entered {
            self.drain_observed();
        }
        // The requests end when a frame leaves no orphan.
        if self
            .cells
            .document
            .with(|document, ()| document.tree().has_orphans(), ())
        {
            window.request_animation_frame();
        }
    }

    /// Fires `event` at `document` or `window` alone, with no node on its path.
    pub(super) fn fire_at_global(
        &self,
        target: EventTargetId,
        event: &str,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.turn(window, cx, |window, _| {
            let payload = self.with_held_buttons(event, payload.clone());
            let payload = with_screen(payload, window);
            let (_, entered) = self.walk(target, event, &payload, &[]);
            if entered {
                self.drain_observed();
            }
        });
    }

    /// Fires `scroll` for each container whose offset changed since the last call and that a
    /// `scroll` listener reaches. A scroll of the viewport fires at the document, any other at its
    /// container. A script write and a wheel scroll each fire once. Only the targets a listener
    /// reaches run the script.
    pub fn fire_scrolls(&self, window: &mut Window, cx: &mut App) {
        let moved = self.cells.scrolled_nodes();
        let any = !moved.is_empty();
        for node in moved {
            self.fire(node, "scroll", &EventPayload::None, window, cx);
        }
        if any {
            window.request_animation_frame();
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::Cells;
    use crate::test_support::{append, body_of, create};
    use crate::tests::{
        FakeScript, Frame, draw, fake_dispatcher, fake_focus_scene, fake_focusable_node, is_focused,
    };
    use gpui::{AppContext as _, TestAppContext};
    use std::rc::Rc;
    use std::sync::Arc;

    #[gpui::test]
    fn a_frame_prints_the_warnings_of_a_style_sheet_once(cx: &mut TestAppContext) {
        let (dispatcher, cells, _fake) = fake_dispatcher();
        let printed = cells
            .document
            .with_mut(|document, ()| document.record_warnings(), ());
        {
            let root = body_of(&cells);
            let style = create(&cells, "style");
            let text = create(&cells, "#text");
            cells.document.with_mut(
                |document, text| document.set_data(text, ".a { bogus: 1 }").unwrap(),
                text,
            );
            append(&cells, style, text);
            append(&cells, root, style);
        }
        let window = cx.add_window(|_, _| Frame(Rc::new(dispatcher)));

        draw(cx, window);
        draw(cx, window);

        assert_eq!(
            *printed.borrow(),
            ["ignoring unknown style key `bogus` in <style>"]
        );
    }

    #[gpui::test]
    fn a_frame_writes_the_focus_a_request_asked_for(cx: &mut TestAppContext) {
        let (_dispatcher, cells, _fake, window, node) = fake_focus_scene(cx);
        cells
            .document
            .with_mut(|document, node| document.request_focus(node, true), node);

        draw(cx, window);

        assert!(cells.document.with(is_focused, node));
    }

    #[gpui::test]
    fn a_frame_clears_the_focus_of_a_node_that_stops_being_focusable(cx: &mut TestAppContext) {
        let (_dispatcher, cells, _fake, window, node) = fake_focus_scene(cx);
        cells
            .document
            .with_mut(|document, node| document.request_focus(node, true), node);
        draw(cx, window);
        {
            cells.document.with_mut(
                |document, node| document.remove_attribute(node, "tabindex").unwrap(),
                node,
            );
        }

        draw(cx, window);

        assert!(!cells.document.with(is_focused, node));
    }

    #[gpui::test]
    fn a_focused_node_that_loses_its_tab_index_is_blurred_and_the_root_parked(
        cx: &mut TestAppContext,
    ) {
        let (_dispatcher, cells, fake, window, node) = fake_focus_scene(cx);
        cells
            .document
            .with_mut(|document, node| document.request_focus(node, false), node);
        draw(cx, window);
        fake.take();
        {
            cells.document.with_mut(
                |document, node| document.remove_attribute(node, "tabindex").unwrap(),
                node,
            );
        }

        draw(cx, window);

        let events: Vec<String> = fake
            .take()
            .iter()
            .filter(|walked| {
                ["focus", "blur", "focusin", "focusout"].contains(&walked.name.as_str())
            })
            .map(|walked| format!("{}:{}", walked.name, walked.target_text()))
            .collect();
        assert_eq!(events, [format!("blur:{node}"), format!("focusout:{node}")]);
        let (focused, parked) = cx
            .update_window(window.into(), |_, window, cx| {
                (
                    window.focused(cx),
                    cells
                        .window
                        .with(|window, ()| window.focus.parked_handle(), ()),
                )
            })
            .unwrap();
        assert!(focused.is_some());
        assert_eq!(focused, parked);
    }

    /// A window over `count` focusable nodes on a [`FakeScript`], settled by one draw.
    struct Settled {
        cells: Rc<Cells>,
        fake: Rc<FakeScript>,
        window: gpui::WindowHandle<Frame>,
        nodes: Vec<u32>,
    }

    fn settled(cx: &mut TestAppContext, count: usize) -> Settled {
        let (_dispatcher, cells, fake, window, first) = fake_focus_scene(cx);
        let nodes: Vec<u32> = std::iter::once(first)
            .chain((1..count).map(|_| fake_focusable_node(&cells)))
            .collect();
        draw(cx, window);
        requested_frames(cx, window);
        Settled {
            cells,
            fake,
            window,
            nodes,
        }
    }

    /// Frame callbacks the last draw asked for.
    fn requested_frames(cx: &mut TestAppContext, window: gpui::WindowHandle<Frame>) -> usize {
        cx.update_window(window.into(), |_, window, cx| {
            window.simulate_next_frame(cx)
        })
        .unwrap()
    }

    impl Settled {
        fn request_focus(&self, node: u32) {
            self.cells
                .document
                .with_mut(|document, node| document.request_focus(node, false), node);
        }

        fn focused(&self, node: u32) -> bool {
            self.cells.document.with(is_focused, node)
        }

        /// Makes the `focus` walk at `node` run `act` on the document.
        fn on_focus(
            &self,
            node: u32,
            act: impl Fn(&mut inca_document::DocumentState) + Send + Sync + 'static,
        ) {
            let cells = Rc::clone(&self.cells);
            let act: Arc<dyn Fn(&mut inca_document::DocumentState) + Send + Sync> = Arc::new(act);
            self.fake.on_walk(move |walked| {
                if walked.name == "focus" && walked.target_text() == node.to_string() {
                    cells.document.with_mut(
                        |document, act: Arc<dyn Fn(&mut inca_document::DocumentState) + Send + Sync>| {
                            act(document);
                        },
                        Arc::clone(&act),
                    );
                }
                false
            });
        }
    }

    #[gpui::test]
    fn a_focus_requested_in_a_focus_listener_applies_on_the_next_frame(cx: &mut TestAppContext) {
        let scene = settled(cx, 2);
        let (first, second) = (scene.nodes[0], scene.nodes[1]);
        scene.on_focus(first, move |cells| cells.request_focus(second, false));
        scene.request_focus(first);

        draw(cx, scene.window);
        assert!(!scene.focused(second));
        assert_eq!(requested_frames(cx, scene.window), 1);
        draw(cx, scene.window);

        assert!(scene.focused(second));
    }

    #[gpui::test]
    fn listeners_focusing_each_other_move_the_focus_once_per_frame(cx: &mut TestAppContext) {
        let scene = settled(cx, 2);
        let (first, second) = (scene.nodes[0], scene.nodes[1]);
        scene.fake.on_walk({
            let cells = Rc::clone(&scene.cells);
            move |walked| {
                let target = walked.target_text();
                if walked.name == "focus" && target == first.to_string() {
                    cells.document.with_mut(
                        |document, second| document.request_focus(second, false),
                        second,
                    );
                } else if walked.name == "focus" && target == second.to_string() {
                    cells.document.with_mut(
                        |document, first| document.request_focus(first, false),
                        first,
                    );
                }
                false
            }
        });
        scene.request_focus(first);

        draw(cx, scene.window);
        assert!(scene.focused(first));
        assert!(!scene.focused(second));
        // Running a requested frame draws it, and each draw requests one frame in turn.
        assert_eq!(requested_frames(cx, scene.window), 1);
        assert!(scene.focused(second));
        assert_eq!(requested_frames(cx, scene.window), 1);

        assert!(scene.focused(first));
    }

    #[gpui::test]
    fn a_settled_frame_with_no_owed_work_requests_no_frame(cx: &mut TestAppContext) {
        let scene = settled(cx, 1);
        scene.request_focus(scene.nodes[0]);

        draw(cx, scene.window);
        requested_frames(cx, scene.window);
        draw(cx, scene.window);

        assert_eq!(requested_frames(cx, scene.window), 0);
    }

    #[gpui::test]
    fn a_tabindex_removed_in_a_focus_listener_blurs_the_node_on_the_next_frame(
        cx: &mut TestAppContext,
    ) {
        let scene = settled(cx, 1);
        let node = scene.nodes[0];
        scene.on_focus(node, move |cells| {
            cells.remove_attribute(node, "tabindex").unwrap();
        });
        scene.request_focus(node);

        draw(cx, scene.window);
        assert!(scene.focused(node));
        assert_eq!(requested_frames(cx, scene.window), 1);
        draw(cx, scene.window);

        assert!(!scene.focused(node));
    }

    #[gpui::test]
    fn a_key_that_scrolls_a_textarea_fires_one_scroll_in_the_next_frame(cx: &mut TestAppContext) {
        use crate::tests::input::{record, textarea_scene, types};
        let s = textarea_scene(cx, "0\n1\n2\n3\n4\n5\n6\n7\n8\n9");
        s.set_valued(cx, "rows", "6");
        let target = inca_document::EventTargetId::Node(s.input);
        s.cells.document.with_mut(
            |document, target| {
                document.add_listener(target, "scroll".to_owned(), false, None, None, 1)
            },
            target,
        );
        s.select(0, 0);
        s.focus(cx, s.input);
        record(&s, s.input, &["scroll"]);
        s.key(cx, "pagedown");
        s.draw(cx);
        assert_eq!(types(&s), ["scroll"]);
    }
}
