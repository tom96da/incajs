// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { transformWithOxc } from "vite";
import type { Plugin } from "vite";

import type { Frontend } from "../adapterCore.mts";

const EXTENSIONS = new Set(["js", "mjs", "cjs", "jsx", "ts", "mts", "cts", "tsx", "vue"]);

/**
 * Adds an import for each free name of `inject` that a module uses. Runs in the build and in the
 * development server, after the frontend's and the TypeScript transforms. The injected modules
 * resolve from the app root.
 *
 * @param names - the names to bind, each with the module and the export it comes from
 */
export function injectNames(names: Frontend["inject"]): Plugin {
  const modules = Object.values(names).map(([module]) => module);
  return {
    name: "inca:inject",
    enforce: "post",
    config: () => ({ resolve: { dedupe: modules } }),
    async transform(code, id) {
      const extension = id.split("?")[0]!.split(".").pop()!;
      if (!EXTENSIONS.has(extension)) return null;
      if (!Object.keys(names).some((name) => code.includes(name))) return null;
      const result = await transformWithOxc(code, id, {
        lang: "js",
        inject: names as Record<string, [string, string]>,
      });
      return { code: result.code, map: result.map };
    },
  };
}
