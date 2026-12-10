// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import type { Plugin } from "vite";

import type { AdapterCore } from "../adapterCore.mts";

/** Vite stands in for an optional peer it can't find with an id of its own. */
const OPTIONAL_PEER_PREFIX = "__vite-optional-peer-dep:";

/** The error for the package `id` that can't be resolved. */
function unresolvable(core: AdapterCore, id: string): Error {
  // The code is repeated in the message: the bundler re-wraps the
  // error and keeps only its text.
  const code = "ERR_INCA_PEER_NOT_FOUND";
  return new core.IncaError(
    code,
    `${code}: ${id} can't be resolved. add it to the app's dependencies`,
  );
}

/**
 * Fails the build, naming the peer to add to the app's dependencies, when the app can't resolve a
 * peer of the frontend.
 */
export function requirePeers(core: AdapterCore, peers: readonly string[]): Plugin {
  return {
    name: "inca:require-peers",
    enforce: "pre",
    async resolveId(id, importer, options) {
      if (!peers.includes(id)) return null;
      const resolved = await this.resolve(id, importer, { ...options, skipSelf: true });
      if (resolved && !resolved.id.startsWith(OPTIONAL_PEER_PREFIX)) return null;
      throw unresolvable(core, id);
    },
  };
}
