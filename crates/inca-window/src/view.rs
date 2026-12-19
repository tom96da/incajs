// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What lives with the window: the boxes of the last drawn frame, the scroll handles, the held
//! mouse buttons and the active pointer capture, and the [`View`] the document reads them through.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{App, Pixels, ScrollHandle, Window, point, px};

use inca_document::geometry::{Align, scroll_chain};
use inca_document::{DocumentState, NodeBox, Released, RevealOrigin, Reveals, ScrollRange, View};
use inca_gpui::{NodeLayout, TextControlLayout, rect_of};
use inca_jsfence::ScopedCell;
use inca_node::{NodeId, VirtualTree};
use inca_style::{StyleCache, is_scroll_container};

use crate::focus::FocusRegistry;

/// The two cells the dispatch of a window shares with its document: the document cell and the
/// window cell. A cell is borrowed only inside a scope, and one scope may borrow both. No borrow is
/// held across a call into the script.
pub struct Cells {
    /// The tree, its cascade, the listeners, the signals and the focus model.
    pub document: Rc<ScopedCell<DocumentState>>,
    /// What the window drew and holds: boxes, scroll offsets, held buttons and the capture.
    pub window: Rc<ScopedCell<WindowState>>,
}

/// The window cell of [`Cells`].
pub struct WindowState {
    /// Scroll state of the containers, created on first ask. Its own cell, so
    /// it can be written while a shared borrow of the window cell is held.
    pub(crate) scroll_handles: ScopedCell<HashMap<NodeId, ScrollHandle>>,
    /// The offset of each container as of the last `scroll` check.
    pub(crate) scroll_reported: HashMap<NodeId, gpui::Point<gpui::Pixels>>,
    /// Boxes of the last drawn frame. Its own cell, as the draw runs under a shared borrow.
    pub(crate) layout: ScopedCell<HashMap<NodeId, NodeLayout>>,
    /// Where the last frame drew the text of each text control node. Its own cell, as the draw runs
    /// under a shared borrow.
    pub(crate) text_control_layouts: ScopedCell<HashMap<NodeId, TextControlLayout>>,
    /// Every mouse button currently held, as the `buttons` bitmask of the events. GPUI's own mouse
    /// events carry only the one button each is about, not which others are held alongside it.
    pub(crate) held_buttons: u8,
    /// The node the pointer events go to while a capture is active. A node that left the tree
    /// loses the capture at the next pointer event.
    pub(crate) capture_active: Option<NodeId>,
    /// Receives one message each time the timers start a timer or the frames queue a callback.
    pub(crate) wake: async_channel::Receiver<()>,
    /// The focus handle of each node that can take focus.
    pub(crate) focus: FocusRegistry,
    /// The number of scroll offsets a script wrote, through [`View::scroll_to`] or
    /// [`View::reveal`].
    pub(crate) scroll_writes: Cell<u64>,
}

impl WindowState {
    /// A window state whose timer pump wakes on `wake`.
    #[must_use]
    pub fn new(wake: async_channel::Receiver<()>) -> Self {
        Self {
            scroll_handles: ScopedCell::new(HashMap::new()),
            scroll_reported: HashMap::new(),
            layout: ScopedCell::new(HashMap::new()),
            text_control_layouts: ScopedCell::new(HashMap::new()),
            held_buttons: 0,
            capture_active: None,
            wake,
            focus: FocusRegistry::default(),
            scroll_writes: Cell::new(0),
        }
    }
}

/// A scroll `offset` clamped into `[-max, 0]`, the range gpui draws.
fn clamped_offset(offset: Pixels, max: Pixels) -> Pixels {
    offset.clamp(-max, px(0.))
}

impl View for WindowState {
    fn node_box(&self, id: NodeId) -> Option<NodeBox> {
        self.layout_of(id).map(|layout| NodeBox {
            rect: rect_of(layout.bounds, px(0.0)),
            border: layout.border.into(),
            scroll: (layout.scroll.x.into(), layout.scroll.y.into()),
            gutter: (layout.gutter.width.into(), layout.gutter.height.into()),
        })
    }

    fn scroll_range(&self, id: NodeId) -> ScrollRange {
        let handle = self.scroll_handle(id);
        let (offset, max) = (handle.offset(), handle.max_offset());
        // gpui clamps on the next draw; report the same value.
        ScrollRange {
            offset: (
                (-clamped_offset(offset.x, max.x)).into(),
                (-clamped_offset(offset.y, max.y)).into(),
            ),
            max: (max.x.into(), max.y.into()),
        }
    }

