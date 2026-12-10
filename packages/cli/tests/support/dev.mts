// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { chmod, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { Writable } from "node:stream";

import { onTestFinished, vi } from "vitest";

import { dev } from "../../src/dev.mts";
import type { DevOptions } from "../../src/dev.mts";
import type {
  Bundler,
  BundlerOptions,
  BuildOutput,
  Frontend,
  HmrOptions,
  Watcher,
} from "../../src/types.mts";

const tests = path.join(import.meta.dirname, "..");

/** A spawned mock host reports late while the whole suite runs in parallel. */
export const WAIT_TIMEOUT_MS = 10_000;
vi.setConfig({ testTimeout: 2 * WAIT_TIMEOUT_MS });

export const waitFor = <T,>(callback: () => T | Promise<T>): Promise<T> =>
  vi.waitFor(callback, WAIT_TIMEOUT_MS);

export const mockHost = path.join(tests, "fixtures/mock-host.mts");
export const envMockHost = path.join(tests, "fixtures/mock-host-env.mts");
export const reloadFailsMockHost = path.join(tests, "fixtures/mock-host-reload-fails.mts");
export const appErrorMockHost = path.join(tests, "fixtures/mock-host-app-error.mts");
export const protocolMismatchMockHost = path.join(
  tests,
  "dev-client/fixtures/mock-host-protocol-mismatch.mts",
);
export const startupFailureMockHost = path.join(
  tests,
  "dev-client/fixtures/mock-host-startup-failure.mts",
);
export const slowReadyMockHost = path.join(tests, "fixtures/mock-host-slow-ready.mts");
export const exitingMockHost = path.join(tests, "fixtures/mock-host-exits.mts");
export const hmrMockHost = path.join(tests, "fixtures/mock-host-hmr.mts");
export const logMockHost = path.join(tests, "fixtures/mock-host-log.mts");

/**
 * Points `logMockHost` at a new log file in `dir` for one test.
 * @returns `lines()`, what the hosts have logged so far, in order, and `pid()`, the process id
 * of the host that started last
 */
export async function useHostLog(dir: string): Promise<{
  lines: () => Promise<string[]>;
  pid: () => Promise<number>;
}> {
  const file = path.join(dir, "host.log");
  await writeFile(file, "");
  vi.stubEnv("MOCK_HOST_LOG", file);
  onTestFinished(() => void vi.unstubAllEnvs());
  return {
    lines: async () => (await readFile(file, "utf8")).split("\n").filter(Boolean),
    pid: async () => Number(await readFile(`${file}.pid`, "utf8")),
  };
}

// A nonexistent directory: pruneStaleFiles() treats a missing outDir as
// nothing to prune, so these tests need no real files on disk.
export const FAKE_OUTPUT: BuildOutput = {
  outDir: "/unused",
  entryFile: "/unused/bundle.js",
  files: ["bundle.js"],
};

/** One `watch()` call of a {@link FakeBundler}. */
export interface FakeWatch {
  options: BundlerOptions;
  closed: boolean;
  /** How many earlier watchers were still open when this one opened. */
  openBefore: number;
}

export interface FakeBundler extends Bundler {
  /** Simulates a successful (re)build of the newest watcher. */
  emitBuild(output?: BuildOutput): void;
  /** Simulates a build failure of the newest watcher. */
  emitError(error: { message: string; stack: string | null }): void;
  /** Whether the newest watcher is closed. */
  readonly closed: boolean;
  /** Every `watch()` call, in order. */
  watches: FakeWatch[];
  /** Makes the next `watch()` reject. */
  refuseNextWatch: boolean;
  /** Keeps every `close()` pending until this promise settles. */
  holdClose?: Promise<void>;
  /** How many `close()` calls have been made. */
  closeCalls: number;
  /**
   * Resolves once `watch()` is called. `dev()` resolves its config
   * (an async step) before reaching `watch()`, so a test firing an event
   * right after calling `dev()` has to wait for this first, or the event
   * lands before any handler is registered to see it.
   */
  watching: Promise<void>;
}

