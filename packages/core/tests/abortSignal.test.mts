// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { describe, expect, it, vi } from "vitest";

import { collectGarbage } from "./gc.mts";
import { nativeStub } from "./setup.mts";
import "../src/document.mts";
import "../src/abortSignal.mts";

describe("the collection of a signal", () => {
  it("frees a signal with a once listener and an onabort that nothing refers to", async () => {
    let next = 0;
    vi.stubGlobal(
      "__inca_native__",
      nativeStub({
        addEventListener: () => ++next,
        removeEventListener: () => true,
      } as never),
    );
    let ref: WeakRef<object>;
    (() => {
      const signal = new AbortSignal();
      signal.addEventListener("abort", () => undefined, { once: true });
      signal.onabort = () => undefined;
      ref = new WeakRef(signal);
    })();

    await collectGarbage(() => ref.deref() === undefined);

    expect(ref.deref()).toBeUndefined();
  });
});

describe("the collection of a signal with a once listener registered with the signal option", () => {
  it("frees the signal when nothing refers to it", async () => {
    let next = 0;
    vi.stubGlobal(
      "__inca_native__",
      nativeStub({
        addEventListener: () => ++next,
        removeEventListener: () => true,
      } as never),
    );
    let ref: WeakRef<object>;
    (() => {
      const signal = new AbortSignal();
      signal.addEventListener("abort", () => undefined, { once: true, signal });
      ref = new WeakRef(signal);
    })();

    await collectGarbage(() => ref.deref() === undefined);

    expect(ref.deref()).toBeUndefined();
  });
});