    fn scroll_to(&self, tree: &VirtualTree, id: NodeId, left: Option<f64>, top: Option<f64>) {
        let handle = self.scroll_handle(id);
        let mut offset = handle.offset();
        // Narrowing is fine for pixel offsets; the upper clamp is gpui's.
        #[allow(clippy::cast_possible_truncation)]
        let negated = |v: f64| px(-(v.max(0.0) as f32));
        if let Some(left) = left {
            offset.x = negated(left);
        }
        if let Some(top) = top {
            offset.y = negated(top);
        }
        let (before, max) = (handle.offset(), handle.max_offset());
        let clamped = |v, max| -f32::from(clamped_offset(v, max));
        handle.set_offset(offset);
        self.scroll_writes.update(|writes| writes + 1);
        // Recorded boxes follow the new offset, so a reveal in the same tick
        // starts from where the content now is.
        self.shift_descendants(
            tree,
            id,
            clamped(offset.x, max.x) - clamped(before.x, max.x),
            clamped(offset.y, max.y) - clamped(before.y, max.y),
        );
    }

    fn reveal(
        &self,
        tree: &VirtualTree,
        style: &StyleCache,
        node: NodeId,
        block: Align,
        inline: Align,
    ) -> bool {
        let Some(own) = self.layout_of(node) else {
            return false;
        };
        let chain: Vec<_> = tree
            .ancestors(node)
            .skip(1)
            .take_while(|&id| tree.get(id).is_some())
            .filter(|&id| is_scroll_container(tree, style, id))
            .filter_map(|id| self.layout_of(id).map(|l| (id, l.client_rect())))
            .collect();
        let own = rect_of(own.bounds, px(0.0));
        scroll_chain(own, &chain, block, inline, |id, dx, dy| {
            let handle = self.scroll_handle(id);
            let (offset, max) = (handle.offset(), handle.max_offset());
            let step = |wanted: f32, offset: Pixels, max: Pixels| {
                let from = -f32::from(clamped_offset(offset, max));
                let to = (from + wanted).clamp(0.0, f32::from(max));
                (to, to - from)
            };
            let (mut x, mut y) = (offset.x, offset.y);
            let (mut applied_x, mut applied_y) = (0.0, 0.0);
            if dx != 0.0 {
                let (to, applied) = step(dx, offset.x, max.x);
                (x, applied_x) = (px(-to), applied);
            }
            if dy != 0.0 {
                let (to, applied) = step(dy, offset.y, max.y);
                (y, applied_y) = (px(-to), applied);
            }
            handle.set_offset(point(x, y));
            self.scroll_writes.update(|writes| writes + 1);
            self.shift_descendants(tree, id, applied_x, applied_y);
            (applied_x, applied_y)
        });
        true
    }

    fn held_buttons(&self) -> u8 {
        self.held_buttons
    }

    /// Sets the scroll offset of `node_id` and of every node below it to zero.
    fn reset_scroll(&self, tree: &VirtualTree, node_id: NodeId) {
        if self
            .scroll_handles
            .with(|handles, ()| handles.is_empty(), ())
        {
            return;
        }
        let mut pending = vec![node_id];
        let mut subtree = Vec::new();
        while let Some(id) = pending.pop() {
            subtree.push(id);
            if let Some(node) = tree.get(id) {
                pending.extend(node.children().iter().copied());
            }
        }
        self.scroll_handles.with(
            |handles, subtree: Vec<NodeId>| {
                for handle in subtree.iter().filter_map(|id| handles.get(id)) {
                    handle.set_offset(gpui::Point::default());
                }
            },
            subtree,
        );
    }

    /// Drops the window state of freed nodes.
    fn forget(&mut self, ids: &[NodeId]) {
        self.scroll_handles.with_mut(
            |handles, ids: Vec<NodeId>| {
                for id in &ids {
                    handles.remove(id);
                }
            },
            ids.to_vec(),
        );
        self.text_control_layouts.with_mut(
            |layouts, ids: Vec<NodeId>| {
                for id in &ids {
                    layouts.remove(id);
                }
            },
            ids.to_vec(),
        );
        for &id in ids {
            self.scroll_reported.remove(&id);
            self.focus.forget(id);
        }
    }
}

impl WindowState {
    /// Drops the boxes of the last drawn frame.
    pub(crate) fn clear_layout(&self) {
        self.layout.with_mut(|boxes, ()| boxes.clear(), ());
    }

