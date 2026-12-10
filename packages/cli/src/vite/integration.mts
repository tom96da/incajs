// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import type { PluginOption } from "vite";

import { injectNames } from "./inject.mts";
import { requirePeers } from "./requirePeers.mts";
import { styleToElements } from "./style.mts";
import { rejectUnsupported } from "./unsupported.mts";
import type { AdapterCore, Frontend } from "../adapterCore.mts";

/**
 * The plugins that a frontend adds to a Vite config: its own, the ones that turn stylesheets into
 * calls of the style module, the peer check, the refusal of unsupported features and the import of
 * the injected names. Calls `plugins` once.
 * @param core - the CLI logic the adapter uses
 * @param plugins - makes the Vite plugins of the frontend
 * @param frontend - the frontend to bundle
 * @param root - the root of the Vite project
 * @returns the plugins, in the order they run
 */
export function integrationPlugins(
  core: AdapterCore,
  plugins: () => PluginOption[],
  frontend: Frontend,
  root: string,
): PluginOption[] {
  return [
    ...plugins(),
    ...styleToElements(frontend.styleModule, root),
    requirePeers(core, frontend.peers),
    rejectUnsupported(core),
    injectNames(frontend.inject),
  ];
}
