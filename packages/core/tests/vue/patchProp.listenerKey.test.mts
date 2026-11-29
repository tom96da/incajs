// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { describe, expect, it, vi } from "vitest";

import * as rendererCore from "../../src/rendererCore.mts";
import { createNodeOps } from "../../src/vue/nodeOps.mts";
import { createPatchProp } from "../../src/vue/patchProp.mts";
import { nativeStub } from "../setup.mts";
import type { Element } from "../../src/rendererCore.mts";

describe("patchProp on a removed element", () => {
  const core = rendererCore;

  it("adds a listener slot without reaching the host", () => {
    const released = new Set<number>();
    vi.stubGlobal(
      "__inca_native__",
      nativeStub({
        createNode: vi.fn<() => number>(() => 2),
        holdNode: vi.fn<() => void>(),
        releaseNode: vi.fn<() => void>(),
        removeNode: vi.fn<(id: number) => [number[], number[]]>((id) => {
          released.add(id);
          return [[], [id]];
        }),
        addEventListener: vi.fn<(id: number) => number>((id) => {
          if (released.has(id)) throw new TypeError(`node ${id} is not live`);
          return 0;
        }),
        removeEventListener: vi.fn<() => boolean>(() => true),
      } as never),
    );
    const ops = createNodeOps(core);
    const el = ops.createElement("view") as Element;
    ops.remove(el);

    const patch = createPatchProp(core);

    expect(() => patch(el, "onClick", null, () => {}, undefined, null)).not.toThrow();
  });
});
