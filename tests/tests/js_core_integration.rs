// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Exercises `Engine::eval_module` against `packages/core`'s actual
//! compiled output, a real Rolldown/Vite bundle. The tests of the `bindings`
//! module use hand-written JS strings. A real bundler renames a module's internal
//! top-level bindings (e.g. `createElementNode` becomes some single-letter name),
//! so its exported functions are reachable only through the module's export
//! table. This test reads them back via `Module::get` inside the same
//! `Engine::with` call that evaluates the module, then invokes them and
//! asserts on the resulting `VirtualTree` state.
//!
//! It loads the `rendererCore` entry, the bundle entry that exports the tree
//! calls by name.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::rc::Rc;

use inca_bridge::Host;
use inca_bridge::install;
use inca_jsenv::Engine;
use inca_node::AttributeValue;
use rquickjs::{Function, Module, Object};
use rstest::rstest;

const BUNDLE_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../packages/core/dist-test/rendererCore.js"
);

#[test]
fn compiled_inca_bundle_drives_the_real_virtual_tree() {
    let source = fs::read_to_string(BUNDLE_PATH).unwrap_or_else(|_| {
        panic!("{BUNDLE_PATH} is missing. run `pnpm --filter incajs build` first")
    });
    let dist_dir = Path::new(BUNDLE_PATH).parent().unwrap();

    let host = Rc::new(Host::default());
    let engine = Engine::builder().module_root(dist_dir).build().unwrap();
    engine.with(|ctx| install(&ctx, &host)).unwrap();

    let node_id: u32 = engine
        .with(|ctx| -> rquickjs::Result<u32> {
            let (module, promise) = Module::declare(ctx, BUNDLE_PATH, source)?.eval()?;
            promise.finish::<()>()?;

            let create_element_node: Function = module.get("createElementNode")?;
            let native: Function = module.get("native")?;
            let set_attribute: Function = native.call::<_, Object>(())?.get("setAttribute")?;

            let handle: Object = create_element_node.call(("div",))?;
            let node_id: u32 = handle.get("__node_id")?;
            set_attribute.call::<_, ()>((node_id, "value", "hi"))?;
            Ok(node_id)
        })
        .unwrap();

    let (name, value) = host.document.with(
        |document, node_id| {
            let node = document.tree().get(node_id).unwrap();
            (
                node.local_name().to_owned(),
                node.attributes().get("value").cloned(),
            )
        },
        node_id,
    );
    assert_eq!(name, "div");
    assert_eq!(value, Some(AttributeValue::from("hi")));
}

/// Loads the bundle into a real host and gives the script its exports as `core`.
fn engine_with_core() -> (Engine, Rc<Host>) {
    let source = fs::read_to_string(BUNDLE_PATH).unwrap_or_else(|_| {
        panic!("{BUNDLE_PATH} is missing. run `pnpm --filter incajs build` first")
    });
    let dist_dir = Path::new(BUNDLE_PATH).parent().unwrap();
    let host = Rc::new(Host::default());
    let engine = Engine::builder().module_root(dist_dir).build().unwrap();
    engine.with(|ctx| install(&ctx, &host)).unwrap();
    engine
        .with(|ctx| -> rquickjs::Result<()> {
            let (module, promise) = Module::declare(ctx.clone(), BUNDLE_PATH, source)?.eval()?;
            promise.finish::<()>()?;
            ctx.globals().set("core", module.namespace()?)
        })
        .unwrap();
    (engine, host)
}

#[test]
fn append_gives_the_host_the_text_node_of_a_string() {
    let (engine, host) = engine_with_core();

    let outcome: String = engine
        .eval(
            r#"
            const p = core.createElementNode("div");
            const x = core.createElementNode("span");
            p.append("a", x);
            JSON.stringify([p.firstChild.data, p.lastChild === x, p.__node_id, x.__node_id]);
            "#,
        )
        .unwrap();

    let (data, last_is_x, p, x): (String, bool, u32, u32) = serde_json::from_str(&outcome).unwrap();
    let (first_name, second) = host.document.with(
        |document, p| {
            let tree = document.tree();
            let children = tree.get(p).unwrap().children();
            let first = tree.get(children[0]).unwrap().local_name().to_owned();
            (first, children[1])
        },
        p,
    );
    assert_eq!((data.as_str(), last_is_x), ("a", true));
    assert_eq!(first_name, "#text");
    assert_eq!(second, x);
}

#[test]
fn replace_children_leaves_no_child() {
    let (engine, host) = engine_with_core();

    let outcome: String = engine
        .eval(
            r#"
            const p = core.createElementNode("div");
            const x = core.createElementNode("span");
            p.append("a", x);
            p.replaceChildren();
            JSON.stringify([p.__node_id, x.parentNode === null]);
            "#,
        )
        .unwrap();

    let (p, detached): (u32, bool) = serde_json::from_str(&outcome).unwrap();
    let children = host.document.with(
        |document, p| document.tree().get(p).unwrap().children().len(),
        p,
    );
    assert_eq!(children, 0);
    assert!(detached);
}

