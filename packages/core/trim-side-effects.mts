#!/usr/bin/env node
// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// Drops from `sideEffects` the source files, which the package does not ship.

import { readFile, writeFile } from "node:fs/promises";

const packageJson = JSON.parse(await readFile("package.json", "utf8")) as { sideEffects?: unknown };
if (Array.isArray(packageJson.sideEffects)) {
  packageJson.sideEffects = packageJson.sideEffects.filter((file) =>
    String(file).startsWith("dist/"),
  );
  await writeFile("package.json", `${JSON.stringify(packageJson, null, 2)}\n`);
}