export function makeFakeBundler(): FakeBundler {
  let handlers: Pick<BundlerOptions, "onBuild" | "onError"> | undefined;
  let markWatching: () => void;
  const watching = new Promise<void>((resolve) => {
    markWatching = resolve;
  });

  const fake: FakeBundler = {
    get closed() {
      return fake.watches.at(-1)?.closed ?? false;
    },
    watches: [],
    refuseNextWatch: false,
    closeCalls: 0,
    watching,
    watch(options): Promise<Watcher> {
      if (fake.refuseNextWatch) {
        fake.refuseNextWatch = false;
        return Promise.reject(new Error("watch refused"));
      }
      const opened: FakeWatch = {
        options,
        closed: false,
        openBefore: fake.watches.filter((other) => !other.closed).length,
      };
      fake.watches.push(opened);
      handlers = options;
      markWatching();
      return Promise.resolve({
        close: async () => {
          fake.closeCalls++;
          await fake.holdClose;
          opened.closed = true;
        },
      });
    },
    build: () => Promise.reject(new Error("not used by dev()")),
    emitBuild(output = FAKE_OUTPUT) {
      handlers?.onBuild(output);
    },
    emitError(error) {
      handlers?.onError(error);
    },
  };
  return fake;
}

/** Reports this process as `name` for one test. */
export function pretendPlatform(name: NodeJS.Platform): void {
  const real = process.platform;
  Object.defineProperty(process, "platform", { value: name, configurable: true });
  onTestFinished(() => {
    Object.defineProperty(process, "platform", { value: real, configurable: true });
  });
}

/** A host binary in `dir` that exists but can't be spawned. */
export async function makeUnspawnableHost(dir: string): Promise<string> {
  const hostBin = path.join(dir, "inca-host");
  await writeFile(hostBin, "#!/bin/sh\n");
  await chmod(hostBin, 0o644);
  return hostBin;
}

export function makeSink(tty = false): { stream: NodeJS.WritableStream; text: () => string } {
  let data = "";
  const stream = new Writable({
    write(chunk: Buffer, _encoding, callback) {
      data += chunk.toString();
      callback();
    },
  });
  if (tty) Object.assign(stream, { isTTY: true });
  return { stream, text: () => data };
}

/** One `hmr()` call of a {@link FakeHmrBundler}. */
export interface FakeChannel {
  options: HmrOptions;
  closed: boolean;
  /** How many earlier channels were still open when this one opened. */
  openBefore: number;
  /** The payloads this channel was asked to `dispatch`. */
  dispatched: unknown[];
}

export interface FakeHmrBundler extends Bundler {
  /** Every `hmr()` call, in order. */
  channels: FakeChannel[];
  /** Simulates the running app pushing a `"vite"` payload out to the dev server. */
  emitVite(payload: unknown): void;
  /** Simulates the environment's `HotChannel` seeing a `full-reload` payload. */
  emitFullReload(changed?: { file: string; at: number }): void;
  /** Simulates a failed update the bundler reports. */
  emitError(error: { message: string; stack: string | null }): void;
  /** Simulates a successful update the bundler reports. */
  emitUpdate(info: { file: string; took: number }): void;
  /** Every payload `hmr()`'s channel was asked to `dispatch` back into the app. */
  dispatched: unknown[];
}

export function makeFakeHmrBundler(entryFile: string): FakeHmrBundler {
  let options: HmrOptions | undefined;
  const dispatched: unknown[] = [];

  const fake: FakeHmrBundler = {
    channels: [],
    watch: () => Promise.reject(new Error("not used by HMR mode")),
    build: () => Promise.reject(new Error("not used by HMR mode")),
    hmr(opts) {
      options = opts;
      const opened: FakeChannel = {
        options: opts,
        closed: false,
        openBefore: fake.channels.filter((other) => !other.closed).length,
        dispatched: [],
      };
      fake.channels.push(opened);
      return Promise.resolve({
        entryFile,
        dispatch: (payload) => {
          dispatched.push(payload);
          opened.dispatched.push(payload);
        },
        close: () => {
          opened.closed = true;
          return Promise.resolve();
        },
      });
    },
    emitVite(payload) {
      options?.notify(payload);
    },
    emitFullReload(changed) {
      options?.reload(changed);
    },
    emitError(error) {
      options?.onError(error);
    },
    emitUpdate(info) {
      options?.onUpdate?.(info);
    },
    dispatched,
  };
  return fake;
}

/** The frontend `dev()` runs with when a test gives none. Its app file is `src/App.vue`. */
export const FAKE_FRONTEND: Frontend = {
  peers: [],
  appFile: "App.vue",
  entryCode: (appImport) => `import App from ${appImport};\nexport default App;`,
  inject: {},
  styleModule: "fake-style",
};

/** Runs `dev()` with {@link FAKE_FRONTEND}, so a test names a frontend only when it matters. */
export const devWithFrontend = (options: DevOptions): Promise<void> =>
  dev({ frontend: FAKE_FRONTEND, ...options });

/** Runs `dev()` in the full reload mode, which the fake bundlers without `hmr` need. */
export const devWithoutHmr = (options: DevOptions): Promise<void> =>
  devWithFrontend({ hmr: false, ...options });