/// Runs `statement` that writes a string with a lone surrogate, and reads the error name, the
/// data of a text node made from `"a"` and the children of a `div`.
fn lone_surrogate_outcome(statement: &str) -> String {
    let (engine, _host) = engine_with_core();
    engine
        .eval(&format!(
            r#"
            const t = core.createTextNode("a");
            const p = core.createElementNode("div");
            let name = "none";
            try {{
                {statement};
            }} catch (e) {{
                name = e.name;
            }}
            JSON.stringify([name, t.data, p.childNodes.length]);
            "#
        ))
        .unwrap()
}

#[rstest]
#[case::create_text_node(r#"core.createTextNode("\ud800")"#)]
#[case::data(r#"t.data = "\ud800""#)]
#[case::node_value(r#"t.nodeValue = "\ud800""#)]
#[case::text_content(r#"t.textContent = "\ud800""#)]
#[case::append_data(r#"t.appendData("\ud800")"#)]
#[case::insert_data(r#"t.insertData(0, "\ud800")"#)]
#[case::replace_data(r#"t.replaceData(0, 1, "\ud800")"#)]
#[case::set_attribute(r#"p.setAttribute("title", "\ud800")"#)]
#[case::append(r#"p.append("\ud800")"#)]
fn a_member_throws_a_type_error_for_a_lone_surrogate(#[case] statement: &str) {
    let outcome = lone_surrogate_outcome(statement);

    assert_eq!(outcome, r#"["TypeError","a",0]"#);
}

/// Collects garbage until the engine ran the finalizers of dropped handles, then frees what the
/// host held for them.
fn collect_and_sweep(engine: &Engine, host: &Host) -> (Vec<u32>, Vec<u32>) {
    for _ in 0..3 {
        engine.with(|ctx| ctx.run_gc());
        drop(engine.run_jobs());
    }
    let released = host
        .document
        .with_mut_both(&host.window, |document, view, ()| document.sweep(view), ())
        .unwrap();
    (released.nodes, released.callbacks)
}

/// Runs `script`, which leaves the ids of its nodes in `globalThis.ids`, drops every handle of it,
/// and returns the nodes and the callback ids that the sweep frees.
fn freed_after_dropping(script: &str) -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    let (engine, host) = engine_with_core();
    engine
        .eval::<()>(&format!("(() => {{ {script} }})();"))
        .unwrap();
    let mut ids: Vec<u32> = engine.eval("globalThis.ids").unwrap();
    let (mut nodes, callbacks) = collect_and_sweep(&engine, &host);
    ids.sort_unstable();
    nodes.sort_unstable();
    (ids, nodes, callbacks)
}

#[test]
fn a_removed_element_whose_listener_captures_it_is_freed_once_the_script_drops_it() {
    let (ids, nodes, callbacks) = freed_after_dropping(
        r#"
        const el = core.createElementNode("div");
        core.insert(el, core.documentHandle().body);
        el.addEventListener("click", () => el);
        core.remove(el);
        globalThis.ids = [el.__node_id];
        "#,
    );

    assert_eq!((nodes, callbacks), (ids, vec![1]));
}

#[test]
fn an_attached_element_whose_handle_the_script_dropped_keeps_its_listener() {
    let (engine, _host) = engine_with_core();
    engine
        .eval::<()>(
            r#"
            (() => {
                const el = core.createElementNode("div");
                core.insert(el, core.documentHandle().body);
                el.addEventListener("click", () => {
                    globalThis.hits = (globalThis.hits ?? 0) + 1;
                });
            })();
            "#,
        )
        .unwrap();
    for _ in 0..3 {
        engine.with(|ctx| ctx.run_gc());
        drop(engine.run_jobs());
    }

    let hits: u32 = engine
        .eval(
            r#"
            core.documentHandle().body.firstChild.dispatchEvent(new Event("click"));
            globalThis.hits;
            "#,
        )
        .unwrap();

    assert_eq!(hits, 1);
}

#[test]
fn a_tree_that_was_never_inserted_is_freed_once_the_script_drops_its_top() {
    let (ids, nodes, callbacks) = freed_after_dropping(
        r#"
        const top = core.createElementNode("div");
        const inner = core.createElementNode("span");
        top.append(inner);
        core.native().holdNode(top.__node_id);
        core.releaseWhenCollected(top);
        inner.addEventListener("click", () => top);
        globalThis.ids = [top.__node_id, inner.__node_id];
        "#,
    );

    assert_eq!((nodes, callbacks), (ids, vec![1]));
}

#[test]
fn a_clone_of_a_removed_subtree_is_freed_with_the_listener_of_its_first_child() {
    let (ids, nodes, callbacks) = freed_after_dropping(
        r#"
        const top = core.createElementNode("div");
        top.append(core.createElementNode("span"));
        core.insert(top, core.documentHandle().body);
        core.remove(top);
        const copy = top.cloneNode(true);
        core.native().holdNode(copy.__node_id);
        core.releaseWhenCollected(copy);
        copy.firstChild.addEventListener("click", () => copy);
        globalThis.ids = [top.__node_id, top.firstChild.__node_id, copy.__node_id, copy.firstChild.__node_id];
        "#,
    );

    assert_eq!((nodes, callbacks), (ids, vec![1]));
}
