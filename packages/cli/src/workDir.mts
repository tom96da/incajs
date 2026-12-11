// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import path from "node:path";

/**
 * A path in the directory where the commands keep the files they write for an app: builds,
 * synthesized entries, the unpacked host binary and the lock of a running `inca dev`.
 *
 * @param cwd - the app's root directory
 * @param parts - the path below that directory
 * @returns the absolute path
 */
export function workDirOf(cwd: string, ...parts: string[]): string {
  // The directory sits in `node_modules`, which an app ignores already.
  return path.join(cwd, "node_modules", ".inca", ...parts);
}
