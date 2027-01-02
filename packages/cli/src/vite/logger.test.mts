// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { Writable } from "node:stream";

import { describe, expect, it } from "vitest";

import { streamLogger } from "./logger.mts";

describe("streamLogger", () => {
  // The watcher of Vite passes what it caught, whatever the type of `error` says.
  it.each([
    ["a thrown error", new TypeError("the watcher failed")],
    ["one that reads like a report it drops", new Error("Build failed with 1 error")],
  ])("writes %s that arrives in place of a message", (_name, error) => {
    const written: string[] = [];
    const stderr = new Writable({
      write(chunk, _encoding, callback) {
        written.push(String(chunk));
        callback();
      },
    });

    streamLogger(stderr, stderr).error(error as unknown as string);

    expect(written.join("")).toContain(`${error.name}: ${error.message}\n    at `);
  });
});
