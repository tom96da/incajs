// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import { callbackIdFor, registeredGroupCount, releaseCallbacks } from "./callbacks.mts";
import { markFreed, registerNode } from "./element/lifecycle.mts";
import { addEventListener, removeEventListener } from "./events.mts";
import { windowTargetId } from "./ffi/native.mts";
import type { Node } from "./element/nodeTypes.mts";
import type { HostCallback, WindowTargetId } from "./ffi/types.mts";

// Ids come from the host, which numbers them in order.
let nextCallbackId = 0;

type Native = typeof globalThis.__inca_native__;

/** The host of the setup file, read before a stub replaces it. It answers `signalId`. */
const host = globalThis.__inca_native__;

const native: Pick<
  Native,
  "addEventListener" | "removeEventListener" | "windowTargetId" | "signalId"
> = {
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
  windowTargetId: vi.fn<Native["windowTargetId"]>(() => "window-target" as WindowTargetId),
  signalId: vi.fn<Native["signalId"]>((value) => host.signalId(value)),
};

/** The handles of the node ids the tests register on, which hold the registrations. */
const handles = [1, 2, 100, 130, 9001, 9002, 9003].map(
  (id) => ({ __node_id: id }) as unknown as Node,
);

beforeEach(() => {
  vi.clearAllMocks();
  nextCallbackId = 0;
  for (const handle of handles) registerNode(handle);
  vi.stubGlobal("__inca_native__", native as unknown as Native);
});

/** The function the host received for the registration at `index`. */
const received = (index = 0): HostCallback =>
  vi.mocked(native.addEventListener).mock.calls.at(index)![2];

describe("addEventListener's callback registry", () => {
  it("records nothing when the native call throws, and registers on the next call", () => {
    vi.mocked(native.addEventListener).mockImplementationOnce(() => {
      throw new Error("node destroyed");
    });
    const listener = vi.fn<() => void>();

    expect(() => addEventListener(1, "click", listener)).toThrow("node destroyed");
    expect(callbackIdFor(1, "click", false, listener)).toBeUndefined();

    addEventListener(1, "click", listener);
    expect(native.addEventListener).toHaveBeenCalledTimes(2);
    expect(callbackIdFor(1, "click", false, listener)).toBe(0);
  });

  it("records the id the host returns", () => {
    vi.mocked(native.addEventListener).mockReturnValueOnce(41);
    const listener = vi.fn<() => void>();

    addEventListener(1, "click", listener);

    expect(callbackIdFor(1, "click", false, listener)).toBe(41);
  });

  it("forwards the recorded id on removal", () => {
    vi.mocked(native.addEventListener).mockReturnValueOnce(41);
    const listener = vi.fn<() => void>();

    addEventListener(1, "click", listener);
    removeEventListener(1, "click", listener);
    expect(native.removeEventListener).toHaveBeenCalledExactlyOnceWith(1, "click", 41);
    expect(callbackIdFor(1, "click", false, listener)).toBeUndefined();
  });

  it("passes the listener to the host as the callback", () => {
    const listener = vi.fn<() => void>();

    addEventListener(1, "click", listener);

    expect(native.addEventListener).toHaveBeenCalledTimes(1);
    const [nodeId, event] = vi.mocked(native.addEventListener).mock.calls[0]!;
    expect(nodeId).toBe(1);
    expect(event).toBe("click");
    const delivered = { type: "click" };
    received()(delivered);
    expect(listener).toHaveBeenCalledExactlyOnceWith(delivered);
  });
});

describe("identity of a registration", () => {
  it("is target, event, capture and function", () => {
    const listener = vi.fn<() => void>();

    addEventListener(1, "click", listener);
    addEventListener(2, "click", listener);
    addEventListener(1, "keydown", listener);
    addEventListener(1, "click", listener, { capture: true });
    addEventListener(1, "click", vi.fn<() => void>());

    expect(native.addEventListener).toHaveBeenCalledTimes(5);
  });

  it("keeps the registrations of a node and window apart", () => {
    const listener = vi.fn<() => void>();

    addEventListener(1, "click", listener);
    addEventListener(windowTargetId(), "click", listener);

    expect(vi.mocked(native.addEventListener).mock.calls.map((call) => call[0])).toEqual([
      1,
      "window-target",
    ]);
  });

  it("ignores a second registration of the same function, node, event and capture", () => {
    const listener = vi.fn<() => void>();
    addEventListener(1, "click", listener, { capture: true });

    addEventListener(1, "click", listener, { capture: true, passive: true, once: true });

    expect(native.addEventListener).toHaveBeenCalledTimes(1);
    expect(native.addEventListener).toHaveBeenCalledWith(
      1,
      "click",
      expect.any(Function),
      true,
      undefined,
      undefined,
    );
  });

  it("registers the same function again once its registration is gone", () => {
    const listener = vi.fn<() => void>();
    addEventListener(1, "click", listener);
    removeEventListener(1, "click", listener);

    addEventListener(1, "click", listener);

    expect(native.addEventListener).toHaveBeenCalledTimes(2);
  });
});

