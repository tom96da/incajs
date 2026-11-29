// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import { document } from "../src/document.mts";
import { windowHandle } from "../src/element/handle.mts";
import { window } from "../src/window.mts";
import { nativeStub } from "./setup.mts";
import type { HostCallback } from "../src/ffi/index.mts";

// Ids come from the host, which numbers them in order.
let nextCallbackId = 0;

const native = {
  addEventListener: vi.fn<
    (
      target: number | string,
      event: string,
      callback: HostCallback,
      capture?: boolean,
      passive?: boolean,
    ) => number
  >(() => nextCallbackId++),
  removeEventListener: vi.fn<
    (target: number | string, event: string, callbackId: number) => boolean
  >(() => true),
  dispatchEvent: vi.fn<(target: number | string, event: unknown) => boolean>(() => true),
};

beforeEach(() => {
  vi.clearAllMocks();
  nextCallbackId = 0;
  vi.stubGlobal("__inca_native__", nativeStub(native as never));
});

describe("window", () => {
  it("is the handle that windowHandle returns on every call", () => {
    expect(windowHandle()).toBe(window);
  });

  it("is an instance of Window", () => {
    expect(window).toBeInstanceOf(Window);
  });

  it("has no own property", () => {
    expect(Reflect.ownKeys(window)).toEqual([]);
  });

  it.each([
    ["a node", () => document],
    ["an object of the window prototype", () => Object.create(Window.prototype) as object],
  ])("throws a TypeError for a receiver that is not the window, %s", (_name, make) => {
    const onfocus = Object.getOwnPropertyDescriptor(Window.prototype, "onfocus")!;

    expect(() => onfocus.get!.call(make())).toThrow(
      new TypeError("the receiver is not a Window. call the method on an instance"),
    );
  });

  it("listens on the window target", () => {
    const listener = vi.fn<() => void>();

    window.addEventListener("keydown", listener);
    const callbackId = native.addEventListener.mock.results[0]!.value;
    window.removeEventListener("keydown", listener);

    expect(native.addEventListener).toHaveBeenCalledWith(
      "window-target",
      "keydown",
      expect.any(Function),
      false,
      undefined,
      undefined,
    );
    expect(native.removeEventListener).toHaveBeenCalledExactlyOnceWith(
      "window-target",
      "keydown",
      callbackId,
    );
  });

  it("returns the host's answer to a dispatch at the window target", () => {
    const event = new Event("x");
    native.dispatchEvent.mockReturnValueOnce(false);

    expect(window.dispatchEvent(event)).toBe(false);
    expect(native.dispatchEvent).toHaveBeenCalledExactlyOnceWith("window-target", event);
  });

  it("takes a listener that declares the event fields it reads", () => {
    const keys: string[] = [];
    window.addEventListener("keydown", (event: { key: string }) => keys.push(event.key));

    native.addEventListener.mock.calls[0]![2]({ key: "a" });

    expect(keys).toEqual(["a"]);
  });

  it("runs an onfocus handler as a listener of the window", () => {
    const seen: unknown[] = [];

    window.onfocus = function (this: unknown) {
      seen.push(this);
    };
    native.addEventListener.mock.calls[0]![2]({ currentTarget: window });

    expect(native.addEventListener).toHaveBeenCalledExactlyOnceWith(
      "window-target",
      "focus",
      expect.any(Function),
      false,
      undefined,
      undefined,
    );
    expect(seen[0]).toBe(window);
  });
});
