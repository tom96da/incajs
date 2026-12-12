// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::support::scroll::*;
use inca_test_macros::gpui_cases;

#[gpui::test]
fn prevent_default_from_a_capture_listener_of_the_container_cancels_the_scroll(
    cx: &mut TestAppContext,
) {
    let (host, [container, child]) = one_container();
    let js = [
        listen(container, "wheel", CONTAINER_PREVENT, true, false),
        on_wheel(child, SECOND),
    ]
    .concat();
    let mut scene = Scene::new(cx, host, &js);
    scene.wheel(-50.);
    assert_eq!(scene.ran(), r#"["container","second"]"#);
    assert_eq!(scene.offset(container).y, px(0.));
}

#[gpui::test]
fn a_script_offset_past_the_end_still_lets_the_ancestor_scroll(cx: &mut TestAppContext) {
    let (host, [outer, inner, ..]) = nested_containers();
    let mut scene = Scene::new(cx, host, "");
    // No draw between the script offset and the wheel, so the offset is unclamped.
    scene.js(&format!("__inca_native__.scrollNode({inner}, null, 999)"));
    scene.cx.simulate_event(ScrollEvent {
        position: point(px(10.), px(10.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-50.))),
        ..Default::default()
    });
    scene.cx.run_until_parked();
    assert_eq!(scene.offset(outer).y, px(-50.));
}

#[gpui::test]
fn prevent_default_from_the_inner_container_cancels_both_scrolls(cx: &mut TestAppContext) {
    let (host, [outer, inner, ..]) = nested_containers();
    let js = on_wheel(inner, CHILD_PREVENT);
    let mut scene = Scene::new(cx, host, &js);
    scene.wheel(-50.);
    scene.wheel(-250.);
    assert_eq!(scene.offset(inner).y, px(0.));
    assert_eq!(scene.offset(outer).y, px(0.));
}

