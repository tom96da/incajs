// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import type { PluginOption } from "vite";

import { build } from "./build.mts";
import { hmr } from "./hmr.mts";
import { watch } from "./watch.mts";
import type { AdapterCore, Bundler } from "../adapterCore.mts";

/**
 * The Vite adapter.
 * @param core - the CLI logic the adapter uses
 * @param plugins - makes the Vite plugins of the frontend, once for each build, watch and HMR
 *   session
 */
export function createViteBundler(core: AdapterCore, plugins: () => PluginOption[]): Bundler {
  return {
    watch: (options) => watch(core, plugins, options),
    build: (options) => build(core, plugins, options),
    hmr: (options) => hmr(core, plugins, options),
  };
}