describe("registry groups", () => {
  // Fresh node ids and relative counts, since earlier tests leave registrations behind.
  let base = 0;
  beforeEach(() => {
    base = registeredGroupCount(...handles);
  });

  it("empties when every listener of several nodes is removed", () => {
    const listener = vi.fn<() => void>();
    for (const node of [9001, 9002, 9003]) {
      addEventListener(node, "click", listener);
      addEventListener(node, "click", listener, { capture: true });
    }
    expect(registeredGroupCount(...handles) - base).toBe(6);

    for (const node of [9001, 9002, 9003]) removeEventListener(node, "click", listener);
    expect(registeredGroupCount(...handles) - base).toBe(3);
    for (const node of [9001, 9002, 9003])
      removeEventListener(node, "click", listener, { capture: true });

    expect(registeredGroupCount(...handles) - base).toBe(0);
  });

  it("empties when every registration id is released", () => {
    addEventListener(9001, "click", vi.fn<() => void>());
    addEventListener(9002, "keydown", vi.fn<() => void>());

    releaseCallbacks(vi.mocked(native.addEventListener).mock.results.map((result) => result.value));

    expect(registeredGroupCount(...handles) - base).toBe(0);
  });

  it("ignores a registration id that no listener holds", () => {
    const listener = vi.fn<() => void>();
    addEventListener(9001, "click", listener);

    releaseCallbacks([2_000_000_000]);

    expect(registeredGroupCount(...handles) - base).toBe(1);
    removeEventListener(9001, "click", listener);
  });

  it("releases the registration of a window listener by its id", () => {
    const listener = vi.fn<() => void>();
    addEventListener(windowTargetId(), "click", listener);
    const callbackId = vi.mocked(native.addEventListener).mock.results[0]!.value;

    releaseCallbacks([callbackId]);

    expect(callbackIdFor(windowTargetId(), "click", false, listener)).toBeUndefined();
    expect(registeredGroupCount(...handles)).toBe(base);
  });

  it("registers nothing for a node that has no live handle", () => {
    markFreed([9001]);

    addEventListener(9001, "click", vi.fn<() => void>());

    expect(native.addEventListener).not.toHaveBeenCalled();
  });

  it("keeps a group while another listener of it remains", () => {
    const kept = vi.fn<() => void>();
    addEventListener(9001, "click", kept);
    addEventListener(9001, "click", vi.fn<() => void>());

    removeEventListener(9001, "click", kept);

    expect(registeredGroupCount(...handles) - base).toBe(1);
  });
});

describe("listener objects", () => {
  it("ignores a null listener on add", () => {
    addEventListener(1, "click", null);

    expect(native.addEventListener).not.toHaveBeenCalled();
  });

  it("calls handleEvent with the object as this", () => {
    const seen: unknown[] = [];
    const object = {
      handleEvent(this: unknown, event: unknown) {
        seen.push(this, event);
      },
    };
    addEventListener(1, "click", object);

    received()({
      type: "click",
    });

    expect(seen).toEqual([object, { type: "click" }]);
  });

  it("calls a listener function with the current target as this", () => {
    const seen: unknown[] = [];
    addEventListener(1, "click", function (this: unknown) {
      seen.push(this);
    });
    const currentTarget = { node: 1 };

    received()({
      type: "click",
      currentTarget,
    });

    expect(seen[0]).toBe(currentTarget);
  });

  it("calls a function listener with this undefined without a current target", () => {
    const seen: unknown[] = [];
    addEventListener(1, "click", function (this: unknown) {
      seen.push(this);
    });
    const call = received();

    call();
    call(null);
    call({ type: "click" });

    expect(seen).toEqual([undefined, undefined, undefined]);
  });

  it("calls the handleEvent present at dispatch, not the one present at registration", () => {
    const original = vi.fn<() => void>();
    const object = { handleEvent: original };
    const replaced = vi.fn<() => void>();
    addEventListener(1, "click", object);
    object.handleEvent = replaced;

    received()({
      type: "click",
    });

    expect(original).not.toHaveBeenCalled();
    expect(replaced).toHaveBeenCalledTimes(1);
  });

  it("keys the registration on the object", () => {
    const object = { handleEvent: vi.fn<() => void>() };
    addEventListener(1, "click", object);
    addEventListener(1, "click", object);
    addEventListener(1, "click", { handleEvent: object.handleEvent });
    expect(native.addEventListener).toHaveBeenCalledTimes(2);

    removeEventListener(1, "click", object.handleEvent);
    expect(native.removeEventListener).not.toHaveBeenCalled();

    removeEventListener(1, "click", object);
    expect(native.removeEventListener).toHaveBeenCalledTimes(1);
  });
});

