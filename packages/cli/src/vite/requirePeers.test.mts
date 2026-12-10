// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { describe, expect, it } from "vitest";

import * as core from "../adapterCore.mts";
import { requirePeers } from "./requirePeers.mts";

type Context = { resolve: (...args: unknown[]) => Promise<unknown> };
type ResolveId = (
  this: Context,
  id: string,
  importer: string | undefined,
  options: object,
) => Promise<unknown>;

const PEERS = ["@alpha/core", "@alpha/dom"];

/** The `resolveId` hook of a plugin that requires `PEERS`. */
function resolveIdOfPlugin(): ResolveId {
  return requirePeers(core, PEERS).resolveId as unknown as ResolveId;
}

const unresolved: Context = { resolve: async () => null };

describe("requirePeers", () => {
  it("leaves another id to the resolver without resolving it", async () => {
    const resolveId = resolveIdOfPlugin();
    let asked = false;
    const context: Context = {
      resolve: async () => {
        asked = true;
        return null;
      },
    };

    const result = await resolveId.call(context, "left-pad", undefined, {});

    expect(result).toBeNull();
    expect(asked).toBe(false);
  });

  it.each(PEERS)("lets an installed %s through", async (peer) => {
    const resolveId = resolveIdOfPlugin();
    const context: Context = { resolve: async () => ({ id: `/node_modules/${peer}` }) };

    const result = await resolveId.call(context, peer, undefined, {});

    expect(result).toBeNull();
  });

  it.each(PEERS)("resolves %s again for the same importer, skipping itself", async (peer) => {
    const resolveId = resolveIdOfPlugin();
    let seen: unknown[] = [];
    const context: Context = {
      resolve: async (...args) => {
        seen = args;
        return { id: `/node_modules/${peer}` };
      },
    };

    await resolveId.call(context, peer, "/app/src/main.mts", { isEntry: false });

    expect(seen).toEqual([peer, "/app/src/main.mts", { isEntry: false, skipSelf: true }]);
  });

  it.each(PEERS)("throws the install command when %s does not resolve", async (peer) => {
    const resolveId = resolveIdOfPlugin();

    await expect(resolveId.call(unresolved, peer, undefined, {})).rejects.toThrow(
      `ERR_INCA_PEER_NOT_FOUND: ${peer} can't be resolved. add it to the app's dependencies`,
    );
  });

  it("throws the install command when Vite stands in for an optional peer", async () => {
    const resolveId = resolveIdOfPlugin();
    const context: Context = {
      resolve: async () => ({ id: `__vite-optional-peer-dep:${PEERS[0]}:alpha-pkg` }),
    };

    await expect(resolveId.call(context, PEERS[0]!, undefined, {})).rejects.toThrow(
      `ERR_INCA_PEER_NOT_FOUND: ${PEERS[0]} can't be resolved.`,
    );
  });
});
