// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { createRenderer, warn } from "@vue/runtime-core";
import type { App, Component, ComponentPublicInstance } from "@vue/runtime-core";

import * as core from "../rendererCore.mts";
import { createHeldNodeOps, createNodeOps } from "./nodeOps.mts";
import { createPatchProp } from "./patchProp.mts";
import type { Element, Node, RendererCore } from "../rendererCore.mts";

/**
 * The mounted apps. The host keeps their nodes and this set keeps their
 * containers and handles, so events and `document.activeElement` find the elements
 * of an app that nothing else references.
 */
const mounted = new Set<App<Element>>();

/**
 * `@vue/runtime-core`'s `App`, with `mount` also callable with no argument
 * to target the `div` with `id="app"` under `body`, and with a selector. `use`, `mixin`,
 * `component` and `directive` return an `IncaApp`.
 */
export type IncaApp = App<Element> & {
  mount: (rootContainer?: Element | string) => ComponentPublicInstance;
};

/**
 * The `div` with `id="app"` under `body`, created and appended to `body` when there is none.
 * @param core - the core the renderer drives
 * @returns the container, or `null` when the document has no `body`
 */
function ensureContainer(core: RendererCore): Element | null {
  const document = core.documentHandle();
  const found = document.querySelector("body > div#app");
  if (found !== null) return found;
  const body = document.body;
  if (body === null) return null;
  const div = core.createElementNode("div");
  core.native().setAttribute(div.__node_id, "id", "app");
  core.insert(div, body);
  return div;
}

/**
 * Creates a Vue app whose root mounts on an {@link Element} host
 * handle. It finds or creates the `div` with `id="app"` under `body`, and
 * `app.mount()` with no argument mounts into it and returns the root component
 * instance. `app.mount(selector)` mounts into the first element the selector matches in
 * the document. With no `body` there is no such `div`, and `app.mount()` warns and
 * mounts nothing, as `app.mount(selector)` does when the selector matches nothing.
 * `app.unmount`, `app.use` and the rest behave as `@vue/runtime-core` documents them.
 * @param rootComponent - the component to mount as the app's root
 * @param rootProps - props to pass to that root component
 * @returns the created app
 */
export function createIncaApp(
  rootComponent: Component,
  rootProps?: Record<string, unknown> | null,
): IncaApp {
  const options = {
    ...createNodeOps(core),
    patchProp: createPatchProp(core),
  };
  const container = ensureContainer(core);
  const renderer = createRenderer<Node, Element>(options);
  // KeepAlive, Suspense and Teleport create nodes they insert later; holding them keeps the host
  // from freeing them. They read `options` after `createRenderer`, so this assignment reaches them.
  Object.assign(options, createHeldNodeOps(core, options));
  const app = renderer.createApp(rootComponent, rootProps);
  // Captured before the override, or the replacement would call itself.
  const mountAt = app.mount.bind(app);
  const unmountAt = app.unmount.bind(app);

  return Object.assign(app, {
    mount: (rootContainer?: Element | string) => {
      const [selector, target]: [string, Element | null] =
        typeof rootContainer === "string"
          ? [rootContainer, core.documentHandle().querySelector(rootContainer)]
          : ["#app", rootContainer ?? container];
      if (target === null) {
        warn(`Failed to mount app: mount target selector "${selector}" returned null.`);
        return undefined as unknown as ComponentPublicInstance;
      }
      const instance = mountAt(target);
      mounted.add(app);
      return instance;
    },
    unmount: () => {
      unmountAt();
      mounted.delete(app);
    },
  });
}
