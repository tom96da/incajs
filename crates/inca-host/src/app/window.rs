// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window of an app: the entry that is still loading, the view that draws the document, and
//! the opening of the window.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, Point, SharedString, TitlebarOptions, Window, WindowBounds, WindowHandle,
    WindowOptions, div, prelude::*, px, size,
};

use inca_gpui::{
    A11yFrame, EventSink, NodeLayout, PlatformIds, Scrollbars, build_element, node_gutter,
    node_reads,
};
use inca_jsenv::{EngineError, ErrorReporter, PendingModule};

use super::session::{Failure, Session, clock_of};
use super::size::{content_window_size, maybe_auto_resize_to_content};
use crate::config::{
    self, AppConfig, DEFAULT_APP_NAME, is_resizable, window_min_size, window_size, window_title,
};
use crate::dev::LoadSignal;
use crate::menu;

/// A [`Session`] whose entry is still evaluating.
pub(crate) struct Loading {
    pub(super) module: PendingModule,
    pub(super) session: Session,
    pub(super) signal: Rc<LoadSignal>,
    pub(super) seen_failures: Cell<u32>,
}

impl Loading {
    /// Runs the jobs the entry waits on. `None` while the entry is pending,
    /// then the entry's result.
    pub(crate) fn poll(&self) -> Option<Result<(), EngineError>> {
        self.session.engine.poll_module(&self.module)
    }

    /// The session the entry is mounting into.
    pub(crate) fn session(&self) -> &Session {
        &self.session
    }

    /// Whether the app last reported through `__inca_dev__.setLoadFailed`
    /// that its load failed.
    pub(crate) fn start_failed(&self) -> bool {
        self.signal.failed()
    }

    /// Whether the app reported a failed load since the previous call, even
    /// when a later report cleared it.
    pub(crate) fn reported_failure(&self) -> bool {
        self.seen_failures.replace(self.signal.failures()) != self.signal.failures()
    }

    /// The session, once the entry has settled.
    pub(crate) fn into_session(self) -> Session {
        self.session
    }
}

// `inca-gpui` takes the ids in this form, and no borrow of them spans a script.
#[allow(clippy::disallowed_types)]
pub(crate) struct HostedApp {
    pub(crate) session: Session,
    /// The window section of the app's config, read once when the window opens.
    /// A content-driven resize reuses it through [`window_size`]'s fallback chain.
    pub(crate) window_config: Option<config::WindowConfig>,
    /// Whether [`maybe_auto_resize_to_content`] has already resized the
    /// window's width and its height. Each fires once.
    pub(crate) auto_resized: Cell<(bool, bool)>,
    /// The platform ids that the accessibility tree keeps between frames.
    pub(crate) platform_ids: Rc<RefCell<PlatformIds>>,
}

impl Render for HostedApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = &self.session;
        session.dispatcher.begin_frame(window, cx);
        session.dispatcher.clear_layout();
        let mode = Scrollbars::of(cx);
        // The scale of the window while assistive technology reads it.
        let a11y_scale = window.is_a11y_active().then(|| window.scale_factor());
        // The dispatcher is not `Send`, so no scope can build the elements.
        let (top, spec, a11y) = session.cells.document.with(
            |host, active: bool| {
                let top = host.tree().document_element();
                let spec = top.and_then(|id| host.style().spec(host.tree(), id));
                let a11y = active.then(|| {
                    let tree = host.frame_accessibility_tree();
                    let reads = spec
                        .as_deref()
                        .map_or_default(|spec| node_reads(host, &tree, spec));
                    (tree, reads)
                });
                (top, spec, a11y)
            },
            a11y_scale.is_some(),
        );
        if a11y.as_ref().is_some_and(|(tree, _)| tree.announces()) {
            // The next frame drops the announced value, so nothing reads it again.
            window.on_next_frame(|window, _| window.refresh());
        }
        let a11y = a11y
            .as_ref()
            .zip(a11y_scale)
            .map(|((tree, reads), scale)| A11yFrame {
                tree,
                reads,
                scale,
                ids: Rc::clone(&self.platform_ids),
            });
        let dispatcher = &session.dispatcher;
        let element = spec.as_deref().map_or_else(
            || div().into_any_element(),
            |spec| build_element(spec, dispatcher, mode, a11y.as_ref()),
        );
        let html = top.map(|id| {
            let gutter = spec
                .as_deref()
                .map_or_default(|spec| node_gutter(spec, dispatcher, mode));
            (id, gutter)
        });
        // The element of the document fills the window; the walk records only its children.
        if let Some((id, gutter)) = html {
            session.dispatcher.record_layout(
                id,
                NodeLayout {
                    bounds: Bounds::new(Point::default(), window.viewport_size()),
                    border: px(0.0),
                    scroll: Point::default(),
                    gutter,
                },
            );
        }
        element
    }
}

