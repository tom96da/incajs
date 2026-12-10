// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { describe, expect, it } from "vitest";
import type { Plugin } from "vite";

import * as core from "../adapterCore.mts";
import { integrationPlugins } from "./integration.mts";
import type { Frontend } from "../adapterCore.mts";

const frontend: Frontend = {
  peers: [],
  appFile: "App.alpha",
  entryCode: () => "",
  inject: {},
  styleModule: "alpha-style",
};

describe("integrationPlugins", () => {
  it("puts the plugins of the config first", () => {
    const names = integrationPlugins(core, () => [{ name: "alpha-plugin" }], frontend, "/app").map(
      (plugin) => (plugin as Plugin).name,
    );

    expect(names).toEqual([
      "alpha-plugin",
      "inca:style-collect",
      "inca:style-apply",
      "inca:require-peers",
      "inca:reject-unsupported",
      "inca:inject",
    ]);
  });
});
