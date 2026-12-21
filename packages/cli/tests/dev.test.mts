// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

import dedent from "ts-dedent";
import { afterAll, beforeAll, describe, expect, it, onTestFinished, vi } from "vitest";

vi.mock("../src/host/index.mts", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../src/host/index.mts")>();
  return {
    ...actual,
    resolveHostBin: vi.fn<typeof actual.resolveHostBin>(actual.resolveHostBin),
    assertHostBin: vi.fn<typeof actual.assertHostBin>(actual.assertHostBin),
  };
});

vi.mock("../src/config/loader.mts", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../src/config/loader.mts")>();
  return {
    ...actual,
    resolveBuildConfig: vi.fn<typeof actual.resolveBuildConfig>(actual.resolveBuildConfig),
    resolveAppConfig: vi.fn<typeof actual.resolveAppConfig>(actual.resolveAppConfig),
    resolveRuntimeConfig: vi.fn<typeof actual.resolveRuntimeConfig>(actual.resolveRuntimeConfig),
  };
});

vi.mock("../src/entry.mts", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../src/entry.mts")>();
  return { ...actual, resolveEntry: vi.fn<typeof actual.resolveEntry>(actual.resolveEntry) };
});

import {
  resolveAppConfig,
  resolveBuildConfig,
  resolveRuntimeConfig,
} from "../src/config/loader.mts";
import { resolveEntry } from "../src/entry.mts";
import { IncaError } from "../src/error.mts";
import { assertHostBin, resolveHostBin } from "../src/host/index.mts";
import { scratchConfigApp } from "./scratchConfigApp.mts";
import {
  waitFor,
  mockHost,
  reloadFailsMockHost,
  appErrorMockHost,
  slowReadyMockHost,
  FAKE_OUTPUT,
  makeFakeBundler,
  pretendPlatform,
  makeUnspawnableHost,
  makeSink,
  devWithoutHmr,
} from "./support/dev.mts";

const mockedResolveHostBin = vi.mocked(resolveHostBin);
const mockedAssertHostBin = vi.mocked(assertHostBin);
const mockedResolveBuildConfig = vi.mocked(resolveBuildConfig);
const mockedResolveEntry = vi.mocked(resolveEntry);
const mockedResolveAppConfig = vi.mocked(resolveAppConfig);
const mockedResolveRuntimeConfig = vi.mocked(resolveRuntimeConfig);

/** An `inca.config.mjs` that counts its evaluations on the global `incaCounts`. */
const COUNTING_CONFIG = dedent`
  globalThis.incaCounts.config++;
  export default {};
`;

