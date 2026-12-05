// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import vuePlugin from "@vitejs/plugin-vue";

import { vite } from "../../packages/cli/src/vite/index.mts";
import { vue } from "../../packages/core/src/vue/index.mts";
import type { Bundler } from "../../packages/cli/src/types.mts";
import type { VueFrontend } from "../../packages/core/src/vue/index.mts";

/** The frontend of the apps that the tests bundle. */
export const frontend: VueFrontend = vue();

/** The bundler of the apps that the tests bundle. */
export const bundler: Bundler = vite({ plugins: () => [vuePlugin()] });