describe("listener options", () => {
  it("forward capture and passive to the host, undefined when absent", () => {
    addEventListener(100, "a", vi.fn<() => void>());
    addEventListener(100, "b", vi.fn<() => void>(), { capture: true });
    addEventListener(100, "c", vi.fn<() => void>(), { passive: true });
    addEventListener(100, "d", vi.fn<() => void>(), { capture: true, passive: true });

    const flags = vi
      .mocked(native.addEventListener)
      .mock.calls.map(([, event, , capture, passive]) => [event, capture, passive]);
    expect(flags).toEqual([
      ["a", false, undefined],
      ["b", true, undefined],
      ["c", false, true],
      ["d", true, true],
    ]);
  });

  it("run a once listener a single time and free its registration before it runs", () => {
    const listener = vi.fn<() => void>(() => {
      expect(native.removeEventListener).toHaveBeenCalledTimes(1);
    });
    addEventListener(1, "click", listener, { once: true });
    const callbackId = vi.mocked(native.addEventListener).mock.results[0]!.value;

    received()({ type: "click" });

    expect(listener).toHaveBeenCalledExactlyOnceWith({ type: "click" });
    expect(native.removeEventListener).toHaveBeenCalledExactlyOnceWith(1, "click", callbackId);
  });

  it("let a once listener register itself again from inside its run", () => {
    const listener = vi.fn<() => void>(() =>
      addEventListener(1, "click", listener, { once: true }),
    );
    addEventListener(1, "click", listener, { once: true });

    received()();

    expect(native.addEventListener).toHaveBeenCalledTimes(2);
  });

  it("free a once listener of a capture registration through its own capture flag", () => {
    addEventListener(1, "click", vi.fn<() => void>(), { once: true, capture: true });
    const callbackId = vi.mocked(native.addEventListener).mock.results[0]!.value;

    received()();

    expect(native.removeEventListener).toHaveBeenCalledExactlyOnceWith(1, "click", callbackId);
  });
});

describe("removeEventListener", () => {
  it("forgets the registration of that function only", () => {
    const listener = vi.fn<() => void>();
    const other = vi.fn<() => void>();
    addEventListener(1, "click", listener);
    addEventListener(1, "click", other);
    const [listenerId, otherId] = vi
      .mocked(native.addEventListener)
      .mock.results.map((result) => result.value);

    removeEventListener(1, "click", listener);

    expect(native.removeEventListener).toHaveBeenCalledExactlyOnceWith(1, "click", listenerId);
    expect(callbackIdFor(1, "click", false, listener)).toBeUndefined();
    expect(callbackIdFor(1, "click", false, other)).toBe(otherId);
  });

  it("selects the registration by capture", () => {
    const listener = vi.fn<() => void>();
    addEventListener(130, "click", listener);
    addEventListener(130, "click", listener, { capture: true });
    const [plainId, captureId] = vi
      .mocked(native.addEventListener)
      .mock.results.map((result) => result.value);

    removeEventListener(130, "click", listener, { capture: true });

    expect(native.removeEventListener).toHaveBeenCalledExactlyOnceWith(130, "click", captureId);
    expect(callbackIdFor(130, "click", false, listener)).toBe(plainId);
    expect(callbackIdFor(130, "click", true, listener)).toBeUndefined();
  });

  it("changes nothing when no registration matches", () => {
    const listener = vi.fn<() => void>();
    addEventListener(1, "click", listener);

    removeEventListener(1, "click", listener, { capture: true });
    removeEventListener(1, "click", vi.fn<() => void>());
    removeEventListener(1, "keydown", listener);
    removeEventListener(2, "click", listener);
    removeEventListener(999, "click", listener);

    expect(native.removeEventListener).not.toHaveBeenCalled();
    expect(callbackIdFor(1, "click", false, listener)).toBeDefined();
  });
});

describe("latestEventId", () => {
  // A fresh module per test, so the tracker starts at 0.
  let tracked: typeof import("./events.mts");
  beforeEach(async () => {
    vi.resetModules();
    tracked = await import("./events.mts");
    (await import("./element/lifecycle.mts")).registerNode(handles[0]!);
  });

  const fire = (event: unknown): void => {
    received(-1)(event);
  };

  it("tracks the highest eventId a listener has received, before it runs", () => {
    const seen: number[] = [];
    tracked.addEventListener(1, "click", () => seen.push(tracked.latestEventId()));
    expect(tracked.latestEventId()).toBe(0);
    fire({ eventId: 5 });
    fire({ eventId: 7 });
    fire({ eventId: 6 });

    expect(seen).toEqual([5, 7, 7]);
    expect(tracked.latestEventId()).toBe(7);
  });

  it.each([[undefined], [null], [3], [{}], [{ eventId: "9" }]])(
    "ignores an argument with no numeric eventId (%o)",
    (event) => {
      tracked.addEventListener(1, "click", vi.fn<() => void>());

      fire(event);

      expect(tracked.latestEventId()).toBe(0);
    },
  );
});

