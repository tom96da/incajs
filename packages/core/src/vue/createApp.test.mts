// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { h, reactive } from "@vue/runtime-core";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { installFakeHost } from "../../tests/fakeHost.mts";
import { collectGarbage } from "../../tests/gc.mts";
import { createElementNode, document, insert, window } from "../rendererCore.mts";
import { createIncaApp } from "./createApp.mts";
import type { FakeHost } from "../../tests/fakeHost.mts";
import type { Element } from "../rendererCore.mts";

let host: FakeHost;

beforeEach(() => {
  host = installFakeHost();
});

/** The `div` elements with `id="app"` under `body`. */
function containers(): number[] {
  return host.nodes
    .get(host.BODY)!
    .children.filter(
      (id) => host.nodes.get(id)!.tag === "div" && host.nodes.get(id)!.attrs.get("id") === "app",
    );
}

/** The container an app mounted into. */
function containerOf(app: object): Element {
  return (app as { _container: Element })._container;
}

describe("createIncaApp", () => {
  it("keeps the same container handle inside reactive()", () => {
    const app = createIncaApp({ render: () => h("div") });
    app.mount();
    const root = containerOf(app);

    expect(root.__node_id).toBe(containers()[0]);
    expect(reactive(root)).toBe(root);
    app.unmount();
  });

  it("mounts into the element that events already carry for its container", () => {
    const app = createIncaApp({ render: () => h("div") });
    const [resolved] = globalThis.__inca_targets__([containers()[0]!]);

    app.mount();

    expect(containerOf(app)).toBe(resolved);
    app.unmount();
  });

  it("creates one div with id app under body for two apps", () => {
    createIncaApp({ render: () => h("div") });
    createIncaApp({ render: () => h("div") });

    expect(containers()).toHaveLength(1);
  });

  it("reuses a div with id app already under body", () => {
    const found = host.create("div");
    host.natives.setAttribute!(found, "id", "app");
    host.natives.appendChild!(host.BODY, found);
    const app = createIncaApp({ render: () => h("div") });

    app.mount();

    expect([containers(), containerOf(app).__node_id]).toEqual([[found], found]);
    app.unmount();
  });

  it("mounts nothing when the document has no body", () => {
    host.natives.removeChild!(host.HTML, host.BODY);
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const before = host.nodes.size;
    const app = createIncaApp({ render: () => h("div") });

    const instance = app.mount();

    expect([instance, host.nodes.size]).toEqual([undefined, before]);
    expect(warn).toHaveBeenCalledWith(
      expect.stringContaining('Failed to mount app: mount target selector "#app" returned null.'),
    );
  });

  it("mounts into a given element and keeps its other children", () => {
    const target = createElementNode("div");
    const kept = createElementNode("span");
    insert(kept, target);
    const app = createIncaApp({ render: () => h("div") });

    app.mount(target);

    const children = host.nodes.get(target.__node_id)!.children;
    expect([children.length, children[0]]).toEqual([2, kept.__node_id]);
    app.unmount();
  });
});

describe("window under reactive()", () => {
  it("stays itself inside reactive()", () => {
    expect(reactive({ w: window }).w).toBe(window);
  });
});

describe("the container after an unmount", () => {
  it("is the same object, while the unmounted app is collected", async () => {
    const app = (() => {
      const created = createIncaApp({ render: () => h("div") });
      (document.querySelector("#app") as unknown as { marker?: number }).marker = 1;
      created.mount();
      created.unmount();
      return new WeakRef(created);
    })();

    await collectGarbage(() => app.deref() === undefined);

    const container = document.querySelector("#app") as unknown as { marker?: number };
    expect([app.deref(), container.marker]).toEqual([undefined, 1]);
  });
});
