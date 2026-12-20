// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// Spawns the real `inca-host` binary: a unit test on `TestAppContext` never
// exercises process exit.

import { spawn } from "node:child_process";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { createInterface } from "node:readline";

import { dedent } from "ts-dedent";
import { beforeEach, expect, it, vi } from "vitest";

import { resolveTestHostBin } from "../support/hostBin.mts";

beforeEach(() => {
  vi.stubEnv("INCA_BUNDLE_PATH", "");
});

it("a throwing first bundle is reported on stdout and the host exits 1", async () => {
  const dir = await mkdtemp(path.join(tmpdir(), "inca-host-startup-"));
  await writeFile(path.join(dir, "bundle.js"), "throw new Error('boom');");
  const child = spawn(resolveTestHostBin(), ["--dev", path.join(dir, "bundle.js")], {
    stdio: ["pipe", "pipe", "inherit"],
  });
  try {
    const lines: string[] = [];
    createInterface({ input: child.stdout }).on("line", (line) => lines.push(line));
    const code = await new Promise<number | null>((resolve) => child.on("close", resolve));

    expect(code).toBe(1);
    const reply = JSON.parse(lines[0] ?? "null");
    expect(reply.id).toBeNull();
    expect(reply.error.code).toBe(-32000);
  } finally {
    child.kill();
    await rm(dir, { recursive: true, force: true });
  }
}, 15_000);

it("a rejecting top-level await exits 1 after a report with a null id", async () => {
  const dir = await mkdtemp(path.join(tmpdir(), "inca-host-startup-"));
  await writeFile(
    path.join(dir, "bundle.js"),
    "await new Promise((_, reject) => { __inca_dev__.receive = () => reject(new Error('late')); });",
  );
  const child = spawn(resolveTestHostBin(), ["--dev", path.join(dir, "bundle.js")], {
    stdio: ["pipe", "pipe", "inherit"],
  });
  child.stdin.on("error", () => {});
  try {
    const lines: string[] = [];
    createInterface({ input: child.stdout }).on("line", (line) => lines.push(line));
    child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", method: "probe" })}\n`);
    const code = await new Promise<number | null>((resolve) => child.on("close", resolve));

    expect(code).toBe(1);
    const reply = JSON.parse(lines[0] ?? "null");
    expect(reply.id).toBeNull();
    expect(reply.error.code).toBe(-32000);
    expect(reply.error.message).toContain("late");
    expect(lines.some((line) => line.includes('"ready"'))).toBe(false);
  } finally {
    child.kill();
    await rm(dir, { recursive: true, force: true });
  }
}, 15_000);

it("a job behind a rejected first load is reported before the host exits", async () => {
  const dir = await mkdtemp(path.join(tmpdir(), "inca-host-startup-"));
  // The entry settles after two jobs, so the throw runs behind the settlement.
  await writeFile(
    path.join(dir, "bundle.js"),
    dedent`
      await new Promise((_, reject) => {
        __inca_dev__.receive = () => {
          reject(new Error('late'));
          queueMicrotask(() => {
            queueMicrotask(() => {
              throw new Error('behind');
            });
          });
        };
      });
    `,
  );
  const child = spawn(resolveTestHostBin(), ["--dev", path.join(dir, "bundle.js")], {
    stdio: ["pipe", "pipe", "inherit"],
  });
  child.stdin.on("error", () => {});
  try {
    const lines: string[] = [];
    createInterface({ input: child.stdout }).on("line", (line) => lines.push(line));
    child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", method: "probe" })}\n`);
    const code = await new Promise<number | null>((resolve) => child.on("close", resolve));

    expect(code).toBe(1);
    expect(lines).toHaveLength(2);
    const behind = JSON.parse(lines[0] ?? "null");
    expect(behind.method).toBe("appError");
    expect(behind.params.message).toContain("behind");
    const reply = JSON.parse(lines[1] ?? "null");
    expect(reply.id).toBeNull();
    expect(reply.error.message).toContain("late");
  } finally {
    child.kill();
    await rm(dir, { recursive: true, force: true });
  }
}, 15_000);

