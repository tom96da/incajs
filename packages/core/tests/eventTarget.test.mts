// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import { document } from "../src/document.mts";
import "../src/targets.mts";
import { markFreed } from "../src/element/lifecycle.mts";
import { window } from "../src/window.mts";
import { adoptComment, adoptFragment, adoptText } from "./adopt.mts";
import { nativeStub } from "./setup.mts";
import type { HostCallback } from "../src/ffi/index.mts";
import type { EventLike, EventTarget } from "../src/types.mts";

// Ids come from the host, which numbers them in order.
let nextCallbackId = 0;

const native = {
  addEventListener: vi.fn<
    (
      nodeId: number,
      event: string,
      callback: HostCallback,
      capture?: boolean,
      passive?: boolean,
      signal?: unknown,
    ) => number | null
  >(() => nextCallbackId++),
  removeEventListener: vi.fn<(nodeId: number, event: string, callbackId: number) => boolean>(
    () => true,
  ),
  dispatchEvent: vi.fn<(nodeId: number, event: EventLike) => boolean>(() => true),
};

beforeEach(() => {
  vi.clearAllMocks();
  nextCallbackId = 0;
  vi.stubGlobal("__inca_native__", nativeStub(native as never));
});

// Flags of every host registration as [event, capture, passive].
const registered = (): unknown[][] =>
  native.addEventListener.mock.calls.map(([, event, , capture, passive]) => [
    event,
    capture,
    passive,
  ]);

describe("addEventListener", () => {
  it("reads a boolean option as capture", () => {
    const target = window;

    target.addEventListener("a", vi.fn<() => void>(), true);
    target.addEventListener("b", vi.fn<() => void>(), false);
    target.addEventListener("c", vi.fn<() => void>());
    target.addEventListener("d", vi.fn<() => void>(), { capture: true, passive: true });

    expect(registered().map(([event, capture]) => [event, capture])).toEqual([
      ["a", true],
      ["b", false],
      ["c", false],
      ["d", true],
    ]);
  });

  it("passes a left-out passive to the host as undefined", () => {
    const target = window;

    target.addEventListener("wheel", vi.fn<() => void>());
    target.addEventListener("wheel", vi.fn<() => void>(), true);
    target.addEventListener("wheel", vi.fn<() => void>(), { once: true });

    expect(registered()).toEqual([
      ["wheel", false, undefined],
      ["wheel", true, undefined],
      ["wheel", false, undefined],
    ]);
  });

  it.each([
    [null, false],
    [1, true],
  ])("passes a passive of %s to the host as %s", (given, passive) => {
    const target = window;

    target.addEventListener("wheel", vi.fn<() => void>(), {
      passive: given as unknown as boolean,
    });

    expect(registered()).toEqual([["wheel", false, passive]]);
  });

  it("ignores a function that is already registered for the type and capture", () => {
    const target = window;
    const listener = vi.fn<() => void>();

    target.addEventListener("click", listener);
    target.addEventListener("click", listener, false);
    target.addEventListener("click", listener, { capture: false });

    expect(native.addEventListener).toHaveBeenCalledTimes(1);
  });

  it("throws a TypeError for an object of the window prototype", () => {
    const forged = Object.create(Window.prototype) as EventTarget;

    expect(() => window.addEventListener.call(forged, "click", () => undefined)).toThrow(TypeError);
  });
});

describe("removeEventListener", () => {
  it("drops the registration of the function, matching capture in either form", () => {
    const target = window;
    const listener = vi.fn<() => void>();
    target.addEventListener("click", listener);
    target.addEventListener("click", listener, true);
    const [plainId, captureId] = native.addEventListener.mock.results.map((result) => result.value);

    target.removeEventListener("click", listener);
    target.removeEventListener("click", listener, { capture: true });

    expect(native.removeEventListener.mock.calls).toEqual([
      ["window-target", "click", plainId],
      ["window-target", "click", captureId],
    ]);
  });

  it("accepts a boolean capture", () => {
    const target = window;
    const listener = vi.fn<() => void>();
    target.addEventListener("click", listener, true);

    target.removeEventListener("click", listener, false);
    expect(native.removeEventListener).not.toHaveBeenCalled();

    target.removeEventListener("click", listener, true);
    expect(native.removeEventListener).toHaveBeenCalledTimes(1);
  });
});