describe("a signal as the target", () => {
  it("keeps two signals apart: the same listener registers on both and leaves one at a time", () => {
    vi.clearAllMocks();
    const first = new AbortSignal();
    const second = new AbortSignal();
    const listener = vi.fn<() => void>();

    addEventListener(first as never, "abort", listener);
    addEventListener(second as never, "abort", listener);
    removeEventListener(first as never, "abort", listener);

    expect(native.addEventListener).toHaveBeenCalledTimes(2);
    expect(native.removeEventListener).toHaveBeenCalledTimes(1);
    expect(vi.mocked(native.removeEventListener).mock.calls[0]![0]).toBe(first);
    expect(callbackIdFor(second as never, "abort", false, listener)).toBeDefined();
  });
});

describe("the signal option", () => {
  const listener = (): (() => void) => vi.fn<() => void>();

  it.each([
    ["an empty object", {}],
    ["null", null],
    ["a number", 5],
    ["a string", "x"],
    ["a forged signal", Object.create(AbortSignal.prototype) as object],
    ["a plain event target", Object.create(Object.getPrototypeOf(AbortSignal.prototype) as object)],
  ])("throws a TypeError for %s", (_name, signal) => {
    expect(() => addEventListener(1, "click", listener(), { signal: signal as never })).toThrow(
      new TypeError(
        "the signal option is not an AbortSignal. pass the signal of an AbortController",
      ),
    );
  });

  it("accepts an undefined signal", () => {
    addEventListener(1, "click", listener(), { signal: undefined });

    expect(native.addEventListener).toHaveBeenCalledTimes(1);
  });

  it("accepts a signal", () => {
    addEventListener(1, "click", listener(), { signal: new AbortSignal() });

    expect(native.addEventListener).toHaveBeenCalledTimes(1);
  });

  it("is not changed by a script that replaces the global AbortSignal", () => {
    const signal = new AbortSignal();
    vi.stubGlobal("AbortSignal", class {});
    addEventListener(1, "click", listener(), { signal });

    expect(native.addEventListener).toHaveBeenCalledTimes(1);
  });

  it("reads the option once", () => {
    const signal = new AbortSignal();
    let reads = 0;
    const options = {
      get signal() {
        return ++reads === 1 ? signal : {};
      },
    };

    addEventListener(1, "click", listener(), options as never);

    expect([reads, vi.mocked(native.addEventListener).mock.calls[0]![5]]).toEqual([1, signal]);
  });

  it("checks the option before the null listener", () => {
    expect(() => addEventListener(1, "click", null, { signal: {} as never })).toThrow(TypeError);
  });

  it("hands the signal to the host as the sixth argument", () => {
    const signal = new AbortSignal();

    addEventListener(1, "click", listener(), { signal });

    expect(vi.mocked(native.addEventListener).mock.calls[0]![5]).toBe(signal);
  });

  it("registers no callback when the host answers null", () => {
    vi.mocked(native.addEventListener).mockImplementationOnce(() => null);
    const fn = listener();
    const groups = registeredGroupCount(...handles);

    addEventListener(1, "click", fn, { signal: new AbortSignal() });

    expect(callbackIdFor(1, "click", false, fn)).toBeUndefined();
    expect(registeredGroupCount(...handles)).toBe(groups);
  });

  it("does not call the host for a duplicate registration", () => {
    const fn = listener();
    addEventListener(1, "click", fn);

    addEventListener(1, "click", fn, { signal: new AbortSignal() });

    expect(native.addEventListener).toHaveBeenCalledTimes(1);
  });

  it("is ignored by removeEventListener", () => {
    const fn = listener();
    addEventListener(1, "click", fn);

    removeEventListener(1, "click", fn, { signal: new AbortSignal() } as never);

    expect(native.removeEventListener).toHaveBeenCalledTimes(1);
  });

  it("removes a once listener that has a signal when it runs", () => {
    const signal = new AbortSignal();
    addEventListener(1, "click", listener(), { once: true, signal });

    received()({});

    expect(native.removeEventListener).toHaveBeenCalledTimes(1);
    expect(vi.mocked(native.addEventListener).mock.calls[0]![5]).toBe(signal);
  });

  it("lets a once listener remove itself after the options object changed", () => {
    const options = { once: true, capture: true } as { once?: boolean; capture?: boolean };
    addEventListener(1, "click", listener(), options);
    options.capture = false;

    received()({});

    expect(native.removeEventListener).toHaveBeenCalledTimes(1);
  });
});
