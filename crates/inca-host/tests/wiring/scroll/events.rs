// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::support::scroll::*;
use inca_test_macros::gpui_cases;

#[gpui::test]
fn a_script_offset_set_before_the_first_draw_is_applied(cx: &mut TestAppContext) {
    let (host, [container, _]) = one_container();
    let scene = Scene::with_bindings(
        cx,
        host,
        "",
        &format!("__inca_native__.scrollNode({container}, null, 40)"),
    );
    assert_eq!(scene.offset(container).y, px(-40.));
    assert_eq!(scroll_of(&scene, container), [0., 40., 0., 200.]);
}

#[gpui::test]
fn a_hidden_container_takes_a_script_offset(cx: &mut TestAppContext) {
    let (host, container) = styled_container(&[("overflow", "hidden")]);
    let scene = Scene::with_bindings(
        cx,
        host,
        "",
        &format!("__inca_native__.scrollNode({container}, 30, 40)"),
    );
    assert_eq!(scene.offset(container), point(px(-30.), px(-40.)));
    assert_eq!(scroll_of(&scene, container), [30., 40., 200., 200.]);
}

#[gpui::test]
fn the_getter_clamps_to_the_last_frames_range(cx: &mut TestAppContext) {
    let (host, [container, _]) = one_container();
    let scene = Scene::new(cx, host, "");
    scene.js(&format!(
        "__inca_native__.scrollNode({container}, null, 999)"
    ));
    assert_eq!(scroll_of(&scene, container), [0., 200., 0., 200.]);
}

#[gpui::test]
fn a_node_with_visible_overflow_ignores_a_script_offset(cx: &mut TestAppContext) {
    let (host, container) = styled_container(&[]);
    let scene = Scene::with_bindings(
        cx,
        host,
        "",
        &format!("__inca_native__.scrollNode({container}, 30, 40)"),
    );
    assert_eq!(scene.offset(container), point(px(0.), px(0.)));
    assert!(
        scene
            .engine
            .eval::<bool>(&format!("__inca_native__.scrollOf({container}) === null"))
            .unwrap()
    );
}

