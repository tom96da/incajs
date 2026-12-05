// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import type { Bundler, Frontend } from "../types.mts";
import type { ModuleReference } from "./moduleReference.mts";

/**
 * An app's own `inca.config.ts` (or `.js`/`.json`), loaded by `@incajs/cli`.
 * `package.json`'s `"inca"` key still works as a fallback, but is
 * deprecated. This file wins where both are present.
 */
export interface IncaConfig {
  /** Path to an icon file, resolved from the app's root directory. */
  icon?: string;
  /**
   * A reverse-DNS-style unique id, e.g. macOS's `CFBundleIdentifier`.
   * @default a generated `org.inca.<slug>`
   */
  identifier?: string;
  /**
   * The app's display name.
   * @default package.json's "name", with any npm scope stripped
   */
  productName?: string;
  /**
   * The packaged app's version.
   * @default package.json's own "version"
   */
  version?: string;
  /**
   * The app's entry point.
   * @default resolved automatically: a committed `src/main.mts`,
   * `src/main.ts` or `src/main.js`, or the app file of the frontend wrapped
   * in a synthesized one
   */
  entry?: string;
  /**
   * Where a build's output is written.
   * @default "dist"
   */
  outDir?: string;
  /** How the app is written and started, such as the frontend of `incajs/vue`. */
  frontend: Frontend | ModuleReference;
  /** What bundles the app, such as the bundler of `@incajs/cli/vite`. */
  bundler: Bundler | ModuleReference;
  /**
   * Whether `inca build` and `inca package` write `bundle.js.map` beside
   * the bundle. `inca dev` always writes it.
   * @default false
   */
  sourcemap?: boolean;
  /** The window the app opens in. */
  window?: WindowConfig;
  /** What only `inca dev` applies. */
  dev?: DevConfig;
}

/** What only `inca dev` applies. See {@link IncaConfig.dev}. */
export interface DevConfig {
  /**
   * How an error's stack names a source file: from the app's root, or by its full path.
   * @default "relative"
   */
  stackPaths?: "relative" | "absolute";
  /**
   * Whether `inca dev` applies an edit by replacing the module that changed. `false` reloads the
   * whole app on every edit.
   * @default true
   */
  hmr?: boolean;
}

/** What an app declares about its window. See {@link IncaConfig.window}. */
export interface WindowConfig {
  /**
   * Initial width, in pixels. Falls back to the width the app's root
   * element declares, then to this default.
   * @default 800
   */
  width?: number;
  /**
   * Initial height, in pixels. Falls back to the height the app's root
   * element declares, then to this default.
   * @default 600
   */
  height?: number;
  /**
   * The window's title.
   * @default the app's productName
   */
  title?: string;
  /**
   * Whether a user can resize the window.
   * @default false
   */
  resizable?: boolean;
  /** Smallest width the window can be, in pixels. It opens at least this wide. */
  minWidth?: number;
  /** Smallest height the window can be, in pixels. It opens at least this tall. */
  minHeight?: number;
}