    /// Records the box of `id` in the frame being drawn.
    pub(crate) fn record_layout(&self, id: NodeId, layout: NodeLayout) {
        self.layout.with_mut(
            |boxes, (id, layout)| {
                boxes.insert(id, layout);
            },
            (id, layout),
        );
    }

    /// Records where the frame being drawn put the text of the text control `id`.
    pub(crate) fn record_text_control(&self, id: NodeId, layout: TextControlLayout) {
        self.text_control_layouts.with_mut(
            |layouts, (id, layout)| {
                layouts.insert(id, layout);
            },
            (id, layout),
        );
    }

    /// The box of node `id` in the last drawn frame, `None` for a node that frame did not draw.
    #[must_use]
    pub fn layout_of(&self, id: NodeId) -> Option<NodeLayout> {
        self.layout.with(|layout, id| layout.get(&id).copied(), id)
    }

    /// Returns a clone of the node's handle, creating it on first ask.
    pub fn scroll_handle(&self, node_id: NodeId) -> ScrollHandle {
        self.scroll_handles.with_mut(
            |handles, node_id| handles.entry(node_id).or_default().clone(),
            node_id,
        )
    }

    /// The deepest container whose last drawn box holds the point.
    pub(crate) fn container_at(&self, tree: &VirtualTree, x: f32, y: f32) -> Option<NodeId> {
        let point = point(px(x), px(y));
        let holding = self.layout.with(
            |layout, point| {
                let holding = layout.iter().filter(|(_, l)| l.bounds.contains(&point));
                holding.map(|(&id, _)| id).collect::<Vec<_>>()
            },
            point,
        );
        holding
            .into_iter()
            .max_by_key(|&id| (tree.ancestors(id).count(), id))
    }

    /// Containers whose clamped offset moved since the last call. Every container's offset is
    /// recorded.
    pub(crate) fn moved_containers(&mut self) -> Vec<NodeId> {
        let offsets = self.scroll_handles.with(
            |handles, ()| {
                let clamped = handles.iter().map(|(&id, handle)| {
                    let (offset, max) = (handle.offset(), handle.max_offset());
                    let x = clamped_offset(offset.x, max.x);
                    (id, gpui::point(x, clamped_offset(offset.y, max.y)))
                });
                clamped.collect::<Vec<_>>()
            },
            (),
        );
        let mut moved = Vec::new();
        for (id, now) in offsets {
            let before = self.scroll_reported.insert(id, now).unwrap_or_default();
            if before != now {
                moved.push(id);
            }
        }
        moved
    }

    /// Moves the recorded boxes below `container` by the scroll just applied, so a
    /// second reveal before the next draw starts from where the content now is. The
    /// direct children also take it into their recorded scroll offset.
    pub(crate) fn shift_descendants(
        &self,
        tree: &VirtualTree,
        container: NodeId,
        dx: f32,
        dy: f32,
    ) {
        // Each node below `container`, with whether it is a direct child.
        let mut below = Vec::new();
        let mut stack = vec![container];
        while let Some(id) = stack.pop() {
            let Some(node) = tree.get(id) else {
                continue;
            };
            stack.extend(node.children());
            if id != container {
                below.push((id, node.parent() == Some(container)));
            }
        }
        self.layout.with_mut(
            |layout, (below, dx, dy): (Vec<(NodeId, bool)>, f32, f32)| {
                for (id, child) in below {
                    if let Some(l) = layout.get_mut(&id) {
                        l.bounds.origin.x -= px(dx);
                        l.bounds.origin.y -= px(dy);
                        if child {
                            l.scroll.x += px(dx);
                            l.scroll.y += px(dy);
                        }
                    }
                }
            },
            (below, dx, dy),
        );
    }
}

impl Cells {
    /// A number pair that changes with every change a frame reads: the revision of the document
    /// and the scroll offsets a script wrote.
    pub(crate) fn revision(&self) -> (u64, u64) {
        (
            self.document.with(|document, ()| document.revision(), ()),
            self.window
                .with(|window, ()| window.scroll_writes.get(), ()),
        )
    }

    /// Records in the document the node `window` focuses now: the snapshot of the platform focus
    /// that a turn, a frame and an activation start from.
    pub(crate) fn observe_focus(&self, window: &Window, cx: &App) {
        let platform = self.platform_focus(window, cx);
        self.document
            .with_mut(inca_document::DocumentState::observe_focus, platform);
    }

