// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The box and the client size a script reads from the frame the window drew.

#![allow(clippy::unwrap_used)]

use crate::support::scroll::*;
use inca_test_macros::gpui_cases;

fn layout_read(scene: &Scene, node: NodeId) -> Vec<f64> {
    scene
        .engine
        .eval(&format!("__inca_native__.layoutOf({node})"))
        .unwrap()
}

#[gpui::test]
fn the_rect_a_script_reads_is_the_bounds_the_node_was_drawn_at(cx: &mut TestAppContext) {
    let (host, container) = styled_container(&[
        ("width", "80px"),
        ("height", "60px"),
        ("margin_left", "20px"),
    ]);
    let scene = Scene::new(cx, host, "");

    let drawn = scene.host.cells.window.with(
        |window, container| window.layout_of(container).unwrap().bounds,
        container,
    );

    let rect: Vec<f64> = scene
        .engine
        .eval(&format!(
            r"
            const rect = __inca_native__.nodeHandle({container})[0].getBoundingClientRect();
            [rect.x, rect.y, rect.width, rect.height];
            "
        ))
        .unwrap();
    assert_eq!(
        rect,
        [
            f64::from(f32::from(drawn.origin.x)),
            f64::from(f32::from(drawn.origin.y)),
            f64::from(f32::from(drawn.size.width)),
            f64::from(f32::from(drawn.size.height)),
        ]
    );
}

#[gpui_cases]
#[gpui::test]
#[case::classic(Scrollbars::Classic, 15.0)]
#[case::overlay(Scrollbars::Overlay, 0.0)]
fn a_scroll_box_reports_the_client_width_its_scrollbars_leave(
    cx: &mut TestAppContext,
    #[case] mode: Scrollbars,
    #[case] gutter: f64,
) {
    let (host, [container, _]) = one_container();
    host.document.with_mut(
        |document, container| {
            document
                .set_style_prop(container, "border_width", 4.0)
                .unwrap();
        },
        container,
    );
    let scene = Scene::in_mode(cx, host, "", mode);

    let boxed = layout_read(&scene, container);
    let client_width: f64 = scene
        .engine
        .eval(&format!(
            "__inca_native__.nodeHandle({container})[0].clientWidth"
        ))
        .unwrap();

    assert_eq!(boxed[7], gutter);
    assert_eq!(client_width, boxed[2] - 2.0 * 4.0 - gutter);
}

#[gpui::test]
fn the_scroll_height_of_a_box_grows_with_an_appended_child(cx: &mut TestAppContext) {
    let (host, [container, _]) = one_container();
    let mut scene = Scene::new(cx, host, "");
    let read = format!("__inca_native__.nodeHandle({container})[0].scrollHeight");
    assert_eq!(scene.engine.eval::<f64>(&read).unwrap(), 300.0);

    scene.js(&format!(
        r"
        const added = __inca_native__.createNode('div')[0].__node_id;
        __inca_native__.setStyle(added, 'height', 100);
        __inca_native__.appendChild({container}, added);
        "
    ));
    scene.draw();

    assert_eq!(scene.engine.eval::<f64>(&read).unwrap(), 400.0);
}
