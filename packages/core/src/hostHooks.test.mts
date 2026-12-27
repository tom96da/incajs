// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { describe, expect, it, vi } from "vitest";

describe("a module of core loaded without the natives", () => {
  it.each([
    ["callbacks.mts", () => import("./callbacks.mts"), () => globalThis.__inca_released__],
    ["targets.mts", () => import("./targets.mts"), () => globalThis.__inca_targets__],
    [
      "abortSignal.mts",
      () => import("./abortSignal.mts"),
      () => Object.getOwnPropertyDescriptor(AbortSignal.prototype, "onabort"),
    ],
    [
      "element/handle.mts",
      () => import("./element/handle.mts"),
      () => globalThis.__inca_set_option__,
    ],
  ])("%s leaves what it defines as it was", async (_name, load, observe) => {
    vi.stubGlobal("__inca_native__", undefined);
    vi.resetModules();
    const before = observe();

    await load();

    expect(observe()).toEqual(before);
  });
});