    /// The node whose handle `window` focuses right now.
    pub(crate) fn platform_focus(&self, window: &Window, cx: &App) -> Option<NodeId> {
        let handle = window.focused(cx)?;
        self.window
            .with(|window, handle| window.focus.focused_node(&handle), handle)
    }

    /// The node holding focus in `window` right now. A node whose focus a tree change took is not
    /// held.
    #[must_use]
    pub fn focused_node(&self, window: &Window, cx: &App) -> Option<NodeId> {
        let platform = self.platform_focus(window, cx);
        self.document
            .with(|document, node| document.focus().held_node(node), platform)
    }

    /// The handle of `node`, if it can take focus.
    #[must_use]
    pub fn focus_handle(&self, node: NodeId) -> Option<gpui::FocusHandle> {
        self.window
            .with(|window, node| window.focus.handle(node), node)
    }

    /// Frees every orphan of the tree with its subtree and drops their per-node state. Returns the
    /// freed nodes with what their listeners leave to the script, or `None` when nothing was
    /// freed.
    pub(crate) fn sweep_orphans(&self) -> Option<Released> {
        self.document.with_mut_both(
            &self.window,
            |document, window, ()| document.sweep(window),
            (),
        )
    }

    /// The deepest container whose last drawn box holds the point, else the top node.
    pub(crate) fn container_at(&self, x: f32, y: f32) -> NodeId {
        self.window.with_viewing(
            &self.document,
            |window, document, (x, y)| {
                window
                    .container_at(document.tree(), x, y)
                    .unwrap_or_else(|| document.top())
            },
            (x, y),
        )
    }

    /// The targets of the `scroll` of the containers whose clamped offset moved since the last call
    /// and whose `scroll` a listener reaches. The document element fires at the document, any
    /// other container at itself. Every container's offset is recorded, so a listener added later
    /// sees only later movement.
    pub(crate) fn scrolled_nodes(&self) -> Vec<NodeId> {
        let moved = self
            .window
            .with_mut(|window, ()| window.moved_containers(), ());
        self.document.with(
            |document, moved: Vec<NodeId>| {
                let tree = document.tree();
                let (root, viewport) = (tree.document(), tree.document_element());
                let mut targets: Vec<NodeId> = moved
                    .into_iter()
                    .map(|id| match root {
                        Some(root) if Some(id) == viewport => root,
                        _ => id,
                    })
                    .filter(|&target| {
                        inca_document::listened(
                            tree,
                            document.listeners(),
                            "scroll",
                            inca_document::flags_at("scroll", None, Some(target) == root),
                            inca_document::EventTargetId::Node(target),
                            &[],
                        )
                    })
                    .collect();
                targets.sort_unstable();
                targets
            },
            moved,
        )
    }

    /// Runs the reveals the document queued, using the boxes of the last drawn frame: the ones a
    /// focus asked for, then the `scrollIntoViewNode` calls, each the retries first. A reveal whose
    /// node has no box yet waits one more frame. Returns whether one waits. Call it once per frame
    /// after the focus applied.
    #[must_use]
    pub fn reveal_all(&self) -> bool {
        let Reveals { retries, fresh } = self
            .document
            .with_mut(|document, ()| document.take_reveals(), ());
        let mut wait = false;
        for origin in [RevealOrigin::Focus, RevealOrigin::Script] {
            for reveal in retries.iter().filter(|reveal| reveal.origin == origin) {
                self.reveal(reveal.node, reveal.block, reveal.inline);
            }
            for reveal in fresh.iter().filter(|reveal| reveal.origin == origin) {
                if !self.reveal(reveal.node, reveal.block, reveal.inline) {
                    self.document
                        .with_mut(inca_document::DocumentState::retry_reveal, *reveal);
                    wait = true;
                }
            }
        }
        wait
    }

