// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// Runs `inca dev` with a real Vite dev server and the real `inca-host` binary on an app with a
// lazy import that fails to transform. The app never loads it, so only the dev server's warm-up
// can report it.

import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { Writable } from "node:stream";

import dedent from "ts-dedent";
import { afterAll, expect, it, vi } from "vitest";

import { dev } from "../../packages/cli/src/dev.mts";
import { resolveTestHostBin } from "../support/hostBin.mts";
import { bundler, frontend } from "../support/stack.mts";

const WAIT_TIMEOUT_MS = 30_000;

const scratchRoot = path.join(import.meta.dirname, "tmp", "dev-warm-up");

afterAll(() => rm(scratchRoot, { recursive: true, force: true }));

it(
  "prints build failed for a broken import of the app before ready",
  async () => {
    await mkdir(scratchRoot, { recursive: true });
    const cwd = await mkdtemp(path.join(scratchRoot, "app-"));
    const entry = path.join(cwd, "entry.mts");
    await writeFile(path.join(cwd, "broken.mts"), "export default (;\n");
    await writeFile(
      entry,
      dedent`
        export const later = () => import("./broken.mts");
      `,
    );
    let output = "";
    const sink = new Writable({
      write(chunk, _encoding, callback) {
        output += String(chunk);
        callback();
      },
    });
    const controller = new AbortController();

    const running = dev({
      cwd,
      entry,
      bundler,
      frontend,
      hostBin: resolveTestHostBin(),
      stdout: sink,
      stderr: sink,
      signal: controller.signal,
    });
    try {
      await vi.waitFor(() => expect(output).toContain("[inca] ready"), {
        timeout: WAIT_TIMEOUT_MS,
      });
      expect(output.slice(0, output.indexOf("[inca] ready"))).toContain("[inca] build failed");
    } finally {
      controller.abort();
      await running;
    }
  },
  WAIT_TIMEOUT_MS + 10_000,
);
