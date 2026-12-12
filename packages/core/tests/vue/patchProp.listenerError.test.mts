// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { createRenderer, h, onErrorCaptured } from "@vue/runtime-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import * as rendererCore from "../../src/rendererCore.mts";
import { createNodeOps } from "../../src/vue/nodeOps.mts";
import { createPatchProp } from "../../src/vue/patchProp.mts";
import { nativeStub } from "../setup.mts";
import type { RendererCore, Element } from "../../src/rendererCore.mts";

/** The function a registration call received, callable with any event. */
const listenerOf = (call: readonly unknown[]): ((...args: unknown[]) => void) =>
  call[2] as (...args: unknown[]) => void;

const core: RendererCore = {
  ...rendererCore,
  addEventListener: vi.fn<RendererCore["addEventListener"]>(),
  removeEventListener: vi.fn<RendererCore["removeEventListener"]>(),
  latestEventId: vi.fn<() => number>(() => 0),
  isDestroyed: () => false,
};

const patchProp = createPatchProp(core);

/** An element holds the id of its node, which is all that patchProp reads. */
const makeEl = (): Element => ({ __node_id: 1 }) as unknown as Element;

let el = makeEl();

beforeEach(() => {
  vi.clearAllMocks();
  el = makeEl();
});

describe("errors thrown by an event handler", () => {
  describe("in a mounted Vue app", () => {
    const unhandled = vi.fn<(reason: unknown) => void>();
    beforeEach(() => {
      unhandled.mockClear();
      process.on("unhandledRejection", unhandled);
    });
    afterEach(() => {
      process.off("unhandledRejection", unhandled);
    });

    // Mounts a tree whose `view` carries `onClick`, under a parent with `hook`.
    function mount(
      onClick: unknown[],
      configure: (app: { config: { errorHandler?: unknown } }) => void,
      hook?: () => boolean | void,
    ): () => void {
      let id = 1;
      vi.stubGlobal(
        "__inca_native__",
        nativeStub({
          createNode: () => ++id,
          insertBefore: () => [null, []],
          linkedNode: () => null,
        } as never),
      );
      const renderer = createRenderer({ ...createNodeOps(core), patchProp });
      const Child = { render: () => h("view", { onClick }) };
      const Parent = {
        setup() {
          if (hook) onErrorCaptured(hook);
          return () => h(Child);
        },
      };
      const app = renderer.createApp(Parent);
      configure(app);
      app.mount(el);
      return listenerOf(vi.mocked(core.addEventListener).mock.calls.at(-1)!);
    }

    const first = new Error("first");
    const second = new Error("second");
    const fail = (error: Error) => () => {
      throw error;
    };

    it("gives each failure to onErrorCaptured and then the errorHandler", () => {
      const errorHandler = vi.fn<(error: unknown) => void>();
      const hook = vi.fn<() => void>();
      const dispatch = mount(
        [fail(first), fail(second)],
        (a) => (a.config.errorHandler = errorHandler),
        hook,
      );

      expect(() => dispatch()).not.toThrow();
      expect(hook).toHaveBeenCalledTimes(2);
      expect(errorHandler.mock.calls.map(([e]) => e)).toEqual([first, second]);
    });
  });
});