    /// Scrolls every scroll container above `node` so the node shows. Returns
    /// false when the last frame recorded no box for the node.
    pub(crate) fn reveal(&self, node: NodeId, block: Align, inline: Align) -> bool {
        self.window.with_viewing(
            &self.document,
            |window, document, (node, block, inline)| {
                window.reveal(document.tree(), document.style(), node, block, inline)
            },
            (node, block, inline),
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::test_support::{append, body_of, cells, create, document_node, html_of, remove};
    use gpui::{Bounds, point, px};
    use inca_document::{Align, ScrollRange, View};

    #[test]
    fn container_at_without_a_box_gives_the_top_node() {
        let (cells, _wake) = cells();

        assert_eq!(
            cells.container_at(1.0, 1.0),
            cells.document.with(|document, ()| document.top(), ())
        );
    }

    #[test]
    fn container_at_without_a_box_gives_the_document_after_the_document_element_left() {
        let (cells, _wake) = cells();
        let (document, html) = { (document_node(&cells), html_of(&cells)) };
        remove(&cells, document, html);

        assert_eq!(cells.container_at(1.0, 1.0), document);
    }

    #[test]
    fn scroll_range_clamps_an_offset_past_the_end_to_the_range() {
        let (cells, _wake) = cells();
        cells.window.with(
            |window, ()| window.scroll_handle(7).set_offset(point(px(-5.0), px(4.0))),
            (),
        );

        assert_eq!(
            cells.window.with(|window, ()| window.scroll_range(7), ()),
            ScrollRange {
                offset: (0.0, 0.0),
                max: (0.0, 0.0)
            }
        );
    }

    #[test]
    fn a_scroll_moves_the_recorded_boxes_below_the_container() {
        let (cells, _wake) = crate::test_support::cells();
        let container = body_of(&cells);
        let child = create(&cells, "div");
        let grandchild = create(&cells, "div");
        append(&cells, container, child);
        append(&cells, child, grandchild);
        let record = |id| {
            let layout = inca_gpui::NodeLayout {
                bounds: Bounds::new(point(px(10.0), px(50.0)), gpui::size(px(5.0), px(5.0))),
                border: px(0.0),
                scroll: point(px(1.0), px(2.0)),
                gutter: gpui::Size::default(),
            };
            cells.window.with(
                |window, (id, layout)| {
                    let _ = window
                        .layout
                        .with_mut(|boxes, (id, layout)| boxes.insert(id, layout), (id, layout));
                },
                (id, layout),
            );
        };
        for id in [container, child, grandchild] {
            record(id);
        }

        cells.window.with_mut_viewing(
            &cells.document,
            |window, document, container| {
                window.shift_descendants(document.tree(), container, 3.0, 20.0);
            },
            container,
        );

        let layout = cells.window.with(
            |window, ()| window.layout.with(|layout, ()| layout.clone(), ()),
            (),
        );
        let read = |id| {
            let l = layout[&id];
            (
                f32::from(l.bounds.origin.x),
                f32::from(l.bounds.origin.y),
                f32::from(l.scroll.x),
                f32::from(l.scroll.y),
            )
        };
        assert_eq!(read(container), (10.0, 50.0, 1.0, 2.0));
        assert_eq!(read(child), (7.0, 30.0, 4.0, 22.0));
        assert_eq!(read(grandchild), (7.0, 30.0, 1.0, 2.0));
    }

    #[test]
    fn sweep_orphans_drops_the_window_state_of_the_freed_nodes() {
        let (cells, _wake) = cells();
        let orphan = create(&cells, "div");
        cells.window.with(
            |window, orphan| {
                window
                    .scroll_handle(orphan)
                    .set_offset(point(px(-3.0), px(-4.0)));
            },
            orphan,
        );

        let swept = cells.sweep_orphans();

        assert_eq!(swept.map(|released| released.nodes), Some(vec![orphan]));
        assert!(!cells.window.with(
            |window, orphan| {
                window
                    .scroll_handles
                    .with(|handles, orphan| handles.contains_key(&orphan), orphan)
            },
            orphan
        ));
    }

    #[gpui::test]
    fn a_reveal_brings_a_node_below_a_bordered_container_into_its_client_rect(
        cx: &mut gpui::TestAppContext,
    ) {
        let (dispatcher, cells, _fake) = crate::tests::fake_dispatcher();
        let (root, scroller, items) = {
            let [root, scroller] = ["div", "div"].map(|tag| create(&cells, tag));
            for (node, prop, value) in [
                (scroller, "width", 226.0),
                (scroller, "height", 126.0),
                (scroller, "padding", 10.0),
                (scroller, "border_width", 3.0),
            ] {
                cells.document.with_mut(
                    |document, (node, prop, value)| {
                        document.set_style_prop(node, prop, value).unwrap();
                    },
                    (node, prop, value),
                );
            }
            cells.document.with_mut(
                |document, scroller| {
                    document
                        .set_style_prop(scroller, "overflow_y", "scroll")
                        .unwrap();
                },
                scroller,
            );
            append(&cells, root, scroller);
            let items: Vec<_> = (0..30)
                .map(|_| {
                    let item = create(&cells, "div");
                    cells.document.with_mut(
                        |document, item| document.set_style_prop(item, "width", 200.0).unwrap(),
                        item,
                    );
                    cells.document.with_mut(
                        |document, item| document.set_style_prop(item, "height", 30.0).unwrap(),
                        item,
                    );
                    append(&cells, scroller, item);
                    item
                })
                .collect();
            let html = body_of(&cells);
            append(&cells, html, root);
            (root, scroller, items)
        };
        crate::test_support::mount_root(cx, &dispatcher, root);

        let revealed = cells.reveal(items[20], Align::End, Align::Center);

        let item = cells.window.with(
            |window, items_20| window.layout_of(items_20).unwrap().bounds,
            items[20],
        );
        let client = cells.window.with(
            |window, scroller| window.layout_of(scroller).unwrap().client_rect(),
            scroller,
        );
        assert!(revealed);
        assert!(f32::from(item.top()) >= client.y);
        assert!(f32::from(item.bottom()) <= client.y + client.height);
    }

    #[gpui::test]
    fn a_write_past_the_end_moves_the_container_to_the_clamped_offset(
        cx: &mut gpui::TestAppContext,
    ) {
        let (dispatcher, cells, _fake) = crate::tests::fake_dispatcher();
        let (root, scroller) = {
            let [root, scroller] = ["div", "div"].map(|tag| create(&cells, tag));
            for (prop, value) in [("width", 100.0), ("height", 100.0)] {
                cells.document.with_mut(
                    |document, (scroller, prop, value)| {
                        document.set_style_prop(scroller, prop, value).unwrap();
                    },
                    (scroller, prop, value),
                );
            }
            cells.document.with_mut(
                |document, scroller| {
                    document
                        .set_style_prop(scroller, "overflow_y", "scroll")
                        .unwrap();
                },
                scroller,
            );
            append(&cells, root, scroller);
            for _ in 0..3 {
                let item = create(&cells, "div");
                cells.document.with_mut(
                    |document, item| document.set_style_prop(item, "width", 80.0).unwrap(),
                    item,
                );
                cells.document.with_mut(
                    |document, item| document.set_style_prop(item, "height", 60.0).unwrap(),
                    item,
                );
                append(&cells, scroller, item);
            }
            let parent = body_of(&cells);
            append(&cells, parent, root);
            cells.document.with_mut(
                |document, scroller| {
                    document.add_plain_listener(
                        inca_document::EventTargetId::Node(scroller),
                        "scroll",
                        1,
                    )
                },
                scroller,
            );
            (root, scroller)
        };
        crate::test_support::mount_root(cx, &dispatcher, root);
        cells.scrolled_nodes();

        cells.window.with(
            |window, scroller| {
                window
                    .scroll_handle(scroller)
                    .set_offset(point(px(0.0), px(-999.0)));
            },
            scroller,
        );

        assert_eq!(cells.scrolled_nodes(), [scroller]);
        assert_eq!(
            cells.window.with(
                |window, scroller| window.scroll_range(scroller).offset,
                scroller
            ),
            (0.0, 80.0)
        );
    }

    #[gpui::test]
    fn a_viewport_scroll_reports_the_document_with_the_new_offset(cx: &mut gpui::TestAppContext) {
        let (dispatcher, cells, _fake) = crate::tests::fake_dispatcher();
        let (document, html) = {
            let html = html_of(&cells);
            let tall = create(&cells, "div");
            cells.document.with_mut(
                |document, tall| document.set_style_prop(tall, "height", 3000.0).unwrap(),
                tall,
            );
            let parent = body_of(&cells);
            append(&cells, parent, tall);
            let document = document_node(&cells);
            cells.document.with_mut(
                |document, document_2| {
                    document.add_plain_listener(
                        inca_document::EventTargetId::Node(document_2),
                        "scroll",
                        1,
                    )
                },
                document,
            );
            (document, html)
        };
        crate::test_support::mount_root(cx, &dispatcher, html);
        cells.scrolled_nodes();

        cells.window.with(
            |window, html| {
                window
                    .scroll_handle(html)
                    .set_offset(point(px(0.0), px(-30.0)));
            },
            html,
        );

        assert_eq!(cells.scrolled_nodes(), [document]);
        assert_eq!(
            cells
                .window
                .with(|window, html| window.scroll_range(html).offset, html),
            (0.0, 30.0)
        );
    }
}
