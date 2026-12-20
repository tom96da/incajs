// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Fits the window to the size the mounted app declares.

use gpui::{Size, Window, px};

use inca_document::DocumentState;
use inca_style::declared_window_size;

use crate::app::HostedApp;
use crate::config::{self, usable, window_size};

/// Reads the window size from the `width` and `height` that `html`, the document element,
/// declares, so the window fits its content.
///
/// A dimension `html` doesn't declare, or declares as a negative size or one too large for a
/// window, comes back as `None`. Both do when the document has no document element.
pub(super) fn content_window_size(host: &DocumentState) -> (Option<f32>, Option<f32>) {
    let Some(html) = host.tree().document_element() else {
        return (None, None);
    };
    let (width, height) = declared_window_size(host.tree(), host.style(), html);

    // A window dimension in px is always far within f32's
    // precision range. No meaningful truncation risk here.
    #[allow(clippy::cast_possible_truncation)]
    (width.map(|n| n as f32), height.map(|n| n as f32))
}

/// Resizes each window dimension to fit content the first time that
/// dimension becomes usable after the window already opened. An app that
/// mounts after the window opened (an entry still pending when the load
/// timeout passed) has nothing mounted when [`crate::app::open`] computes the initial
/// size. This catches up once the app finishes mounting.
///
/// A dimension the config fixes explicitly counts as ready right away. A
/// dimension still waiting for content keeps the window's current size.
pub(crate) fn maybe_auto_resize_to_content(app: &HostedApp, window: &mut Window) {
    let (width_done, height_done) = app.auto_resized.get();
    if width_done && height_done {
        return;
    }
    let window_config = app.window_config.as_ref();
    let content = app
        .session
        .host
        .document
        .with(|document, ()| content_window_size(document), ());
    let ready =
        |done: bool, pick: fn(&config::WindowConfig) -> Option<f32>, content: Option<f32>| {
            !done
                && (window_config.is_some_and(|w| usable(pick(w)).is_some())
                    || usable(content).is_some())
        };
    let width_ready = ready(width_done, |w| w.width, content.0);
    let height_ready = ready(height_done, |w| w.height, content.1);
    if !width_ready && !height_ready {
        return;
    }

    let (width, height) = window_size(window_config, content);
    let current = window.bounds().size;
    window.resize(Size {
        width: if width_ready {
            px(width)
        } else {
            current.width
        },
        height: if height_ready {
            px(height)
        } else {
            current.height
        },
    });
    app.auto_resized
        .set((width_done || width_ready, height_done || height_ready));
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::cell::Cell;

    use super::*;
    use gpui::{
        Bounds, TestAppContext, WindowBounds, WindowHandle, WindowOptions, prelude::*, size,
    };
    use inca_jsenv::stderr_reporter;
    use inca_node::AttributeValue;
    use inca_style::set_style;
    use rstest::rstest;

    use crate::app::start;
    use crate::config::DEFAULT_WINDOW_SIZE;
    use crate::tests::{TEST_ENTRY_PATH, load};

    /// Opens a window directly (bypassing [`open`]) so a test can hand it a
    /// chosen `window_config` and starting size.
    fn open_hosted(
        cx: &mut TestAppContext,
        window_config: Option<config::WindowConfig>,
        initial_size: (f32, f32),
    ) -> WindowHandle<HostedApp> {
        let session = load("").unwrap();
        cx.update(|cx| {
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(initial_size.0), px(initial_size.1)),
                        cx,
                    ))),
                    ..Default::default()
                },
                |_, cx| {
                    cx.new(|_| HostedApp {
                        session,
                        window_config,
                        auto_resized: Cell::new((false, false)),
                        platform_ids: std::rc::Rc::default(),
                    })
                },
            )
            .unwrap()
        })
    }

    /// Declares `width` and `height` on `html`, replacing any earlier size, which simulates
    /// content becoming available after the window already opened.
    fn mount_content(app: &HostedApp, width: f32, height: f32) {
        mount_partial(app, Some(f64::from(width)), Some(f64::from(height)));
    }

    fn bounds_size(cx: &mut TestAppContext, window: WindowHandle<HostedApp>) -> (f32, f32) {
        cx.update(|cx| {
            window
                .update(cx, |_, window, _| {
                    let bounds = window.bounds();
                    (f32::from(bounds.size.width), f32::from(bounds.size.height))
                })
                .unwrap()
        })
    }

    #[gpui::test]
    fn auto_resize_leaves_the_window_alone_until_content_becomes_usable(cx: &mut TestAppContext) {
        let window = open_hosted(cx, None, DEFAULT_WINDOW_SIZE);
        cx.run_until_parked();
        assert_eq!(bounds_size(cx, window), DEFAULT_WINDOW_SIZE);

        // Nothing mounted yet: the check runs (as it would on every
        // relay) but finds no usable content, so the window stays put.
        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });
        assert_eq!(bounds_size(cx, window), DEFAULT_WINDOW_SIZE);

        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    mount_content(app, 300.0, 150.0);
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });
        assert_eq!(bounds_size(cx, window), (300.0, 150.0));
    }

    #[gpui::test]
    fn auto_resize_keeps_an_explicit_dimension_and_fits_the_other_to_the_content(
        cx: &mut TestAppContext,
    ) {
        let window_config = config::WindowConfig {
            width: Some(500.0),
            ..config::WindowConfig::default()
        };
        let window = open_hosted(cx, Some(window_config), (500.0, DEFAULT_WINDOW_SIZE.1));
        cx.run_until_parked();

        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    mount_content(app, 300.0, 150.0);
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });

        assert_eq!(
            bounds_size(cx, window),
            (500.0, 150.0),
            concat!(
                "the configured width must win, but the never-configured height still ",
                "comes from content, matching window_size's own per-dimension precedence"
            )
        );
    }

    #[gpui::test]
    fn start_auto_resizes_content_that_mounts_only_after_it_returns(cx: &mut TestAppContext) {
        const MOUNTS_LATER: &str = r"
            Promise.resolve().then(() => {
                const n = __inca_native__;
                const style = n.createNode('style')[0].__node_id;
                const text = n.createNode('#text')[0].__node_id;
                n.setCharacterData(text, 'html { width: 300px; height: 150px }');
                n.appendChild(style, text);
                n.appendChild(n.headElement(n.documentNodeId()), style);
            });
        ";
        let window = cx.update(|cx| {
            let config = config::AppConfig::default();
            start(cx, TEST_ENTRY_PATH, MOUNTS_LATER, config, stderr_reporter()).unwrap()
        });
        cx.run_until_parked();

        assert_eq!(
            bounds_size(cx, window),
            (300.0, 150.0),
            concat!(
                "start must give its own initial drain a chance to auto-resize, ",
                "not just a later reload or relay"
            )
        );
    }

    #[gpui::test]
    fn auto_resize_never_fires_once_both_dimensions_are_configured(cx: &mut TestAppContext) {
        let window_config = config::WindowConfig {
            width: Some(500.0),
            height: Some(400.0),
            ..config::WindowConfig::default()
        };
        let window = open_hosted(cx, Some(window_config), (500.0, 400.0));
        cx.run_until_parked();

        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    mount_content(app, 300.0, 150.0);
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });

        assert_eq!(
            bounds_size(cx, window),
            (500.0, 400.0),
            "content can't change either dimension once config fixes both"
        );
    }

    #[gpui::test]
    fn auto_resize_only_ever_fires_once(cx: &mut TestAppContext) {
        let window = open_hosted(cx, None, DEFAULT_WINDOW_SIZE);
        cx.run_until_parked();

        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    mount_content(app, 300.0, 150.0);
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });
        assert_eq!(bounds_size(cx, window), (300.0, 150.0));

        // Content changes again later; the latch must stop a second resize.
        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    mount_content(app, 900.0, 700.0);
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });
        assert_eq!(bounds_size(cx, window), (300.0, 150.0));
    }

    /// Declares each given dimension on `html`.
    fn mount_partial(app: &HostedApp, width: Option<f64>, height: Option<f64>) {
        app.session.host.document.with_mut(
            |host, (width, height): (Option<f64>, Option<f64>)| {
                let content = host.tree().document_element().unwrap();
                if let Some(width) = width {
                    host.set_style_prop(content, "width", width).unwrap();
                }
                if let Some(height) = height {
                    host.set_style_prop(content, "height", height).unwrap();
                }
            },
            (width, height),
        );
    }

    #[gpui::test]
    fn auto_resize_fits_the_width_alone_when_html_sets_only_a_width(cx: &mut TestAppContext) {
        let window = open_hosted(cx, None, DEFAULT_WINDOW_SIZE);
        cx.run_until_parked();

        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    mount_partial(app, Some(300.0), None);
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });

        assert_eq!(bounds_size(cx, window), (300.0, DEFAULT_WINDOW_SIZE.1));
    }

    #[gpui::test]
    fn auto_resize_fits_the_height_alone_when_html_sets_only_a_height(cx: &mut TestAppContext) {
        let window = open_hosted(cx, None, DEFAULT_WINDOW_SIZE);
        cx.run_until_parked();

        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    mount_partial(app, None, Some(150.0));
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });

        assert_eq!(bounds_size(cx, window), (DEFAULT_WINDOW_SIZE.0, 150.0));
    }

    #[gpui::test]
    fn auto_resize_picks_up_the_second_dimension_when_it_arrives_later(cx: &mut TestAppContext) {
        let window = open_hosted(cx, None, DEFAULT_WINDOW_SIZE);
        cx.run_until_parked();

        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    mount_partial(app, Some(300.0), None);
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });
        assert_eq!(bounds_size(cx, window), (300.0, DEFAULT_WINDOW_SIZE.1));

        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    mount_content(app, 900.0, 150.0);
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });
        assert_eq!(
            bounds_size(cx, window),
            (300.0, 150.0),
            "the width fired once already, the height still has its turn"
        );
    }

    #[gpui::test]
    fn auto_resize_leaves_a_dimension_the_user_resized_while_the_other_one_fires(
        cx: &mut TestAppContext,
    ) {
        let window = open_hosted(cx, None, DEFAULT_WINDOW_SIZE);
        cx.run_until_parked();

        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    mount_partial(app, Some(300.0), None);
                    maybe_auto_resize_to_content(app, window);
                    window.resize(size(px(350.0), px(450.0)));
                    mount_content(app, 300.0, 150.0);
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });

        assert_eq!(bounds_size(cx, window), (350.0, 150.0));
    }

    #[gpui::test]
    fn auto_resize_treats_an_unusable_configured_dimension_as_not_ready(cx: &mut TestAppContext) {
        let window_config = config::WindowConfig {
            width: Some(-100.0),
            ..config::WindowConfig::default()
        };
        let window = open_hosted(cx, Some(window_config), DEFAULT_WINDOW_SIZE);
        cx.run_until_parked();

        // A configured width that no window could open at must not count
        // as ready just because it's `Some(_)`. Nothing usable exists yet.
        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });
        assert_eq!(bounds_size(cx, window), DEFAULT_WINDOW_SIZE);

        cx.update(|cx| {
            window
                .update(cx, |app, window, _| {
                    mount_content(app, 300.0, 150.0);
                    maybe_auto_resize_to_content(app, window);
                })
                .unwrap();
        });
        assert_eq!(bounds_size(cx, window), (300.0, 150.0));
    }

    /// Where [`styled`] puts its style props.
    #[derive(Clone, Copy)]
    enum On {
        Html,
        Body,
        FirstUnderBody,
    }

    /// The standard empty document with the style props `style` on the node `on` names.
    fn styled(on: On, style: &[(&str, AttributeValue)]) -> DocumentState {
        let mut tree = inca_document::new_document_tree();
        let body = tree.body_element(tree.document().unwrap()).unwrap();
        let node = match on {
            On::Html => tree.document_element().unwrap(),
            On::Body => body,
            On::FirstUnderBody => {
                let content = tree.create_node("div").unwrap();
                tree.append_child(body, content).unwrap();
                content
            }
        };
        for (key, value) in style {
            set_style(&mut tree, node, *key, value.clone()).unwrap();
        }
        DocumentState::from_tree(tree)
    }

    #[rstest]
    #[case::numbers(300.0.into(), 150.0.into(), (Some(300.0), Some(150.0)))]
    #[case::px_strings("800px".into(), "150px".into(), (Some(800.0), Some(150.0)))]
    #[case::width_alone(300.0.into(), "auto".into(), (Some(300.0), None))]
    fn content_window_size_reads_the_size_html_declares(
        #[case] width: AttributeValue,
        #[case] height: AttributeValue,
        #[case] expected: (Option<f32>, Option<f32>),
    ) {
        let host = styled(On::Html, &[("width", width), ("height", height)]);

        assert_eq!(content_window_size(&host), expected);
    }

    #[rstest]
    #[case::body(On::Body)]
    #[case::first_under_body(On::FirstUnderBody)]
    fn content_window_size_ignores_a_size_below_html(#[case] on: On) {
        let host = styled(on, &[("width", 300.0.into()), ("height", 150.0.into())]);

        assert_eq!(content_window_size(&host), (None, None));
    }

    #[rstest]
    #[case::negative_number(AttributeValue::Number(-5.0))]
    #[case::negative_px(AttributeValue::String("-5px".into()))]
    #[case::too_large_px(AttributeValue::String("1e999px".into()))]
    fn content_window_size_drops_a_negative_or_too_large_dimension(#[case] value: AttributeValue) {
        let host = styled(On::Html, &[("width", value)]);

        assert_eq!(content_window_size(&host), (None, None));
    }

    #[test]
    fn content_window_size_is_none_when_unset() {
        let host = styled(On::Html, &[]);

        assert_eq!(content_window_size(&host), (None, None));
    }

    #[test]
    fn content_window_size_is_none_without_a_document_element() {
        let mut tree = inca_document::new_document_tree();
        let document = tree.document().unwrap();
        let html = tree.document_element().unwrap();
        tree.remove_child(document, html).unwrap();

        assert_eq!(
            content_window_size(&DocumentState::from_tree(tree)),
            (None, None)
        );
    }
}
