// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { describe, expect, it, vi } from "vitest";

import { adoptElement } from "../adopt.mts";
import { nativeStub, standInNodeHandle } from "../setup.mts";
import type { CSSStyleDeclaration } from "../../src/element/types.mts";
import type { NodeHandleResult } from "../../src/ffi/index.mts";

/** The id the next copy gets. */
let nextCopy = 2;

/** The first block `styleOf` gives. */
const block = { cssText: "keep" } as CSSStyleDeclaration;

/** Installs a fake host whose `styleOf` gives `block` first and a new block on each later call. */
function setup() {
  const host = {
    styleOf: vi
      .fn<(nodeId: number) => CSSStyleDeclaration>(() => ({ cssText: "" }) as CSSStyleDeclaration)
      .mockReturnValueOnce(block),
    setAttribute: vi.fn<(nodeId: number, key: string, value: unknown) => void>(),
    removeAttribute: vi.fn<(nodeId: number, key: string) => void>(),
    cloneNode: vi.fn<(nodeId: number, deep: boolean) => NodeHandleResult>(() =>
      standInNodeHandle(nextCopy++),
    ),
    holdNode: vi.fn<(nodeId: number) => void>(),
  };
  vi.stubGlobal("__inca_native__", nativeStub(host as never));
  block.cssText = "keep";
  return { host, el: adoptElement(1, "div") };
}

describe("style", () => {
  it("reads the block the host gives for the node", () => {
    const { el } = setup();

    expect(el.style).toBe(block);
  });

  it("asks the host for the block of its own node", () => {
    const { host, el } = setup();

    expect(el.style).toBe(block);

    expect(host.styleOf).toHaveBeenCalledWith(1);
  });

  it("asks the host for the block once", () => {
    const { host, el } = setup();

    expect(el.style).toBe(block);
    expect(el.style).toBe(block);

    expect(host.styleOf).toHaveBeenCalledTimes(1);
  });

  it("reads the same object after setAttribute", () => {
    const { el } = setup();
    const before = el.style;

    el.setAttribute("style", "width: 1px");

    expect(el.style).toBe(before);
  });

  it("reads the same object after removeAttribute", () => {
    const { el } = setup();
    const before = el.style;

    el.removeAttribute("style");

    expect(el.style).toBe(before);
  });

  it("gives a clone a block that differs from the original", () => {
    const { el } = setup();

    const clone = el.cloneNode();

    expect(clone.style).not.toBe(el.style);
  });

  it("asks the host for the block of the clone's node", () => {
    const { host, el } = setup();

    const clone = el.cloneNode();
    expect(clone.style).toBe(block);

    expect(host.styleOf).toHaveBeenLastCalledWith(clone.__node_id);
  });

  it("writes an assigned string to cssText", () => {
    const { el } = setup();

    el.style = "width: 1px";

    expect(block.cssText).toBe("width: 1px");
  });

  it("writes an assigned null as an empty cssText", () => {
    const { el } = setup();

    el.style = null;

    expect(block.cssText).toBe("");
  });

  it("throws a TypeError for an assigned symbol", () => {
    const { el } = setup();

    expect(() => (el.style = Symbol("s") as unknown as string)).toThrow(TypeError);
  });
});