describe("the listener methods of the nodes", () => {
  const kinds: [string, () => EventTarget & { __node_id: number }][] = [
    ["a text node", () => adoptText(71, "x")],
    ["a comment", () => adoptComment(72)],
    ["a fragment", () => adoptFragment(73)],
  ];

  it("run a listener of a text node for a dispatch at it, with the node as this", () => {
    const text = adoptText(70, "x");
    const listener = vi.fn<(this: unknown) => void>();
    text.addEventListener("click", listener);
    const callback = native.addEventListener.mock.calls[0]![2];

    callback({ currentTarget: globalThis.__inca_targets__([70])[0] });

    expect(listener.mock.contexts[0]).toBe(text);
  });

  it.each(kinds)("ignore addEventListener on a freed node, %s", (_kind, make) => {
    const node = make();
    markFreed([node.__node_id]);

    node.addEventListener("click", vi.fn<() => void>());

    expect(native.addEventListener).not.toHaveBeenCalled();
  });

  it.each(kinds)("ignore removeEventListener on a freed node, %s", (_kind, make) => {
    const node = make();
    const listener = vi.fn<() => void>();
    node.addEventListener("click", listener);
    markFreed([node.__node_id]);

    node.removeEventListener("click", listener);

    expect(native.removeEventListener).not.toHaveBeenCalled();
  });

  it.each(kinds)(
    "answer true from dispatchEvent on a freed node with no call, %s",
    (_kind, make) => {
      const node = make();
      markFreed([node.__node_id]);

      expect(node.dispatchEvent(new Event("x"))).toBe(true);
      expect(native.dispatchEvent).not.toHaveBeenCalled();
    },
  );

  it.each([
    ["window", (): EventTarget => window],
    ["document", (): EventTarget => document],
  ] as const)("run addEventListener of %s through the host", (_name, make) => {
    make().addEventListener("click", vi.fn<() => void>());

    expect(native.addEventListener).toHaveBeenCalledOnce();
  });

  it.each([
    ["window", (): EventTarget => window],
    ["document", (): EventTarget => document],
  ] as const)("run removeEventListener of %s through the host", (_name, make) => {
    const listener = vi.fn<() => void>();
    make().addEventListener("click", listener);

    make().removeEventListener("click", listener);

    expect(native.removeEventListener).toHaveBeenCalledOnce();
  });

  it.each([
    ["window", () => window],
    ["document", () => document],
  ] as const)("run dispatchEvent of %s through the host", (_name, make) => {
    make().dispatchEvent(new Event("x"));

    expect(native.dispatchEvent).toHaveBeenCalledOnce();
  });
});

describe("a signal as the receiver", () => {
  it("registers, removes and dispatches on the signal itself", () => {
    const signal = new AbortSignal();
    const listener = vi.fn<() => void>();
    const event = { type: "abort" } as unknown as EventLike;

    signal.addEventListener("abort", listener);
    signal.dispatchEvent(event as never);
    signal.removeEventListener("abort", listener);

    expect(native.addEventListener.mock.calls[0]!.slice(0, 2)).toEqual([signal, "abort"]);
    expect(native.addEventListener.mock.calls[0]!.slice(3, 5)).toEqual([false, undefined]);
    expect(native.dispatchEvent).toHaveBeenCalledWith(signal, event);
    expect(native.removeEventListener.mock.calls[0]!.slice(0, 2)).toEqual([signal, "abort"]);
  });

  it("throws a TypeError for a plain object", () => {
    const call = () => document.addEventListener.call({}, "abort", () => undefined);

    expect(call).toThrow(TypeError);
  });
});

describe("addEventListener reads its options as properties", () => {
  const target = (): EventTarget => adoptText(5, "x");

  it("takes the signal of a class instance with a getter", () => {
    const signal = new AbortSignal();
    class Options {
      get signal() {
        return signal;
      }
    }

    target().addEventListener("click", () => undefined, new Options() as never);

    expect(native.addEventListener.mock.calls[0]![5]).toBe(signal);
  });

  it("throws a TypeError for an inherited signal that is no signal", () => {
    const options = Object.create({ signal: {} }) as never;

    expect(() => target().addEventListener("click", () => undefined, options)).toThrow(TypeError);
  });

  it("reads capture, once, passive and signal once each, in that order", () => {
    const reads: string[] = [];
    const options = {};
    for (const name of ["signal", "passive", "once", "capture"]) {
      Object.defineProperty(options, name, {
        get() {
          reads.push(name);
          return undefined;
        },
        enumerable: true,
      });
    }

    target().addEventListener("click", () => undefined, options as never);

    expect(reads).toEqual(["capture", "once", "passive", "signal"]);
  });

  it("takes an inherited capture", () => {
    const options = Object.create({ capture: true }) as never;

    target().addEventListener("click", () => undefined, options);

    expect(native.addEventListener.mock.calls[0]![3]).toBe(true);
  });

  it("takes an inherited once", () => {
    const options = Object.create({ once: true }) as never;
    const node = target();
    node.addEventListener("click", () => undefined, options);

    native.addEventListener.mock.calls[0]![2]({});

    expect(native.removeEventListener).toHaveBeenCalledTimes(1);
  });
});
