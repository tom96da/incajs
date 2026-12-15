// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { describe, expect, it, vi } from "vitest";

import { markFreed } from "../../src/element/lifecycle.mts";
import * as rendererCore from "../../src/rendererCore.mts";
import { createNodeOps } from "../../src/vue/nodeOps.mts";
import { createPatchProp } from "../../src/vue/patchProp.mts";
import { nativeStub } from "../setup.mts";
import type { Element } from "../../src/rendererCore.mts";

describe("patchProp on a removed element", () => {
  const core = rendererCore;
  const addEventListener = vi.fn<(id: number) => number>(() => 0);

  /** A `view` element that `remove` took out of its parent, over a host that counts registrations. */
  function removed(): Element {
    vi.stubGlobal(
      "__inca_native__",
      nativeStub({
        createNode: vi.fn<() => number>(() => 2),
        holdNode: vi.fn<() => void>(),
        releaseNode: vi.fn<() => void>(),
        removeNode: vi.fn<(id: number) => number[]>((id) => [id]),
        addEventListener,
        removeEventListener: vi.fn<() => boolean>(() => true),
      } as never),
    );
    const el = createNodeOps(core).createElement("view") as Element;
    createNodeOps(core).remove(el);
    return el;
  }

  it("registers a listener slot with the host", () => {
    addEventListener.mockClear();
    const el = removed();

    createPatchProp(core)(el, "onClick", null, () => {}, undefined, null);

    expect(addEventListener).toHaveBeenCalledTimes(1);
  });

  it("registers no listener slot on a freed element", () => {
    addEventListener.mockClear();
    const el = removed();
    markFreed([el.__node_id]);

    createPatchProp(core)(el, "onClick", null, () => {}, undefined, null);

    expect(addEventListener).not.toHaveBeenCalled();
  });
});
