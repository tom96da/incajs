// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { describe, expect, it, vi } from "vitest";

import { windowTargetId } from "./native.mts";
import type { WindowTargetId } from "./types.mts";

describe("windowTargetId", () => {
  it("asks the host once over two calls", () => {
    const ask = vi.fn<() => WindowTargetId>(() => "window-target" as WindowTargetId);
    vi.stubGlobal("__inca_native__", { windowTargetId: ask });

    windowTargetId();
    windowTargetId();

    expect(ask).toHaveBeenCalledTimes(1);
  });
});
