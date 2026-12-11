// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

export { IncaError } from "./error.mts";
export { withAppRoot } from "./config/appRoot.mts";
export { bundlerFault } from "./log.mts";
export { workDirOf } from "./workDir.mts";
export type * from "./types.mts";

/**
 * The CLI logic the CLI injects into a bundler adapter: the `IncaError`
 * class, `bundlerFault`, which reduces a bundler's error to a printable
 * fault, `withAppRoot`, which records the app's root in a runtime config, and
 * `workDirOf`, which gives the directory the commands write an app's files to.
 *
 * Also the seam an adapter's own tests pass the real module through.
 */
export type AdapterCore = typeof import("./adapterCore.mts");
