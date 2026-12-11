// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { transformWithOxc } from "vite";
import type { Plugin } from "vite";

import type { Frontend } from "../adapterCore.mts";

/** The script extensions that every module of a frontend may have. */
const EXTENSIONS = ["js", "mjs", "cjs", "jsx", "ts", "mts", "cts", "tsx"];

/**
 * Adds an import for each free name of `inject` that a module uses. Runs in the build and in the
 * development server, after the frontend's and the TypeScript transforms, on script modules and on
 * the modules with the extension of the frontend's app file. The injected modules resolve from the
 * app root.
 *
 * @param frontend - the frontend, whose `inject` names the modules and exports to bind
 */
export function injectNames(frontend: Frontend): Plugin {
  const names = frontend.inject;
  const extensions = new Set([...EXTENSIONS, frontend.appFile.split(".").pop()!]);
  const modules = Object.values(names).map(([module]) => module);
  return {
    name: "inca:inject",
    enforce: "post",
    config: () => ({ resolve: { dedupe: modules } }),
    async transform(code, id) {
      const extension = id.split("?")[0]!.split(".").pop()!;
      if (!extensions.has(extension)) return null;
      if (!Object.keys(names).some((name) => code.includes(name))) return null;
      const result = await transformWithOxc(code, id, {
        lang: "js",
        inject: names as Record<string, [string, string]>,
      });
      return { code: result.code, map: result.map };
    },
  };
}
