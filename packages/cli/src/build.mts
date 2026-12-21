// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import path from "node:path";

import { withAppRoot } from "./config/appRoot.mts";
import {
  assertOutDir,
  loadIncaConfig,
  requireStack,
  resolveBuildConfig,
  resolveRuntimeConfig,
} from "./config/loader.mts";
import { entryRoot, resolveEntry } from "./entry.mts";
import type { ResolvedBuildConfig, RuntimeConfig } from "./config/loader.mts";
import type { Bundler, BuildOutput, Frontend } from "./types.mts";

export interface BuildAppOptions {
  /** The app's root directory. Defaults to `process.cwd()`. */
  cwd?: string;
  /**
   * The app's entry point. Defaults to resolving it automatically: a
   * committed `src/main.mts`, `src/main.ts` or `src/main.js`, or the app file of the frontend
   * wrapped in a synthesized one.
   */
  entry?: string;
  /** Overrides `bundler` of `inca.config.ts`. */
  bundler?: Bundler;
  /** Overrides `frontend` of `inca.config.ts`. */
  frontend?: Frontend;
  /** An already-resolved config. It lets `packageApp` avoid loading it twice. */
  config?: ResolvedBuildConfig;
  /** Writes `bundle.js.map` beside the bundle. Overrides the config's `sourcemap` when set. */
  sourcemap?: boolean;
  /** What the build carries for the host to read. Resolved from the app's config when absent. */
  runtimeConfig?: RuntimeConfig;
  /** Where the bundler's own output goes. Defaults to `process.stdout`. */
  stdout?: NodeJS.WritableStream;
  /** Where the bundler's warnings and errors go. Defaults to `process.stderr`. */
  stderr?: NodeJS.WritableStream;
}

/**
 * Builds the app once through the same bundler `dev` uses, and returns what
 * it wrote. Rejects on failure.
 */
export async function build(options: BuildAppOptions = {}): Promise<BuildOutput> {
  const cwd = options.cwd ?? process.cwd();
  const loaded = options.config ? undefined : await loadIncaConfig(cwd);
  const config = options.config ?? (await resolveBuildConfig(cwd, loaded));
  const outDir = path.resolve(cwd, config.outDir);
  const { frontend, bundler } = requireStack(config, options);

  const entry = options.entry ?? config.entry ?? (await resolveEntry(cwd, frontend));
  await assertOutDir(cwd, outDir, entry);
  const runtimeConfig = options.runtimeConfig ?? (await resolveRuntimeConfig(cwd, { loaded }));

  return bundler.build({
    entry,
    frontend,
    root: entryRoot(cwd, entry),
    envDir: cwd,
    publicDir: path.join(cwd, "public"),
    outDir,
    sourcemap: options.sourcemap ?? config.sourcemap,
    runtimeConfig: withAppRoot(runtimeConfig, cwd, outDir),
    stdout: options.stdout,
    stderr: options.stderr,
  });
}
