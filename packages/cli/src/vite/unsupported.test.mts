// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import path from "node:path";

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { Plugin } from "vite";

import * as core from "../adapterCore.mts";
import { UNSUPPORTED, rejectUnsupported } from "./unsupported.mts";
import type { UnsupportedFeature } from "./unsupported.mts";

const ALPHA: UnsupportedFeature = {
  code: "ERR_INCA_TEST_ALPHA",
  name: "an alpha block",
  matches: (id) => id.includes("type=style"),
  hint: "use a beta block",
};

/** A test lists one entry on top of the existing ones and restores the list afterwards. */
const listed = UNSUPPORTED as UnsupportedFeature[];
let before: UnsupportedFeature[];

beforeEach(() => {
  before = [...listed];
  listed.push(ALPHA);
});

afterEach(() => {
  listed.splice(0, listed.length, ...before);
});

/** Calls the `transform` hook of the plugin on `id`. */
function transformOf(id: string): unknown {
  const plugin = rejectUnsupported(core) as Plugin;
  return (plugin.transform as (code: string, id: string) => unknown)("", id);
}

describe("rejectUnsupported", () => {
  it("rejects an id that a listed entry matches", () => {
    const id = path.join(process.cwd(), "A.vue?vue&type=style");

    expect(() => transformOf(id)).toThrow(
      "ERR_INCA_TEST_ALPHA: A.vue uses an alpha block, unsupported for now: use a beta block",
    );
  });

  it("lets every other id through", () => {
    expect(transformOf("/app/main.ts")).toBeNull();
  });
});
