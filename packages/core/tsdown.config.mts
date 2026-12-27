// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { defineConfig } from "tsdown";

const tsgo = { moduleUrl: import.meta.resolve("@typescript/native") };

export default defineConfig([
  {
    entry: {
      index: "src/index.mts",
      vue: "src/vue/index.mts",
      "vue-runtime": "src/vue/runtime.mts",
      style: "src/style.mts",
    },
    format: "esm",
    fixedExtension: false,
    tsconfig: "tsconfig.runtime.json",
    deps: { neverBundle: ["@vue/runtime-core", "@vue/runtime-dom"] },
    dts: { generator: "tsgo", tsgo },
    failOnWarn: "ci-only",
    clean: true,
    copy: [
      { from: "src/globals.d.mts", to: "dist" },
      { from: "src/selectGlobals.d.mts", to: "dist" },
    ],
    publint: true,
    attw: { level: "error" },
    minify: true,
    outputOptions: {
      chunkFileNames: "chunks/[name]-[hash].js",
      codeSplitting: {
        groups: [
          {
            name: "hooks",
            test: /packages\/core\/src\/(callbacks|targets|abortSignal|element\/handle)\.mts$/,
          },
        ],
      },
    },
  },
  // The bundle inca-tests loads, outside `dist` so the package does not ship it.
  {
    entry: { rendererCore: "src/rendererCore.mts" },
    format: "esm",
    fixedExtension: false,
    tsconfig: "tsconfig.runtime.json",
    outDir: "dist-test",
    dts: false,
    clean: true,
    failOnWarn: "ci-only",
  },
]);