describe("dev", () => {
  const scratch = scratchConfigApp("dev");
  beforeAll(scratch.setUp);
  afterAll(scratch.tearDown);

  it("resolves the host for the app with its own stderr", async () => {
    const cwd = await scratch.makeApp({});
    const stderr = makeSink();
    mockedResolveHostBin.mockRejectedValueOnce(new IncaError("ERR_INCA_HOST_BIN_UNRESOLVED", "m"));

    await devWithoutHmr({
      cwd,
      entry: "unused",
      bundler: makeFakeBundler(),
      stdout: makeSink().stream,
      stderr: stderr.stream,
      signal: new AbortController().signal,
    }).catch(() => undefined);

    expect(mockedResolveHostBin).toHaveBeenCalledWith(cwd, stderr.stream, expect.any(AbortSignal));
  });

  /** Runs `dev()` for a fresh app with the signal `controller` holds. */
  async function runWith(controller: AbortController): Promise<void> {
    await devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler: makeFakeBundler(),
      hostBin: mockHost,
      stdout: makeSink().stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });
  }

  it("resolves no host when the signal is already aborted", async () => {
    const controller = new AbortController();
    controller.abort();
    mockedResolveHostBin.mockClear();

    await devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler: makeFakeBundler(),
      stdout: makeSink().stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });

    expect(mockedResolveHostBin).not.toHaveBeenCalled();
  });

  it("checks no host binary when the signal aborts while the host is resolved", async () => {
    const controller = new AbortController();
    mockedAssertHostBin.mockClear();
    mockedResolveHostBin.mockImplementationOnce(() => {
      controller.abort();
      return Promise.resolve(mockHost);
    });

    await devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler: makeFakeBundler(),
      stdout: makeSink().stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });

    expect(mockedAssertHostBin).not.toHaveBeenCalled();
  });

  it("loads no config when the signal aborts while the host binary is checked", async () => {
    const controller = new AbortController();
    mockedResolveBuildConfig.mockClear();
    mockedAssertHostBin.mockImplementationOnce(() => {
      controller.abort();
      return Promise.resolve();
    });

    await runWith(controller);

    expect(mockedResolveBuildConfig).not.toHaveBeenCalled();
  });

  it("resolves when the watcher is refused after the signal aborts", async () => {
    const controller = new AbortController();
    const bundler = makeFakeBundler();
    bundler.refuseNextWatch = true;
    const watch = bundler.watch.bind(bundler);
    bundler.watch = (options) => {
      controller.abort();
      return watch(options);
    };

    const running = devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler,
      hostBin: mockHost,
      stdout: makeSink().stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });

    await expect(running).resolves.toBeUndefined();
  });

  /** An app whose entry `dev()` selects itself. */
  async function makeAutoApp(): Promise<string> {
    const cwd = await scratch.makeApp({});
    await mkdir(path.join(cwd, "src"), { recursive: true });
    await writeFile(path.join(cwd, "src/App.vue"), "<template><div/></template>\n");
    return cwd;
  }

  /** Runs `dev()` on an app whose entry it selects itself. */
  async function runAuto(controller: AbortController): Promise<void> {
    await devWithoutHmr({
      cwd: await makeAutoApp(),
      bundler: makeFakeBundler(),
      hostBin: mockHost,
      stdout: makeSink().stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });
  }

  it("selects no entry when the signal aborts while the build config loads", async () => {
    const controller = new AbortController();
    mockedResolveEntry.mockClear();
    const load = mockedResolveBuildConfig.getMockImplementation()!;
    mockedResolveBuildConfig.mockImplementationOnce((...args) => {
      controller.abort();
      return load(...args);
    });

    await runAuto(controller);

    expect(mockedResolveEntry).not.toHaveBeenCalled();
  });

  it("reads no app config when the signal aborts while the entry is selected", async () => {
    const controller = new AbortController();
    mockedResolveAppConfig.mockClear();
    const select = mockedResolveEntry.getMockImplementation()!;
    mockedResolveEntry.mockImplementationOnce((dir, frontend) => {
      controller.abort();
      return select(dir, frontend);
    });

    await runAuto(controller);

    expect(mockedResolveAppConfig).not.toHaveBeenCalled();
  });

  it("prints no unnamed notice when the signal aborts while the app config loads", async () => {
    const controller = new AbortController();
    const stderr = makeSink();
    const load = mockedResolveAppConfig.getMockImplementation()!;
    mockedResolveAppConfig.mockImplementationOnce((...args) => {
      controller.abort();
      return load(...args);
    });

    await devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler: makeFakeBundler(),
      hostBin: mockHost,
      stdout: makeSink().stream,
      stderr: stderr.stream,
      signal: controller.signal,
    });

    expect(stderr.text()).not.toContain("running unnamed");
  });

  it("reads no runtime config when the signal aborts while the app config loads", async () => {
    const controller = new AbortController();
    mockedResolveRuntimeConfig.mockClear();
    const load = mockedResolveAppConfig.getMockImplementation()!;
    mockedResolveAppConfig.mockImplementationOnce((...args) => {
      controller.abort();
      return load(...args);
    });

    await runAuto(controller);

    expect(mockedResolveRuntimeConfig).not.toHaveBeenCalled();
  });

  it("prints no start failure when the signal aborts while the host starts", async () => {
    const controller = new AbortController();
    const stderr = makeSink();
    const bundler = makeFakeBundler();
    // The first call is the check of `dev()`, the second the start of the host.
    mockedAssertHostBin.mockResolvedValueOnce().mockImplementationOnce(() => {
      controller.abort();
      return Promise.reject(new Error("start refused"));
    });

    const running = devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler,
      hostBin: mockHost,
      stdout: makeSink().stream,
      stderr: stderr.stream,
      signal: controller.signal,
    });
    await bundler.watching;
    bundler.emitBuild();
    await running;

    expect(stderr.text()).not.toContain("failed to start the host");
  });

  it.each([
    ["a named app", { name: "scratch-app" }],
    ["an unnamed app", {}],
  ])("evaluates the config of %s once for one attempt", async (_, pkg) => {
    const cwd = await scratch.makeApp(pkg);
    await writeFile(path.join(cwd, "inca.config.mjs"), COUNTING_CONFIG);
    const counts = { config: 0 };
    vi.stubGlobal("incaCounts", counts);
    onTestFinished(() => void vi.unstubAllGlobals());
    const bundler = makeFakeBundler();
    const controller = new AbortController();

    const running = devWithoutHmr({
      cwd,
      entry: "unused",
      bundler,
      hostBin: mockHost,
      stdout: makeSink().stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });
    await bundler.watching;
    controller.abort();
    await running;

    expect(counts.config).toBe(1);
  });

  it("starts the host and prints ready once the first build lands", async () => {
    const bundler = makeFakeBundler();
    const stdout = makeSink();
    const controller = new AbortController();

    const running = devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler,
      hostBin: mockHost,
      stdout: stdout.stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });

    await bundler.watching;
    bundler.emitBuild();
    await waitFor(() => expect(stdout.text()).toContain("[inca] ready"));

    controller.abort();
    await running;

    expect(stdout.text()).toContain("[inca] ready");
  });

  it("fails before the host starts when the host cannot use a setting", async () => {
    vi.stubEnv(
      "MOCK_HOST_CONFIG_FAULT",
      'failed to read {file}: ["window","width"]: ' +
        "invalid value: -100, expected a finite number above zero\n",
    );
    onTestFinished(() => void vi.unstubAllEnvs());
    const bundler = makeFakeBundler();
    const stdout = makeSink();

    const running = devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler,
      hostBin: mockHost,
      stdout: stdout.stream,
      stderr: makeSink().stream,
      signal: new AbortController().signal,
    });
    await bundler.watching;
    bundler.emitBuild();

    await expect(running).rejects.toThrow(
      expect.objectContaining({ code: "ERR_INCA_CONFIG_INVALID" }),
    );
    expect(stdout.text()).not.toContain("ready");
    expect(bundler.closed).toBe(true);
  });

  it("rejects with a setting failure that surfaces after the signal aborts", async () => {
    vi.stubEnv(
      "MOCK_HOST_CONFIG_FAULT",
      'failed to read {file}: ["window","width"]: ' +
        "invalid value: -100, expected a finite number above zero\n",
    );
    onTestFinished(() => void vi.unstubAllEnvs());
    const controller = new AbortController();
    const bundler = makeFakeBundler();
    let release = (): void => {};
    bundler.holdClose = new Promise<void>((resolve) => {
      release = resolve;
    });

    const running = devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler,
      hostBin: mockHost,
      stdout: makeSink().stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });
    await bundler.watching;
    bundler.emitBuild();
    await waitFor(() => expect(bundler.closeCalls).toBe(1));
    controller.abort();
    release();

    await expect(running).rejects.toThrow(
      expect.objectContaining({ code: "ERR_INCA_CONFIG_INVALID" }),
    );
  });

  it("reloads the host on a later build without restarting it", async () => {
    const bundler = makeFakeBundler();
    const stdout = makeSink();
    const stderr = makeSink();
    const controller = new AbortController();

    const running = devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler,
      hostBin: mockHost,
      stdout: stdout.stream,
      stderr: stderr.stream,
      signal: controller.signal,
    });

    await bundler.watching;
    bundler.emitBuild();
    await waitFor(() => expect(stdout.text()).toContain("[inca] ready"));
    bundler.emitBuild();

    controller.abort();
    await running;

    expect(stderr.text()).not.toContain("reload failed");
  });

  it("names the file that triggered a reload and how long it took", async () => {
    const bundler = makeFakeBundler();
    const stdout = makeSink();
    const controller = new AbortController();

    const cwd = await scratch.makeApp({});
    const running = devWithoutHmr({
      cwd,
      entry: "unused",
      bundler,
      hostBin: mockHost,
      stdout: stdout.stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });

    await bundler.watching;
    bundler.emitBuild();
    await waitFor(() => expect(stdout.text()).toContain("[inca] ready"));
    expect(stdout.text()).not.toContain("reload");

    const vuePath = path.join(cwd, "src/App.vue");
    bundler.emitBuild({ ...FAKE_OUTPUT, changed: { file: vuePath, at: Date.now() } });
    await waitFor(() => expect(stdout.text()).toContain("reload src/App.vue"));

    controller.abort();
    await running;

    expect(stdout.text()).toMatch(/\[inca\] reload src\/App\.vue \(\d+ms\)/);
  });

  it("rejects before watching and releases the lock when the host binary is missing", async () => {
    const bundler = makeFakeBundler();
    const watch = vi.spyOn(bundler, "watch");
    const options = {
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler,
      stdout: makeSink().stream,
      stderr: makeSink().stream,
      signal: new AbortController().signal,
    };

    const missing = { ...options, hostBin: "/nonexistent/inca-host" };
    await expect(devWithoutHmr(missing)).rejects.toMatchObject({
      code: "ERR_INCA_HOST_BIN_NOT_FOUND",
    });
    // The lock is free again, so a second attempt reaches the same error.
    await expect(devWithoutHmr(missing)).rejects.toMatchObject({
      code: "ERR_INCA_HOST_BIN_NOT_FOUND",
    });
    expect(watch).not.toHaveBeenCalled();
  });

  it("rejects with ERR_INCA_HOST_BIN_UNRESOLVED when no host binary resolves", async () => {
    // No platform package exists for win32, so nothing resolves.
    pretendPlatform("win32");
    vi.stubEnv("INCA_HOST_BIN", "");
    onTestFinished(() => void vi.unstubAllEnvs());
    const bundler = makeFakeBundler();
    const watch = vi.spyOn(bundler, "watch");

    await expect(
      devWithoutHmr({
        cwd: await scratch.makeApp({}),
        entry: "unused",
        bundler,
        stdout: makeSink().stream,
        stderr: makeSink().stream,
        signal: new AbortController().signal,
      }),
    ).rejects.toMatchObject({
      code: "ERR_INCA_HOST_BIN_UNRESOLVED",
      message: expect.stringMatching(/INCA_HOST_BIN/),
    });
    expect(watch).not.toHaveBeenCalled();
  });

  it("prints a build failure without ever starting the host", async () => {
    const hostBin = await makeUnspawnableHost(await scratch.makeApp({}));
    const bundler = makeFakeBundler();
    const stderr = makeSink();
    const controller = new AbortController();

    const running = devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler,
      // A start attempt would print "failed to start".
      hostBin,
      stdout: makeSink().stream,
      stderr: stderr.stream,
      signal: controller.signal,
    });

    await bundler.watching;
    bundler.emitError({ message: "syntax error", stack: "at somewhere" });
    await waitFor(() => expect(stderr.text()).toContain("[inca] build failed"));

    controller.abort();
    await running;

    expect(stderr.text()).toContain("[inca] build failed: syntax error");
    expect(stderr.text()).toContain("at somewhere");
    expect(stderr.text()).not.toContain("failed to start");
  });

  it("prints a failed reload (-32000) without throwing", async () => {
    const bundler = makeFakeBundler();
    const stdout = makeSink();
    const stderr = makeSink();
    const controller = new AbortController();

    const running = devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler,
      hostBin: reloadFailsMockHost,
      stdout: stdout.stream,
      stderr: stderr.stream,
      signal: controller.signal,
    });

    await bundler.watching;
    bundler.emitBuild();
    await waitFor(() => expect(stdout.text()).toContain("[inca] ready"));
    bundler.emitBuild();
    await waitFor(() => expect(stderr.text()).toContain("[inca] reload failed"));

    controller.abort();
    await running;

    expect(stderr.text()).toContain("[inca] reload failed: boom");
    expect(stderr.text()).toContain("Error: boom");
  });

  it("prints an appError distinctly from the host's ready notification", async () => {
    const bundler = makeFakeBundler();
    const stdout = makeSink();
    const stderr = makeSink();
    const controller = new AbortController();

    const running = devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler,
      hostBin: appErrorMockHost,
      stdout: stdout.stream,
      stderr: stderr.stream,
      signal: controller.signal,
    });

    await bundler.watching;
    bundler.emitBuild();
    await waitFor(() => expect(stderr.text()).toContain("[inca] app error"));

    controller.abort();
    await running;

    expect(stderr.text()).toContain("[inca] app error: boom");
    expect(stderr.text()).toContain("Error: boom");
  });

  it("tears down both the host and the bundler watcher on abort", async () => {
    const bundler = makeFakeBundler();
    const stdout = makeSink();
    const controller = new AbortController();

    const running = devWithoutHmr({
      cwd: await scratch.makeApp({}),
      entry: "unused",
      bundler,
      hostBin: mockHost,
      stdout: stdout.stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });

    await bundler.watching;
    bundler.emitBuild();
    await waitFor(() => expect(stdout.text()).toContain("[inca] ready"));

    controller.abort();
    await running;

    expect(bundler.closed).toBe(true);
  });

  it("defers a build that lands before ready, then reloads once instead of racing it", async () => {
    const bundler = makeFakeBundler();
    const stdout = makeSink();
    const stderr = makeSink();
    const controller = new AbortController();
    const cwd = await scratch.makeApp({});
    vi.stubEnv("MOCK_HOST_READY_GATE", path.join(cwd, "ready.release"));
    onTestFinished(() => void vi.unstubAllEnvs());

    const running = devWithoutHmr({
      cwd,
      entry: "unused",
      bundler,
      hostBin: slowReadyMockHost,
      stdout: stdout.stream,
      stderr: stderr.stream,
      signal: controller.signal,
    });

    await bundler.watching;
    bundler.emitBuild();
    bundler.emitBuild();
    // A build that reached the host before `ready` would already have been reloaded.
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(stderr.text()).not.toContain("reload #");
    await writeFile(path.join(cwd, "ready.release"), "");

    await waitFor(() => expect(stdout.text()).toContain("[inca] ready"));
    await waitFor(() => expect(stderr.text()).toContain("reload #1"));

    controller.abort();
    await running;

    expect(stderr.text()).not.toContain("reload failed");
    expect(stderr.text()).not.toContain("reload #2");
  });
});