/// Evaluates the entry to completion, then opens the window, under `config`,
/// which the caller reads for this load. Production starts the host this way.
///
/// # Errors
///
/// Returns `Failure::Thrown` with the value the entry threw, or
/// `Failure::Message` when the window cannot open or cannot run its first
/// update.
pub(crate) fn start(
    cx: &mut App,
    entry_path: &str,
    source: &str,
    config: AppConfig,
    reporter: ErrorReporter,
) -> Result<WindowHandle<HostedApp>, Failure> {
    let session = Session::load_with(
        entry_path,
        source,
        config,
        reporter,
        clock_of(cx.background_executor()),
    )
    .map_err(Failure::Thrown)?;
    open(cx, session)
}

/// Opens the window on `session`, under the config its load read, then runs
/// the work that mounting queued.
///
/// # Errors
///
/// Returns `Failure::Message` when the window cannot open or cannot run its
/// first update.
pub(crate) fn open(cx: &mut App, mut session: Session) -> Result<WindowHandle<HostedApp>, Failure> {
    let app_config = std::mem::take(&mut session.config);

    if let (Some(name), Some(identifier)) = (&app_config.name, &app_config.identifier) {
        // Before any window opens, per `App::set_app_identity`.
        cx.set_app_identity(identifier, name);
    }
    menu::install(cx, app_config.name.as_deref().unwrap_or(DEFAULT_APP_NAME));

    let window_config = app_config.window.as_ref();
    let content = session
        .host
        .document
        .with(|document, ()| content_window_size(document), ());
    let (width, height) = window_size(window_config, content);
    let title = window_title(window_config, app_config.name.as_deref());

    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let window = cx
        .open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: title.map(SharedString::from),
                    ..Default::default()
                }),
                app_id: app_config.identifier.clone(),
                is_resizable: is_resizable(window_config),
                window_min_size: window_min_size(window_config),
                // A window without focus keeps its frame rate for `requestAnimationFrame`.
                inactive_frame_interval: None,
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx| {
                    // The focused node loses `focus` with the window and gets
                    // it back with the window.
                    cx.observe_window_activation(window, |app: &mut HostedApp, window, cx| {
                        let active = window.is_window_active();
                        app.session.dispatcher.window_activated(active, window, cx);
                    })
                    .detach();
                    HostedApp {
                        session,
                        window_config: window_config.cloned(),
                        auto_resized: Cell::new((false, false)),
                        platform_ids: Rc::default(),
                    }
                })
            },
        )
        .map_err(Failure::bundle)?;
    cx.activate(true);

    window
        .update(cx, |app, window, cx| {
            app.session
                .dispatcher
                .start_timers(window.window_handle(), cx);
            // A reactivity scheduler batches its first effects into a microtask, so
            // mounting leaves work queued that nothing else would come back for
            // until the first input event or timer, in an app that takes none.
            app.session.dispatcher.drain_jobs_and_refresh(window, cx);
            maybe_auto_resize_to_content(app, window);
        })
        .map_err(Failure::bundle)?;

    Ok(window)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use gpui::TestAppContext;
    use inca_jsenv::stderr_reporter;
    use inca_test_macros::gpui_cases;

    use crate::tests::{ScratchDir, TEST_ENTRY_PATH, bounds_of, write_entry};

    const DEFERS_ITS_MOUNT: &str = r"
        globalThis.mounted = false;
        Promise.resolve().then(() => { globalThis.mounted = true; });
    ";

    /// Starts `source` as an app that has no config.
    fn start_bare(cx: &mut App, source: &str) {
        let config = AppConfig::default();
        start(cx, TEST_ENTRY_PATH, source, config, stderr_reporter()).unwrap();
    }

    #[gpui::test]
    fn a_config_rewritten_after_the_load_does_not_change_the_window(cx: &mut TestAppContext) {
        let dir = ScratchDir::new("rewritten-config");
        let entry = write_entry(&dir, "");
        let write = |json| std::fs::write(dir.join("inca.json"), json).unwrap();
        write(r#"{"window":{"width":400,"height":300}}"#);
        let session = Session::load(&entry, "", stderr_reporter()).unwrap();
        write(r#"{"window":{"width":500,"height":500}}"#);

        let window = cx.update(|cx| open(cx, session).unwrap());

        assert_eq!(bounds_of(cx, window), (400.0, 300.0));
    }

    #[gpui::test]
    fn bringing_the_window_up_runs_what_mounting_only_queued(cx: &mut TestAppContext) {
        cx.update(|cx| start_bare(cx, DEFERS_ITS_MOUNT));
        cx.run_until_parked();

        let ran: bool = cx.update(|cx| {
            cx.windows()
                .first()
                .and_then(|window| {
                    window
                        .downcast::<HostedApp>()?
                        .read_with(cx, |app, _| {
                            app.session.engine.eval::<bool>("globalThis.mounted;").ok()
                        })
                        .ok()
                        .flatten()
                })
                .unwrap_or(false)
        });

        assert!(ran, "an onMounted-style effect must not wait for an event");
    }

    /// Runs `script` in the engine of `window`, redraws it and evaluates `read` to a string.
    fn after_draw(
        cx: &mut TestAppContext,
        window: WindowHandle<HostedApp>,
        script: &str,
        read: &str,
    ) -> String {
        cx.update(|cx| {
            window
                .read_with(cx, |app, _| app.session.engine.eval::<()>(script).unwrap())
                .unwrap();
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
            window
                .read_with(cx, |app, _| {
                    app.session.engine.eval::<String>(read).unwrap()
                })
                .unwrap()
        })
    }

    /// Keeps the id of `html` in `globalThis.html` and shortens the natives to `n`.
    const HTML: &str = r"
        globalThis.n = __inca_native__;
        globalThis.html = n.linkedNode(n.documentNodeId(), 'first', true);
    ";

    #[gpui::test]
    fn html_has_a_box_only_while_the_document_holds_it(cx: &mut TestAppContext) {
        cx.update(|cx| start_bare(cx, ""));
        cx.run_until_parked();
        let window = cx.update(|cx| cx.windows()[0].downcast::<HostedApp>().unwrap());
        let drawn_box = |cx: &mut TestAppContext, script: &str| -> bool {
            after_draw(cx, window, script, "String(n.layoutOf(html) !== null)") == "true"
        };
        assert!(drawn_box(cx, HTML));

        // The hold keeps the removed `html` out of the sweep.
        let removed = drawn_box(
            cx,
            r"
                n.holdNode(html);
                n.removeChild(n.documentNodeId(), html);
                ",
        );
        let appended = drawn_box(
            cx,
            r"
                n.appendChild(n.documentNodeId(), html);
                ",
        );

        assert_eq!((removed, appended), (false, true));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::scroll("scroll", "15,15")]
    #[case::auto("auto", "0,0")]
    fn the_box_of_html_records_the_strips_of_its_own_overflow(
        cx: &mut TestAppContext,
        overflow: &str,
        strips: &str,
    ) {
        cx.update(|cx| start_bare(cx, ""));
        cx.run_until_parked();
        let window = cx.update(|cx| cx.windows()[0].downcast::<HostedApp>().unwrap());
        let script = format!("{HTML} n.setStyle(html, 'overflow', '{overflow}');");
        let read = "String(n.layoutOf(html).slice(7))";
        assert_eq!(after_draw(cx, window, &script, read), strips);
    }
}
