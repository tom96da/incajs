// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import type { PluginOption } from "vite";

import * as adapterCore from "../adapterCore.mts";
import { createViteBundler } from "./createBundler.mts";
import type { Bundler } from "../adapterCore.mts";

/** The options of {@link vite}. */
export interface ViteOptions {
  /**
   * The Vite plugins of the frontend, such as the plugin of `@vitejs/plugin-vue` with its options.
   * A function makes a fresh list for each build, watch and HMR session.
   */
  plugins?: PluginOption[] | (() => PluginOption[]);
}

/**
 * The Vite bundler, for the `bundler` field of `inca.config.ts`.
 *
 * @param options - the options
 * @param options.plugins - the Vite plugins of the frontend
 * @returns the bundler
 */
export function vite({ plugins = [] }: ViteOptions = {}): Bundler {
  return createViteBundler(adapterCore, typeof plugins === "function" ? plugins : () => plugins);
}