#[gpui::test]
fn a_wheel_scroll_fires_scroll_once_at_the_container(cx: &mut TestAppContext) {
    let record = r"
        (e) => {
            ran.push('scroll:' + e.target + ':' + e.currentTarget + ':' + e.bubbles);
        }
    ";
    let (host, [_, container]) = parented_container();
    let js = [
        listen(container, "scroll", record, false, false),
        listen_window("scroll", record, false),
    ]
    .concat();
    let mut scene = Scene::new(cx, host, &js);
    scene.wheel(-50.);
    assert_eq!(
        scene.ran(),
        format!(r#"["scroll:{container}:{container}:false"]"#)
    );
}

/// The record [`record_scroll`] makes of one `scroll` at `node`.
fn fired_once(node: NodeId) -> String {
    format!(r#"["scroll:{node}:false"]"#)
}

#[gpui::test]
fn a_script_offset_before_the_first_draw_fires_once_after_it(cx: &mut TestAppContext) {
    let (host, [_, container]) = parented_container();
    let mut scene = Scene::with_bindings(
        cx,
        host,
        &record_scroll(container),
        &format!("__inca_native__.scrollNode({container}, null, 40)"),
    );
    scene.frame();
    scene.frame();
    assert_eq!(scene.ran(), fired_once(container));
}

#[gpui::test]
fn a_scroll_written_by_a_selectionchange_listener_fires_scroll(cx: &mut TestAppContext) {
    let (host, [_, container]) = parented_container();
    let setup = format!(
        r"
        globalThis.input = __inca_native__.createNode('input')[0];
        __inca_native__.holdNode(input.__node_id);
        input.value = 'abc';
        input.setSelectionRange(0, 0);
        __inca_test_listen__(input.__node_id, 'selectionchange', () => {{
            __inca_native__.scrollNode({container}, null, 40);
        }});
        "
    );
    let mut scene = Scene::new(cx, host, &record_scroll(container));
    scene.js(&setup);
    scene.frame();
    scene.cx.run_until_parked();
    assert_eq!(scene.ran(), fired_once(container));
}

#[gpui::test]
fn removing_the_listener_between_frames_fires_nothing(cx: &mut TestAppContext) {
    let (host, [_, container]) = parented_container();
    let mut scene = Scene::new(cx, host, &record_scroll(container));
    scene.wheel(-50.);
    let target = inca_document::EventTargetId::Node(container);
    let removed = scene.host.document.with_mut(
        |document, target| {
            let id = document.listeners().listeners_for(target, "scroll")[0].callback;
            document.remove_listener(target, "scroll", id).is_some()
        },
        target,
    );
    assert!(removed);
    scene.wheel(-20.);
    assert_eq!(scene.ran(), fired_once(container));
}

#[gpui::test]
fn destroying_the_container_between_frames_fires_nothing(cx: &mut TestAppContext) {
    let (host, [_, container]) = parented_container();
    let mut scene = Scene::new(cx, host, &record_scroll(container));
    scene.wheel(-50.);
    let stale = scene.dispatcher.scroll_handle(container).unwrap();
    scene.js(&format!("__inca_native__.destroyNode({container})"));
    stale.set_offset(point(px(0.), px(-30.)));
    scene.frame();
    assert_eq!(scene.ran(), fired_once(container));
}

#[gpui::test]
fn a_script_write_fires_scroll_once(cx: &mut TestAppContext) {
    let (host, [_, container]) = parented_container();
    let mut scene = Scene::new(cx, host, &record_scroll(container));
    scene.js(&format!(
        "__inca_native__.scrollNode({container}, null, 40)"
    ));
    scene.cx.update(|window, _| window.refresh());
    scene.cx.run_until_parked();
    scene.frame();
    scene.frame();
    assert_eq!(scene.ran(), fired_once(container));
}

#[gpui::test]
fn no_scroll_fires_while_the_offset_is_unchanged(cx: &mut TestAppContext) {
    let (host, [_, container]) = parented_container();
    let mut scene = Scene::new(cx, host, &record_scroll(container));
    let write = format!("__inca_native__.scrollNode({container}, null, 50)");
    scene.js(&write);
    scene.frame();
    scene.js(&write);
    scene.frame();
    scene.frame();
    assert_eq!(scene.ran(), fired_once(container));
}

#[gpui::test]
fn a_scroll_past_the_end_fires_for_the_clamped_offset_once(cx: &mut TestAppContext) {
    let (host, [_, container]) = parented_container();
    let mut scene = Scene::new(cx, host, &record_scroll(container));
    scene.js(&format!(
        "__inca_native__.scrollNode({container}, null, 999)"
    ));
    scene.frame();
    scene.frame();
    scene.js(&format!(
        "__inca_native__.scrollNode({container}, null, 200)"
    ));
    scene.frame();
    assert_eq!(scene.ran(), fired_once(container));
}

#[gpui::test]
fn a_listener_added_later_sees_only_the_scrolling_after_it_was_added(cx: &mut TestAppContext) {
    let (host, [container, _]) = one_container();
    let mut scene = Scene::new(cx, host, "");
    scene.wheel(-50.);
    assert_eq!(scene.ran(), "[]");
    scene.js(&record_scroll(container));
    scene.frame();
    assert_eq!(
        scene.ran(),
        "[]",
        "the offset moved before the listener existed"
    );
    scene.wheel(-20.);
    assert_eq!(scene.ran(), fired_once(container));
}

#[gpui::test]
fn an_ancestor_capture_listener_sees_a_listenerless_container_scroll_once(cx: &mut TestAppContext) {
    let record = "(e) => { ran.push('capture:' + e.target + ':' + e.eventPhase); }";
    let (host, [root, container]) = parented_container();
    let js = listen(root, "scroll", record, true, false);
    let mut scene = Scene::new(cx, host, &js);
    scene.wheel(-50.);
    assert_eq!(scene.ran(), format!(r#"["capture:{container}:1"]"#));
    scene.wheel(-20.);
    assert_eq!(
        scene.ran(),
        format!(r#"["capture:{container}:1","capture:{container}:1"]"#)
    );
}

#[gpui::test]
fn a_scroll_no_listener_reaches_runs_no_js(cx: &mut TestAppContext) {
    let (host, [container, _]) = one_container();
    let mut scene = Scene::new(cx, host, "");
    // Counts each call of the targets hook, which only a walk that reaches
    // a listener makes.
    scene.js(r"
        globalThis.reads = 0;
        globalThis.__inca_targets__ = (ids) => {
            globalThis.reads++;
            return ids;
        };
        ");
    scene.wheel(-50.);
    assert_eq!(scene.offset(container).y, px(-50.));
    assert_eq!(scene.engine.eval::<i32>("globalThis.reads").unwrap(), 0);
}

#[gpui::test]
fn scroll_stops_at_the_listening_container(cx: &mut TestAppContext) {
    let (host, [root, container]) = parented_container();
    let js = [record_scroll(container), record_parent(root)].concat();
    let mut scene = Scene::new(cx, host, &js);
    scene.wheel(-50.);
    assert_eq!(scene.ran(), fired_once(container));
}

#[gpui::test]
fn a_node_appended_in_the_same_tick_scrolls_into_view_once_it_has_a_box(cx: &mut TestAppContext) {
    let (host, [container, _]) = one_container();
    let mut scene = Scene::with_bindings(cx, host, "", "");
    scene.js(&format!(
        r"
        const n = __inca_native__;
        const node = n.createNode('div')[0].__node_id;
        n.setStyle(node, 'width', 100);
        n.setStyle(node, 'height', 50);
        n.appendChild({container}, node);
        n.scrollIntoViewNode(node, 'start', 'nearest');
        "
    ));
    assert_eq!(scene.offset(container).y, px(0.));

    scene.draw();
    scene.draw();

    assert_eq!(scene.offset(container).y, px(-250.));
}

#[gpui::test]
fn a_scroll_listener_run_requests_the_next_frame(cx: &mut TestAppContext) {
    let (host, [_, container]) = parented_container();
    let mut scene = Scene::with_bindings(
        cx,
        host,
        &record_scroll(container),
        &format!("__inca_native__.scrollNode({container}, null, 40)"),
    );
    scene.frame();
    let frames = scene.cx.update(gpui::Window::simulate_next_frame);
    assert_eq!(scene.ran(), fired_once(container));
    assert!(frames > 0);
}

#[gpui::test]
fn a_script_offset_then_a_reveal_in_the_same_tick_lands_on_the_item(cx: &mut TestAppContext) {
    let mut host = Rig::default();
    let container = add_div(&mut host, None, 100.0, true);
    add_div(&mut host, Some(container), 200.0, false);
    let item = add_div(&mut host, Some(container), 50.0, false);
    add_div(&mut host, Some(container), 300.0, false);
    let scene = Scene::new(cx, host, "");
    scene.js(&format!(
        r"
        __inca_native__.scrollNode({container}, null, 100);
        __inca_native__.scrollIntoViewNode({item}, 'start', 'nearest');
        "
    ));
    assert_eq!(scene.offset(container).y, px(-200.));
}

fn scroll_of(scene: &Scene, node: NodeId) -> Vec<f64> {
    scene
        .engine
        .eval(&format!("__inca_native__.scrollOf({node})"))
        .unwrap()
}

/// JS recording `scroll` at `node`.
fn record_scroll(node: NodeId) -> String {
    let record = "(e) => { ran.push('scroll:' + e.target + ':' + e.bubbles); }";
    listen(node, "scroll", record, false, false)
}

/// JS recording a `scroll` that reaches `parent`, the parent of the container.
fn record_parent(parent: NodeId) -> String {
    listen(
        parent,
        "scroll",
        "() => { ran.push('parent'); }",
        false,
        false,
    )
}

/// A scrolling container under a plain `parent` under `body`. Returns the rig with
/// `[parent, container]`.
fn parented_container() -> (Rig, [NodeId; 2]) {
    let mut host = Rig::default();
    let root = add_div(&mut host, None, 100.0, false);
    let container = add_div(&mut host, Some(root), 100.0, true);
    add_div(&mut host, Some(container), 300.0, false);
    (host, [root, container])
}

#[gpui::test]
fn dragging_a_thumb_fires_one_scroll_at_the_container(cx: &mut TestAppContext) {
    let (host, container) = styled_container(&[("overflow_x", "hidden"), ("overflow_y", "scroll")]);
    let mut scene = Scene::in_mode(cx, host, &record_scroll(container), Scrollbars::Classic);
    let none = gpui::Modifiers::none();
    scene
        .cx
        .simulate_mouse_down(point(px(92.), px(10.)), gpui::MouseButton::Left, none);
    scene
        .cx
        .simulate_mouse_move(point(px(92.), px(30.)), gpui::MouseButton::Left, none);
    scene.frame();
    scene.frame();
    assert_eq!(scene.ran(), fired_once(container));
}

/// A node with `overflow: scroll`, the global `n`, and its id.
fn scroller() -> (Rc<inca_jsenv::Engine>, Rig, u32) {
    let host = Rig::default();
    let engine = host.engine();
    let node: u32 = engine
        .eval("globalThis.n = __inca_native__.createNode('div')[0].__node_id")
        .unwrap();
    engine
        .eval::<()>("__inca_native__.setStyle(n, 'overflow', 'scroll')")
        .unwrap();
    (engine, host, node)
}

fn offset(host: &Rig, node: u32) -> (f32, f32) {
    let offset = host
        .cells
        .window
        .with(|window, node| window.scroll_handle(node).offset(), node);
    (f32::from(offset.x), f32::from(offset.y))
}

#[test]
fn scroll_node_writes_only_the_given_axes_negated() {
    let (engine, host, node) = scroller();

    engine
        .eval::<()>("__inca_native__.scrollNode(n, 5, 7)")
        .unwrap();
    assert_eq!(offset(&host, node), (-5., -7.));
    engine
        .eval::<()>("__inca_native__.scrollNode(n, null, 9)")
        .unwrap();
    assert_eq!(offset(&host, node), (-5., -9.));
    engine
        .eval::<()>("__inca_native__.scrollNode(n, 3, undefined)")
        .unwrap();
    assert_eq!(offset(&host, node), (-3., -9.));
}

#[test]
fn scroll_node_clamps_a_negative_value_to_zero() {
    let (engine, host, node) = scroller();

    engine
        .eval::<()>("__inca_native__.scrollNode(n, -4, -1)")
        .unwrap();

    assert_eq!(offset(&host, node), (0., 0.));
}

#[gpui::test]
fn a_script_write_moves_a_viewport_whose_html_hides_its_overflow(cx: &mut TestAppContext) {
    let (host, html) = page(&[("overflow", "hidden")], &[300.0]);
    let mut scene = Scene::new(cx, host, "");
    scene.js(&format!("__inca_native__.scrollNode({html}, null, 40)"));
    scene.draw();
    assert_eq!(scene.offset(html).y, px(-40.));
}

#[gpui::test]
fn a_style_write_that_moves_the_source_to_html_keeps_the_offset(cx: &mut TestAppContext) {
    let (host, html) = page(&[], &[300.0]);
    let mut scene = Scene::new(cx, host, "");
    scene.js(&format!("__inca_native__.scrollNode({html}, null, 40)"));
    scene.draw();
    scene.js(&format!(
        "__inca_native__.setStyle({html}, 'overflow', 'auto')"
    ));
    scene.draw();
    assert_eq!(scroll_of(&scene, html), [0., 40., 0., 200.]);
}

#[gpui::test]
fn the_scroll_height_of_html_is_its_client_height_plus_the_largest_offset(cx: &mut TestAppContext) {
    let (host, html) = page(&[], &[300.0]);
    let scene = Scene::new(cx, host, "");
    let height: i32 = scene
        .engine
        .eval(&format!(
            "__inca_native__.nodeHandle({html})[0].scrollHeight"
        ))
        .unwrap();
    assert_eq!(height, 300);
}

/// JS registering `f`, a function source, as a listener of `event` on `window`.
fn listen_window(event: &str, f: &str, capture: bool) -> String {
    format!("__inca_test_listen__('$window', '{event}', {f}, {capture}, false);\n")
}

/// The id of the document of `host`.
fn document_of(host: &Rig) -> NodeId {
    inca_window::test_support::document_node(&host.cells)
}

#[gpui::test]
fn a_viewport_scroll_fires_one_bubbling_scroll_at_the_document(cx: &mut TestAppContext) {
    let record = r"
        (e) => {
            ran.push('scroll:' + e.target + ':' + e.currentTarget + ':' + e.bubbles);
        }
    ";
    let (host, _) = page(&[], &[300.0]);
    let document = document_of(&host);
    let mut scene = Scene::new(cx, host, &listen_window("scroll", record, false));
    scene.wheel(-50.);
    scene.frame();
    assert_eq!(
        scene.ran(),
        format!(r#"["scroll:{document}:$window:true"]"#)
    );
}

#[gpui::test]
fn a_viewport_scroll_path_runs_from_window_to_the_document(cx: &mut TestAppContext) {
    let (host, html) = page(&[], &[300.0]);
    let document = document_of(&host);
    let record =
        |label: &str| format!("(e) => {{ ran.push('{label}:' + e.eventPhase + ':' + e.target); }}");
    let js = [
        listen(html, "scroll", &record("html-capture"), true, false),
        listen(html, "scroll", &record("html-bubble"), false, false),
        listen_window("scroll", &record("window-capture"), true),
        listen_window("scroll", &record("window-bubble"), false),
        listen(document, "scroll", &record("document-capture"), true, false),
        listen(document, "scroll", &record("document-bubble"), false, false),
    ]
    .concat();
    let mut scene = Scene::new(cx, host, &js);
    scene.wheel(-50.);
    scene.frame();
    assert_eq!(
        scene.ran(),
        format!(
            r#"["window-capture:1:{document}","document-capture:2:{document}","document-bubble:2:{document}","window-bubble:3:{document}"]"#
        )
    );
}

#[gpui::test]
fn a_viewport_scroll_no_listener_reaches_runs_no_js(cx: &mut TestAppContext) {
    let (host, html) = page(&[], &[300.0]);
    let mut scene = Scene::new(cx, host, "");
    // Counts each call of the targets hook, which only a walk that reaches
    // a listener makes.
    scene.js(r"
        globalThis.reads = 0;
        globalThis.__inca_targets__ = (ids) => {
            globalThis.reads++;
            return ids;
        };
        ");
    scene.wheel(-50.);
    scene.frame();
    assert_eq!(scene.offset(html).y, px(-50.));
    assert_eq!(scene.engine.eval::<i32>("globalThis.reads").unwrap(), 0);
}

#[gpui::test]
fn content_that_shrinks_under_a_scrolled_viewport_fires_one_scroll(cx: &mut TestAppContext) {
    let (host, html) = page(&[], &[3000.0]);
    let document = document_of(&host);
    let content = top_child(&host);
    let record = format!(
        "(e) => {{ ran.push('scroll:' + e.target + ':' + __inca_native__.scrollOf({html})[1]); }}"
    );
    let mut scene = Scene::with_bindings(
        cx,
        host,
        "",
        &format!("__inca_native__.scrollNode({html}, null, 2900)"),
    );
    scene.frame();
    scene.frame();
    scene.js(&listen_window("scroll", &record, false));
    scene.js(&format!(
        "__inca_native__.setStyle({content}, 'height', 1000)"
    ));
    scene.draw();
    scene.draw();
    scene.frame();
    scene.frame();
    assert_eq!(scene.ran(), format!(r#"["scroll:{document}:900"]"#));
}

/// The div [`page`] puts first under `body`.
fn top_child(host: &Rig) -> NodeId {
    host.document.with(
        |document, ()| {
            let body = wiring::body(document);
            document.tree().get(body).unwrap().children()[0]
        },
        (),
    )
}

#[gpui_cases]
#[gpui::test]
#[case::itself(1)]
#[case::its_parent(0)]
fn a_hidden_container_keeps_its_offset_for_when_it_is_shown(
    cx: &mut TestAppContext,
    hidden: usize,
) {
    let (host, nodes) = parented_container();
    let container = nodes[1];
    let mut scene = scrolled(cx, host, container);
    scene.js(&record_scroll(container));
    set_display(&mut scene, nodes[hidden], "none");
    assert_eq!(metrics(&scene, container), [0, 0]);
    set_display(&mut scene, nodes[hidden], "block");
    assert_eq!(scroll_of(&scene, container), [0., 40., 0., 200.]);
    assert_eq!(scene.ran(), "[]");
}

#[gpui::test]
fn a_write_to_a_hidden_container_is_ignored(cx: &mut TestAppContext) {
    let (host, [_, container]) = parented_container();
    let mut scene = scrolled(cx, host, container);
    scene.js(&record_scroll(container));
    set_display(&mut scene, container, "none");
    scene.js(&format!(
        "__inca_native__.scrollNode({container}, null, 100)"
    ));
    assert_eq!(metrics(&scene, container), [0, 0]);
    set_display(&mut scene, container, "block");
    assert_eq!(scroll_of(&scene, container), [0., 40., 0., 200.]);
    assert_eq!(scene.ran(), "[]");
}

#[gpui::test]
fn content_shortened_while_hidden_clamps_the_offset_once_shown(cx: &mut TestAppContext) {
    let (host, [_, container]) = parented_container();
    let content = host.document.with(
        |document, id| document.tree().get(id).unwrap().children()[0],
        container,
    );
    let mut scene = scrolled(cx, host, container);
    scene.js(&record_scroll(container));
    set_display(&mut scene, container, "none");
    scene.js(&format!(
        "__inca_native__.setStyle({content}, 'height', 120)"
    ));
    set_display(&mut scene, container, "block");
    assert_eq!(scroll_of(&scene, container), [0., 20., 0., 20.]);
    assert_eq!(scene.ran(), fired_once(container));
}

/// A drawn scene of `host` with `container` scrolled down by 40.
fn scrolled(cx: &mut TestAppContext, host: Rig, container: NodeId) -> Scene {
    let write = format!("__inca_native__.scrollNode({container}, null, 40)");
    let mut scene = Scene::with_bindings(cx, host, "", &write);
    scene.frame();
    scene.frame();
    scene
}

/// Sets `display` on `node` and draws the result.
fn set_display(scene: &mut Scene, node: NodeId, display: &str) {
    scene.js(&format!(
        "__inca_native__.setStyle({node}, 'display', '{display}')"
    ));
    scene.draw();
    scene.draw();
    scene.frame();
    scene.frame();
}

/// The `scrollTop` and `scrollHeight` of `node`.
fn metrics(scene: &Scene, node: NodeId) -> Vec<i32> {
    scene
        .engine
        .eval(&format!(
            "{{ const el = __inca_native__.nodeHandle({node})[0]; [el.scrollTop, el.scrollHeight] }}"
        ))
        .unwrap()
}
