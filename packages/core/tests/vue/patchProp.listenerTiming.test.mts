// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { createRenderer, h, nextTick, ref } from "@vue/runtime-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { registerNode } from "../../src/element/lifecycle.mts";
import * as rendererCore from "../../src/rendererCore.mts";
import { createNodeOps } from "../../src/vue/nodeOps.mts";
import { createPatchProp } from "../../src/vue/patchProp.mts";
import { nativeStub } from "../setup.mts";
import type { Node } from "../../src/element/nodeTypes.mts";
import type { RendererCore, Element } from "../../src/rendererCore.mts";

/** What the host calls: it passes the event object first. */
type Callback = (...args: unknown[]) => void;

type Native = typeof globalThis.__inca_native__;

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

describe("a listener attached while an event is handled", () => {
  let latest = 0;
  // Delivers event `id` to the newest registration for (nodeId, "click").
  const send = (id: number | undefined, nodeId = 1): void => {
    if (id !== undefined) latest = Math.max(latest, id);
    const calls = vi.mocked(core.addEventListener).mock.calls;
    listenerOf(calls.findLast(([target, name]) => target === nodeId && name === "click")!)(
      id === undefined ? {} : { eventId: id },
    );
  };
  const spy = () => vi.fn<() => void>();

  beforeEach(() => {
    latest = 0;
    vi.mocked(core.latestEventId).mockImplementation(() => latest);
  });
  afterEach(() => {
    vi.mocked(core.latestEventId).mockImplementation(() => 0);
  });

  it("is skipped by the ancestor dispatch of the event that caused the re-render", async () => {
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
    const armed = ref(false);
    const onAncestor = spy();
    const App = {
      render: () =>
        h("view", { onClick: armed.value ? onAncestor : undefined }, [
          h("view", { onClick: () => (armed.value = true) }),
        ]),
    };
    renderer.createApp(App).mount(el);
    const ancestor = 2;
    const child = 3;

    // The host runs the child, drains jobs, then runs the ancestor.
    send(1, child);
    await nextTick();
    send(1, ancestor);
    expect(onAncestor).not.toHaveBeenCalled();

    send(2, child);
    await nextTick();
    send(2, ancestor);
    expect(onAncestor).toHaveBeenCalledTimes(1);
  });
});

describe("with the event tracker of the events layer", () => {
  let nextCallbackId = 0;
  const addEventListener = vi.fn<(nodeId: number, event: string, callback: Callback) => number>(
    () => nextCallbackId++,
  );
  const real = createPatchProp({
    ...core,
    addEventListener: rendererCore.addEventListener,
    removeEventListener: rendererCore.removeEventListener,
    latestEventId: rendererCore.latestEventId,
  });
  const other = { ...makeEl(), __node_id: 2 };

  const native: Pick<Native, "addEventListener"> = { addEventListener };

  beforeEach(() => {
    registerNode(el as unknown as Node);
    registerNode(other as unknown as Node);
    addEventListener.mockClear();
    vi.stubGlobal("__inca_native__", native as unknown as Native);
  });

  // Delivers event `eventId` to the newest registration for `nodeId`.
  const send = (nodeId: number, eventId: number): void => {
    const index = addEventListener.mock.calls.findLastIndex(([id]) => id === nodeId);
    addEventListener.mock.calls[index]![2]({ eventId });
  };

  it("skips a listener attached by an earlier node's handler until the next event", () => {
    const late = vi.fn<() => void>();
    const event = rendererCore.latestEventId() + 1;
    real(
      el,
      "onClick",
      null,
      () => real(other, "onClick", null, late, undefined, null),
      undefined,
      null,
    );

    send(1, event);
    send(2, event);
    expect(late).not.toHaveBeenCalled();
    send(2, event + 1);
    expect(late).toHaveBeenCalledTimes(1);
  });
});
