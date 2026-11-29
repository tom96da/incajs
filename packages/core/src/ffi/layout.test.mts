// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import { layoutOf, scrollIntoViewNode, scrollNode, scrollOf } from "./layout.mts";

type Native = typeof globalThis.__inca_native__;

const native: Pick<Native, "layoutOf" | "scrollOf" | "scrollNode" | "scrollIntoViewNode"> = {
  layoutOf: vi.fn<
    (
      nodeId: number,
    ) => readonly [number, number, number, number, number, number, number, number, number] | null
  >(() => null),
  scrollOf: vi.fn<(nodeId: number) => readonly [number, number, number, number] | null>(() => null),
  scrollNode: vi.fn<(nodeId: number, left: number | null, top: number | null) => void>(),
  scrollIntoViewNode: vi.fn<(nodeId: number, block: string, inline: string) => void>(),
};

beforeEach(() => {
  vi.clearAllMocks();
  vi.stubGlobal("__inca_native__", native as unknown as Native);
});

describe("wrapper functions forward to __inca_native__", () => {
  it("layoutOf", () => {
    vi.mocked(native.layoutOf).mockReturnValueOnce([1, 2, 3, 4, 0, 5, 6, 7, 8]);
    expect(layoutOf(1)).toEqual([1, 2, 3, 4, 0, 5, 6, 7, 8]);
    expect(native.layoutOf).toHaveBeenCalledWith(1);
  });

  it("scrollOf", () => {
    vi.mocked(native.scrollOf).mockReturnValueOnce([1, 2, 3, 4]);
    expect(scrollOf(1)).toEqual([1, 2, 3, 4]);
    expect(native.scrollOf).toHaveBeenCalledWith(1);
  });

  it("scrollNode", () => {
    scrollNode(1, 5, null);
    expect(native.scrollNode).toHaveBeenCalledWith(1, 5, null);
  });

  it("scrollIntoViewNode", () => {
    scrollIntoViewNode(1, "center", "end");
    expect(native.scrollIntoViewNode).toHaveBeenCalledWith(1, "center", "end");
  });
});