#[gpui::test]
fn stop_propagation_from_the_container_itself_keeps_its_other_listeners(cx: &mut TestAppContext) {
    let (host, [container, _]) = one_container();
    let js = [
        on_wheel(container, CONTAINER_STOP),
        on_wheel(container, SECOND),
    ]
    .concat();
    let mut scene = Scene::new(cx, host, &js);
    scene.wheel(-50.);
    assert_eq!(scene.ran(), r#"["container","second"]"#);
    assert_eq!(scene.offset(container).y, px(-50.));
}

#[gpui::test]
fn stop_immediate_propagation_from_a_child_still_scrolls(cx: &mut TestAppContext) {
    let (host, [container, child]) = one_container();
    let js = [
        on_wheel(container, CONTAINER),
        on_wheel(child, IMMEDIATE),
        on_wheel(child, SECOND),
    ]
    .concat();
    let mut scene = Scene::new(cx, host, &js);
    scene.wheel(-50.);
    assert_eq!(scene.ran(), r#"["immediate"]"#);
    assert_eq!(scene.offset(container).y, px(-50.));
}

#[gpui::test]
fn a_stopped_wheel_does_not_silence_the_next_one(cx: &mut TestAppContext) {
    let (host, [container, child]) = one_container();
    let js = [
        on_wheel(container, CONTAINER),
        on_wheel(child, CHILD_STOP_FLAG),
    ]
    .concat();
    let mut scene = Scene::new(cx, host, &js);
    scene.js("globalThis.stop = true;");
    scene.wheel(-10.);
    scene.js("globalThis.stop = false;");
    scene.wheel(-10.);
    assert_eq!(scene.ran(), r#"["child","child","container"]"#);
    assert_eq!(scene.offset(container).y, px(-20.));
}

#[gpui::test]
fn a_wheel_after_a_prevented_one_scrolls_again(cx: &mut TestAppContext) {
    let (host, [container, _]) = one_container();
    let js = on_wheel(container, PREVENT_FLAG);
    let mut scene = Scene::new(cx, host, &js);
    scene.js("globalThis.prevent = true;");
    scene.wheel(-50.);
    assert_eq!(scene.offset(container).y, px(0.));

    scene.js("globalThis.prevent = false;");
    scene.wheel(-50.);
    assert_eq!(scene.offset(container).y, px(-50.));
}

#[gpui::test]
fn a_throw_after_stop_propagation_still_stops_ancestors_and_scrolls(cx: &mut TestAppContext) {
    let (host, [container, child]) = one_container();
    let js = [on_wheel(container, CONTAINER), on_wheel(child, CHILD_THROW)].concat();
    let mut scene = Scene::new(cx, host, &js);
    scene.js("globalThis.stop = true;");
    scene.wheel(-50.);
    assert_eq!(scene.ran(), r#"["child"]"#);
    assert_eq!(scene.offset(container).y, px(-50.));
    assert_eq!(scene.reported.borrow().len(), 1);
    assert_eq!(scene.reported.borrow()[0].message(), "Error: boom");

    scene.js("globalThis.stop = false;");
    scene.wheel(-50.);
    assert_eq!(scene.ran(), r#"["child","child","container"]"#);
    assert_eq!(scene.offset(container).y, px(-100.));
    assert_eq!(scene.reported.borrow().len(), 1);
}

/// Records only.
const CONTAINER: &str = "() => { ran.push('container'); }";
/// Prevents default.
const CHILD_PREVENT: &str = "(e) => { ran.push('child'); e.preventDefault(); }";
/// Prevents default.
const CONTAINER_PREVENT: &str = "(e) => { ran.push('container'); e.preventDefault(); }";
/// A second listener on the same node.
const SECOND: &str = "() => { ran.push('second'); }";
/// Stops immediately.
const IMMEDIATE: &str = "(e) => { ran.push('immediate'); e.stopImmediatePropagation(); }";
/// Stops propagation.
const CONTAINER_STOP: &str = "(e) => { ran.push('container'); e.stopPropagation(); }";
/// Prevents default while `globalThis.prevent` is set.
const PREVENT_FLAG: &str =
    "(e) => { ran.push('prevent'); if (globalThis.prevent) e.preventDefault(); }";
/// Stops propagation while `globalThis.stop` is set.
const CHILD_STOP_FLAG: &str =
    "(e) => { ran.push('child'); if (globalThis.stop) e.stopPropagation(); }";
/// Stops propagation, then throws, while `globalThis.stop` is set.
const CHILD_THROW: &str = r"(e) => {
    ran.push('child');
    if (globalThis.stop) { e.stopPropagation(); throw new Error('boom'); }
}";

/// A plain `root` under `body` holds `outer`, which scrolls 200px over `inner`, which scrolls
/// 200px over a 300px child. A filler takes the rest of `outer`. `html` has `overflow: hidden`,
/// so the viewport takes no wheel step. Returns the rig with `[root, outer, inner]`.
fn scrollers_below_a_plain_root() -> (Rig, [NodeId; 3]) {
    let mut host = Rig::default();
    style_html(&host, "overflow", "hidden");
    let root = add_div(&mut host, None, 100.0, false);
    let outer = add_div(&mut host, Some(root), 100.0, true);
    let inner = add_div(&mut host, Some(outer), 100.0, true);
    add_div(&mut host, Some(inner), 300.0, false);
    add_div(&mut host, Some(outer), 200.0, false);
    (host, [root, outer, inner])
}

/// Which container of [`scrollers_below_a_plain_root`] a case names.
#[derive(Clone, Copy)]
enum Scroller {
    Root = 0,
    Outer = 1,
    Inner = 2,
}

#[gpui_cases]
#[gpui::test]
#[case::outer_container(Scroller::Outer, 20, -20.0, 0.0)]
#[case::inner_container(Scroller::Inner, 20, 0.0, -20.0)]
fn a_prevented_listeners_scroll_write_to_a_container_stays(
    cx: &mut TestAppContext,
    written: Scroller,
    top: u32,
    outer_offset: f32,
    inner_offset: f32,
) {
    let (host, ids) = scrollers_below_a_plain_root();
    let [root, outer, inner] = ids;
    let written = ids[written as usize];
    let js = on_wheel(
        root,
        &format!(
            r"
            (e) => {{
                e.preventDefault();
                __inca_native__.scrollNode({written}, null, {top});
            }}
            "
        ),
    );
    let mut scene = Scene::new(cx, host, &js);

    scene.wheel(-30.);

    assert_eq!(scene.offset(outer).y, px(outer_offset));
    assert_eq!(scene.offset(inner).y, px(inner_offset));
}

#[gpui::test]
fn the_wheel_step_adds_to_an_unprevented_listeners_write_to_the_inner_container(
    cx: &mut TestAppContext,
) {
    let (host, [root, _, inner]) = scrollers_below_a_plain_root();
    let js = on_wheel(
        root,
        &format!(
            r"
            () => {{
                __inca_native__.scrollNode({inner}, null, 20);
            }}
            "
        ),
    );
    let mut scene = Scene::new(cx, host, &js);

    scene.wheel(-30.);

    assert_eq!(scene.offset(inner).y, px(-50.));
}

/// `html` with `overflow-y: scroll` over a `body` that holds `children`, so the 100px viewport
/// scrolls over them. Returns the rig with `html`.
fn scrolling_html(children: &[f64]) -> (Rig, NodeId) {
    page(&[("overflow_y", "scroll")], children)
}

/// The viewport scrolls 300px over two children, 300px and 100px tall. Returns the rig with
/// `html`.
fn scrolling_root() -> (Rig, NodeId) {
    scrolling_html(&[300.0, 100.0])
}

/// JS that writes `top` to the vertical offset of `node` from a wheel listener on `on`, after
/// `before`.
fn write_on_wheel(on: NodeId, before: &str, node: NodeId, top: u32) -> String {
    on_wheel(
        on,
        &format!(
            r"
            (e) => {{
                {before}
                __inca_native__.scrollNode({node}, null, {top});
            }}
            "
        ),
    )
}

#[gpui::test]
fn a_prevented_listeners_scroll_write_to_the_top_element_stays(cx: &mut TestAppContext) {
    let (host, root) = scrolling_root();
    let js = write_on_wheel(root, "e.preventDefault();", root, 20);
    let mut scene = Scene::new(cx, host, &js);

    scene.wheel(-30.);

    assert_eq!(scene.offset(root).y, px(-20.));
}

#[gpui::test]
fn the_wheel_step_adds_to_an_unprevented_listeners_write_to_the_top_element(
    cx: &mut TestAppContext,
) {
    let (host, root) = scrolling_root();
    let js = write_on_wheel(root, "", root, 20);
    let mut scene = Scene::new(cx, host, &js);

    scene.wheel(-30.);

    assert_eq!(scene.offset(root).y, px(-50.));
}

/// The viewport scrolls 200px over `inner`, which scrolls 200px over a 300px child, and over a
/// 200px filler. Returns the rig with `[html, inner]`.
fn scrolling_root_over_a_scroller() -> (Rig, [NodeId; 2]) {
    let (mut host, root) = scrolling_html(&[]);
    let inner = add_div(&mut host, None, 100.0, true);
    add_div(&mut host, Some(inner), 300.0, false);
    add_div(&mut host, None, 200.0, false);
    (host, [root, inner])
}

#[gpui::test]
fn an_unprevented_root_write_stays_when_an_inner_container_takes_the_step(cx: &mut TestAppContext) {
    let (host, [root, inner]) = scrolling_root_over_a_scroller();
    let js = write_on_wheel(root, "", root, 20);
    let mut scene = Scene::new(cx, host, &js);

    scene.wheel(-30.);

    assert_eq!(scene.offset(root).y, px(-20.));
    assert_eq!(scene.offset(inner).y, px(-30.));
}

#[gpui::test]
fn a_script_write_to_an_inert_root_stays(cx: &mut TestAppContext) {
    let (host, root) = scrolling_root();
    host.document
        .borrow_mut()
        .set_attribute(root, "inert", true)
        .unwrap();
    let js = write_on_wheel(root, "", root, 20);
    let mut scene = Scene::new(cx, host, &js);

    scene.wheel(-30.);

    assert_eq!(scene.offset(root).y, px(-20.));
}

#[gpui_cases]
#[gpui::test]
#[case::prevented("e.preventDefault();", -20.0)]
#[case::unprevented("", -50.0)]
fn a_capture_listeners_write_to_the_inner_container_keeps_the_write(
    cx: &mut TestAppContext,
    prevent: &str,
    expected: f32,
) {
    let (host, [_, outer, inner]) = scrollers_below_a_plain_root();
    let js = listen(
        inner,
        "wheel",
        &format!(
            r"
            (e) => {{
                {prevent}
                __inca_native__.scrollNode({inner}, null, 20);
            }}
            "
        ),
        true,
        false,
    );
    let mut scene = Scene::new(cx, host, &js);

    scene.wheel(-30.);

    assert_eq!(scene.offset(inner).y, px(expected));
    assert_eq!(scene.offset(outer).y, px(0.));
}

/// Scrolls the inner container to its end, then the outer one to its end.
fn scroll_to_the_ends(scene: &mut Scene) {
    scene.wheel(-200.);
    scene.wheel(-200.);
}

#[gpui_cases]
#[gpui::test]
#[case::on_inner(Scroller::Inner)]
#[case::on_root(Scroller::Root)]
fn a_listeners_write_to_the_inner_end_sends_the_step_to_the_outer(
    cx: &mut TestAppContext,
    on: Scroller,
) {
    let (host, ids) = scrollers_below_a_plain_root();
    let [_, outer, inner] = ids;
    let js = write_on_wheel(ids[on as usize], "", inner, 200);
    let mut scene = Scene::new(cx, host, &js);

    scene.wheel(-30.);

    assert_eq!(scene.offset(inner).y, px(-200.));
    assert_eq!(scene.offset(outer).y, px(-30.));
}

#[gpui_cases]
#[gpui::test]
#[case::to_the_start(0, -30.0)]
#[case::near_the_end(180, -200.0)]
fn an_inner_container_a_listener_moves_off_its_end_takes_the_step(
    cx: &mut TestAppContext,
    top: u32,
    inner_offset: f32,
) {
    let (host, [root, outer, inner]) = scrollers_below_a_plain_root();
    let js = write_on_wheel(root, "if (!globalThis.write) return;", inner, top);
    let mut scene = Scene::new(cx, host, &js);
    scene.wheel(-200.);
    scene.js("globalThis.write = true;");

    scene.wheel(-30.);

    assert_eq!(scene.offset(inner).y, px(inner_offset));
    assert_eq!(scene.offset(outer).y, px(0.));
}

#[gpui_cases]
#[gpui::test]
#[case::removed("__inca_native__.removeChild(OUTER, INNER);")]
#[case::display_none("__inca_native__.setStyle(INNER, 'display', 'none');")]
#[case::hidden_attribute("__inca_native__.setAttribute(INNER, 'hidden', true);")]
#[case::inert("__inca_native__.setAttribute(INNER, 'inert', true);")]
#[case::overflow_hidden(
    "__inca_native__.setStyle(INNER, 'overflow_x', 'hidden'); __inca_native__.setStyle(INNER, 'overflow_y', 'hidden');"
)]
fn a_listener_that_drops_the_inner_container_sends_the_step_to_the_outer(
    cx: &mut TestAppContext,
    drop: &str,
) {
    let (host, [root, outer, inner]) = scrollers_below_a_plain_root();
    let drop = drop
        .replace("OUTER", &outer.to_string())
        .replace("INNER", &inner.to_string());
    let js = on_wheel(
        root,
        &format!(
            r"
            () => {{
                {drop}
            }}
            "
        ),
    );
    let mut scene = Scene::new(cx, host, &js);

    scene.wheel(-30.);

    assert_eq!(scene.offset(inner).y, px(0.));
    assert_eq!(scene.offset(outer).y, px(-30.));
}

#[gpui::test]
fn an_outer_container_a_listener_moves_off_its_end_takes_the_step(cx: &mut TestAppContext) {
    let (host, [root, outer, inner]) = scrollers_below_a_plain_root();
    let js = write_on_wheel(root, "if (!globalThis.write) return;", outer, 0);
    let mut scene = Scene::new(cx, host, &js);
    scroll_to_the_ends(&mut scene);
    scene.js("globalThis.write = true;");

    scene.wheel(-30.);

    assert_eq!(scene.offset(inner).y, px(-200.));
    assert_eq!(scene.offset(outer).y, px(-30.));
}

#[gpui::test]
fn the_root_skips_a_step_an_inner_container_could_take_before_listeners(cx: &mut TestAppContext) {
    let (host, [root, inner]) = scrolling_root_over_a_scroller();
    let js = write_on_wheel(root, "", inner, 200);
    let mut scene = Scene::new(cx, host, &js);

    scene.wheel(-30.);

    assert_eq!(scene.offset(root).y, px(0.));
}

/// The viewport scrolls 200px over `middle`, which scrolls 200px over `inner`, which scrolls
/// 200px over a 300px child. Fillers take the rest of `middle` and of the viewport. Returns the
/// rig with `[html, middle]`.
fn two_scrollers_in_a_scrolling_root() -> (Rig, [NodeId; 2]) {
    let (mut host, root) = scrolling_html(&[]);
    let middle = add_div(&mut host, None, 100.0, true);
    let inner = add_div(&mut host, Some(middle), 100.0, true);
    add_div(&mut host, Some(inner), 300.0, false);
    add_div(&mut host, Some(middle), 200.0, false);
    add_div(&mut host, None, 200.0, false);
    (host, [root, middle])
}

#[gpui::test]
fn the_root_skips_a_step_that_one_of_two_inner_containers_could_take(cx: &mut TestAppContext) {
    let (host, [root, middle]) = two_scrollers_in_a_scrolling_root();
    let js = write_on_wheel(root, "if (!globalThis.write) return;", middle, 200);
    let mut scene = Scene::new(cx, host, &js);
    scene.wheel(-200.);
    scene.js("globalThis.write = true;");

    scene.wheel(-30.);

    assert_eq!(scene.offset(root).y, px(0.));
}

#[gpui::test]
fn an_inner_container_a_listener_moves_off_its_end_beats_the_root(cx: &mut TestAppContext) {
    let (host, [root, inner]) = scrolling_root_over_a_scroller();
    let js = write_on_wheel(root, "if (!globalThis.write) return;", inner, 0);
    let mut scene = Scene::new(cx, host, &js);
    scene.wheel(-200.);
    scene.js("globalThis.write = true;");

    scene.wheel(-30.);

    assert_eq!(scene.offset(inner).y, px(-30.));
    assert_eq!(scene.offset(root).y, px(0.));
}

fn body_of(host: &Rig) -> NodeId {
    wiring::body(&host.document.borrow())
}

#[gpui::test]
fn a_wheel_over_content_taller_than_the_window_scrolls_the_viewport(cx: &mut TestAppContext) {
    let (host, html) = page(&[], &[300.0]);
    let mut scene = Scene::new(cx, host, "");
    scene.wheel(-50.);
    assert_eq!(scene.offset(html).y, px(-50.));
}

#[gpui::test]
fn an_html_that_declares_a_height_scrolls_over_the_window(cx: &mut TestAppContext) {
    let (host, html) = page(&[("height", "50px")], &[300.0]);
    let mut scene = Scene::new(cx, host, "");
    scene.wheel(-500.);
    assert_eq!(scene.offset(html).y, px(-200.));
}

#[gpui_cases]
#[gpui::test]
#[case::html_hidden(top, "hidden")]
#[case::html_clip(top, "clip")]
#[case::body_hidden(body_of, "hidden")]
#[case::body_clip(body_of, "clip")]
fn an_overflow_that_does_not_scroll_keeps_the_viewport_from_the_wheel(
    cx: &mut TestAppContext,
    styled: fn(&Rig) -> NodeId,
    overflow: &str,
) {
    let (host, html) = page(&[], &[300.0]);
    let node = styled(&host);
    host.document
        .borrow_mut()
        .set_style_prop(node, "overflow", overflow)
        .unwrap();
    let mut scene = Scene::new(cx, host, "");
    scene.wheel(-50.);
    assert_eq!(scene.offset(html).y, px(0.));
}

#[gpui::test]
fn the_viewport_takes_the_wheel_once_an_inner_container_is_at_its_end(cx: &mut TestAppContext) {
    let (host, [html, inner]) = scrolling_root_over_a_scroller();
    let mut scene = Scene::new(cx, host, "");
    scene.wheel(-200.);
    assert_eq!(
        (scene.offset(inner).y, scene.offset(html).y),
        (px(-200.), px(0.))
    );
    scene.wheel(-30.);
    assert_eq!(
        (scene.offset(inner).y, scene.offset(html).y),
        (px(-200.), px(-30.))
    );
}

#[gpui::test]
fn a_horizontal_wheel_step_reports_delta_x_with_pixel_mode(cx: &mut TestAppContext) {
    let (host, [_, child]) = one_container();
    let js = on_wheel(
        child,
        "(e) => ran.push(`${e.deltaX}:${e.deltaY}:${e.deltaMode}`)",
    );
    let mut scene = Scene::new(cx, host, &js);

    scene.wheel_delta(10., ScrollDelta::Pixels(point(px(-25.), px(0.))));

    assert_eq!(scene.ran(), r#"["25:0:0"]"#);
}