it("a broken inca.json is named once when a first load in development fails", async () => {
  const dir = await mkdtemp(path.join(tmpdir(), "inca-host-config-"));
  try {
    await writeFile(path.join(dir, "bundle.js"), "throw new Error('boom');");
    await writeFile(path.join(dir, "inca.json"), "not json");
    const { code, stderr } = await runHost(["--dev", path.join(dir, "bundle.js")]);

    expect(code).toBe(1);
    expect(stderr.split("\n").filter((line) => line.startsWith("ignoring "))).toHaveLength(1);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}, 15_000);

/** Runs the host with `args` and `env` and collects its exit code and output. */
async function runHost(args: string[], env: NodeJS.ProcessEnv = process.env) {
  const child = spawn(resolveTestHostBin(), args, { stdio: ["pipe", "pipe", "pipe"], env });
  child.stdin.on("error", () => {});
  try {
    const out: string[] = [];
    let stderr = "";
    createInterface({ input: child.stdout }).on("line", (line) => out.push(line));
    child.stderr.on("data", (chunk) => (stderr += chunk));
    const code = await new Promise<number | null>((resolve) => child.on("close", resolve));
    return { code, out, stderr };
  } finally {
    child.kill();
  }
}

it("--dev without a path reports the missing bundle beside the executable", async () => {
  const { code, out, stderr } = await runHost(["--dev"]);

  expect(code).toBe(1);
  expect(out).toEqual([]);
  expect(stderr).toContain("no bundle.js found beside the executable");
  expect(stderr).not.toContain("failed to read");
}, 15_000);

it("an unreadable entry in development exits 1 after a report with a null id", async () => {
  const missing = path.join(tmpdir(), "inca-host-no-such-dir", "bundle.js");
  const { code, out } = await runHost(["--dev", missing]);

  expect(code).toBe(1);
  expect(out).toHaveLength(1);
  const reply = JSON.parse(out[0] ?? "null");
  expect(reply.id).toBeNull();
  expect(reply.error.code).toBe(-32000);
  expect(reply.error.message).toContain(`failed to read ${missing}`);
}, 15_000);

it("an unreadable entry in production prints to stderr and the host exits 1", async () => {
  const home = await mkdtemp(path.join(tmpdir(), "inca-host-home-"));
  const missing = path.join(tmpdir(), "inca-host-no-such-dir", "bundle.js");
  const { code, out, stderr } = await runHost([missing], {
    ...process.env,
    HOME: home,
    XDG_STATE_HOME: home,
  }).finally(() => rm(home, { recursive: true, force: true }));

  expect(code).toBe(1);
  expect(out).toEqual([]);
  expect(stderr).toContain(`failed to read ${missing}`);
}, 15_000);

it.skipIf(process.platform !== "linux").each([
  ["WAYLAND_DISPLAY", "/nonexistent/inca-e2e-wayland.sock"],
  ["DISPLAY", ":4093"],
])(
  "a %s that names no running server exits 1 with one line",
  async (variable, value) => {
    const dir = await mkdtemp(path.join(tmpdir(), "inca-host-display-"));
    try {
      await writeFile(path.join(dir, "bundle.js"), "");
      // A config the host cannot parse adds no line of its own.
      await writeFile(path.join(dir, "inca.json"), "not json");
      const { code, stderr } = await runHost([path.join(dir, "bundle.js")], {
        ...process.env,
        [variable]: value,
      });

      expect(code).toBe(1);
      expect(stderr.trimEnd().split("\n")).toHaveLength(1);
      expect(stderr).toContain(`cannot reach the display server that ${variable} names: `);
      expect(stderr).not.toContain("panicked");
    } finally {
      await rm(dir, { recursive: true, force: true });
    }
  },
  15_000,
);
