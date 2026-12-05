// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import type { IncaConfig } from "./types.mts";

export { defaultConfig } from "./defaults.mts";
export type { DevConfig, IncaConfig } from "./types.mts";

/**
 * Type-completion helper for `inca.config.ts`. An identity function at
 * runtime.
 *
 * @example
 * ```ts
 * import vite from "@incajs/cli/vite";
 * import vuePlugin from "@vitejs/plugin-vue";
 * import vue from "incajs/vue";
 *
 * import { defineConfig } from "@incajs/cli";
 *
 * export default defineConfig({
 *   frontend: vue(),
 *   bundler: vite({ plugins: [vuePlugin()] }),
 *   productName: "Click Counter",
 *   identifier: "com.example.click-counter",
 * });
 * ```
 */
export const defineConfig = (config: IncaConfig) => config;
