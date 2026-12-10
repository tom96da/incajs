// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import dedent from "ts-dedent";

import { incajs } from "../../package.json" with { type: "json" };

/** The description of the Vue frontend that a config hands to the CLI. */
export interface VueFrontend {
  /** The packages the app provides for the frontend. A build fails when one can't be resolved. */
  readonly peers: readonly string[];
  /** The file name in `src/` that is a whole app. */
  readonly appFile: string;
  /**
   * @param appImport - the import specifier of the app file, quoted as source text
   * @returns the source of the entry that mounts the app
   */
  entryCode(appImport: string): string;
  /** The free names every module binds to an export of a module. */
  readonly inject: Readonly<Record<string, readonly [module: string, exportName: string]>>;
  /** The module that exports `updateStyle(id, css)` and `removeStyle(id)`. */
  readonly styleModule: string;
}

/**
 * Describes a Vue app for the CLI: the packages it needs, its app file, its entry and the names
 * and style module the bundle binds.
 * @returns the frontend, for the `frontend` field of `inca.config.ts`
 */
export function vue(): VueFrontend {
  return {
    peers: incajs.frontends.vue.peers,
    appFile: "App.vue",
    entryCode: (appImport) => dedent`
      import { createIncaApp } from "incajs/vue";
      import App from ${appImport};
      createIncaApp(App).mount();
    `,
    inject: { document: ["incajs", "document"], window: ["incajs", "window"] },
    styleModule: "incajs/style",
  };
}
