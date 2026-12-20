// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { Teleport, createRenderer, createStaticVNode, h, reactive, ref } from "@vue/runtime-core";
import { beforeEach, describe, expect, it, vi } from "vitest";

import * as core from "../../src/rendererCore.mts";
import { createNodeOps } from "../../src/vue/nodeOps.mts";
import { installFakeHost } from "../fakeHost.mts";
import { nativeStub } from "../setup.mts";
import type { Placed } from "../../src/ffi/types.mts";

let nextId = 1;

/** The host bindings the element handles call. */
const native = {
  createNode: vi.fn<(tag: string, data?: string) => number>(() => nextId++),
  appendChild: vi.fn<(parentId: number, childId: number) => Placed>(() => [null, []]),
  insertBefore: vi.fn<(parentId: number, childId: number, refId: number | null) => Placed>(() => [
    null,
    [],
  ]),
  removeChild: vi.fn<(parentId: number, childId: number) => void>(),
  setAttribute: vi.fn<(nodeId: number, key: string, value: unknown) => void>(),
  setCharacterData: vi.fn<(nodeId: number, data: string) => void>(),
  setStyle: vi.fn<(nodeId: number, key: string, value: unknown) => void>(),
  querySelector: vi.fn<(nodeId: number, selector: string) => number | null>(() => null),
};

const nodeOps = createNodeOps(core);

beforeEach(() => {
  vi.clearAllMocks();
  vi.stubGlobal("__inca_native__", nativeStub(native as never));
});

describe("createNodeOps comment", () => {
  it("keeps the text of a comment", () => {
    nodeOps.createComment("note");

    expect(native.createNode).toHaveBeenCalledExactlyOnceWith("#comment", "note");
  });
});

describe("createNodeOps text", () => {
  it("writes the text of a text node through setText", () => {
    const text = nodeOps.createText("a");

    nodeOps.setText(text, "b");

    expect(native.setCharacterData).toHaveBeenLastCalledWith(text.__node_id, "b");
  });
});

describe("createNodeOps scope id", () => {
  it("sets the scope id as an empty attribute", () => {
    const el = nodeOps.createElement("div");

    nodeOps.setScopeId!(el, "data-v-1a2b");

    expect(native.setAttribute).toHaveBeenCalledWith(el.__node_id, "data-v-1a2b", "");
  });
});

describe("createNodeOps reactivity", () => {
  it("keeps the same element inside reactive() and ref()", () => {
    const el = nodeOps.createElement("div");

    expect(reactive(el)).toBe(el);
    expect(ref(el).value).toBe(el);
  });

  it("keeps an element of createElementNode inside ref()", () => {
    const el = core.createElementNode("div");

    expect(ref(el).value).toBe(el);
  });

  it("keeps the same text and comment handles inside reactive()", () => {
    const text = nodeOps.createText("t");
    const comment = nodeOps.createComment("c");

    expect(reactive(text)).toBe(text);
    expect(reactive(comment)).toBe(comment);
  });
});

describe("createNodeOps querySelector", () => {
  it("warns that a Teleport target selector matches nothing in the document", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const { render } = createRenderer<core.Node, core.Element>({ ...nodeOps, patchProp: () => {} });

    render(h(Teleport, { to: ".missing" }, [h("div")]), core.createElementNode("div"));

    expect(warn).toHaveBeenCalledWith(
      expect.stringContaining('Failed to locate Teleport target with selector ".missing"'),
    );
  });
});

describe("createNodeOps insertStaticContent", () => {
  it("mounts, unmounts and shows again static content that parses to no node", () => {
    const insertCopies = vi.fn<(...args: unknown[]) => [number, number] | null>(() => null);
    const fake = installFakeHost({ insertMarkup: () => null, insertCopies } as never);
    const { render } = createRenderer<core.Node, core.Element>({ ...nodeOps, patchProp: () => {} });
    const container = core.createElementNode("div");
    const content = '<body lang="en"></body>'.repeat(5);
    const vnode = createStaticVNode(content, 5);

    render(vnode, container);

    expect(container.childNodes).toHaveLength(1);
    expect(container.firstChild?.nodeType).toBe(3);

    render(null, container);

    expect(container.childNodes).toHaveLength(0);
    expect(fake.nodes.get(container.__node_id)?.children).toEqual([]);

    render(vnode, container);

    expect(insertCopies).toHaveBeenCalledTimes(1);
    expect(container.childNodes).toHaveLength(1);
    expect(container.firstChild?.nodeType).toBe(3);

    render(null, container);

    expect(container.childNodes).toHaveLength(0);
    expect(fake.nodes.get(container.__node_id)?.children).toEqual([]);
  });
});
