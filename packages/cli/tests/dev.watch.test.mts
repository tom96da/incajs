// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { access, mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

import dedent from "ts-dedent";
import { afterAll, beforeAll, describe, expect, it, onTestFinished, vi } from "vitest";

import { dev } from "../src/dev.mts";
import { scratchConfigApp } from "./scratchConfigApp.mts";
import {
  waitFor,
  mockHost,
  makeFakeBundler,
  makeSink,
  devWithoutHmr,
  FAKE_FRONTEND,
} from "./support/dev.mts";
import type { Frontend } from "../src/types.mts";

const exists = (file: string) =>
  access(file).then(
    () => true,
    () => false,
  );

describe("what dev hands the bundler watch", () => {
  const scratch = scratchConfigApp("dev-watch");
  beforeAll(scratch.setUp);
  afterAll(scratch.tearDown);

  it("passes src as the root of the entry synthesized for App.vue to the bundler", async () => {
    const bundler = makeFakeBundler();
    const watch = vi.spyOn(bundler, "watch");
    const controller = new AbortController();
    const cwd = await scratch.makeApp({});

    const running = devWithoutHmr({
      cwd,
      entry: path.join(cwd, "node_modules/.inca/entry.mts"),
      bundler,
      hostBin: mockHost,
      stdout: makeSink().stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });

    await bundler.watching;
    controller.abort();
    await running;

    expect(watch.mock.calls[0]![0].root).toBe(path.join(cwd, "src"));
  });

  it("passes the app directory for .env and public to the bundler", async () => {
    const bundler = makeFakeBundler();
    const watch = vi.spyOn(bundler, "watch");
    const controller = new AbortController();
    const cwd = await scratch.makeApp({});

    const running = devWithoutHmr({
      cwd,
      entry: path.join(cwd, "node_modules/.inca/entry.mts"),
      bundler,
      hostBin: mockHost,
      stdout: makeSink().stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });

    await bundler.watching;
    controller.abort();
    await running;

    expect(watch.mock.calls[0]![0]).toMatchObject({
      envDir: cwd,
      publicDir: path.join(cwd, "public"),
    });
  });

  it("passes the frontend to the bundler", async () => {
    const bundler = makeFakeBundler();
    const watch = vi.spyOn(bundler, "watch");
    const controller = new AbortController();
    const cwd = await scratch.makeApp({});

    const running = devWithoutHmr({
      cwd,
      entry: path.join(cwd, "node_modules/.inca/entry.mts"),
      bundler,
      hostBin: mockHost,
      stdout: makeSink().stream,
      stderr: makeSink().stream,
      signal: controller.signal,
    });

    await bundler.watching;
    controller.abort();
    await running;

    expect(watch.mock.calls[0]![0].frontend).toBe(FAKE_FRONTEND);
  });

  describe("with a frontend in the config", () => {
    /** Runs `dev()` on an app whose config names a frontend of the app file `Config.alpha`. */
    async function watchedFrontend(options: { frontend?: Frontend }): Promise<Frontend> {
      const bundler = makeFakeBundler();
      const watch = vi.spyOn(bundler, "watch");
      const controller = new AbortController();
      const cwd = await scratch.makeApp({});
      await writeFile(
        path.join(cwd, "inca.config.mjs"),
        dedent`
          export default {
            frontend: {
              peers: [],
              appFile: "Config.alpha",
              entryCode: () => "",
              inject: {},
              styleModule: "config-style",
            },
          };
        `,
      );

      const running = dev({
        cwd,
        hmr: false,
        entry: path.join(cwd, "node_modules/.inca/entry.mts"),
        bundler,
        hostBin: mockHost,
        stdout: makeSink().stream,
        stderr: makeSink().stream,
        signal: controller.signal,
        ...options,
      });

      await bundler.watching;
      controller.abort();
      await running;
      return watch.mock.calls[0]![0].frontend;
    }

    it("uses it when the options give none", async () => {
      expect((await watchedFrontend({})).appFile).toBe("Config.alpha");
    });

    it("lets the options override it", async () => {
      expect(await watchedFrontend({ frontend: FAKE_FRONTEND })).toBe(FAKE_FRONTEND);
    });
  });

  it.each([
    ["an unnamed app", {}],
    ["a named app", { name: "scratch-app" }],
  ])("hands the watch the dev and root members for %s", async (_, pkg) => {
    const bundler = makeFakeBundler();
    const watch = vi.spyOn(bundler, "watch");
    const controller = new AbortController();

    const running = devWithoutHmr({
      cwd: await scratch.makeApp(pkg),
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

    expect(watch.mock.calls[0]![0].runtimeConfig).toMatchObject({
      dev: { stackPaths: "relative" },
      root: "../../..",
    });
  });

  describe("development directory", () => {
    const devDirOf = (cwd: string): string => path.join(cwd, "node_modules/.inca/dev");

    /** Starts `dev()` and returns the watch it opened, with a way to build and stop. */
    async function startWatch(cwd: string): Promise<{
      outDir: string;
      build: (files: string[]) => Promise<void>;
      stop: () => Promise<void>;
    }> {
      const bundler = makeFakeBundler();
      const watch = vi.spyOn(bundler, "watch");
      const stdout = makeSink();
      const controller = new AbortController();
      const running = devWithoutHmr({
        cwd,
        entry: "unused",
        bundler,
        hostBin: mockHost,
        stdout: stdout.stream,
        stderr: makeSink().stream,
        signal: controller.signal,
      });
      let stopping: Promise<void> | undefined;
      const stop = (): Promise<void> => {
        stopping ??= (async () => {
          controller.abort();
          await running;
        })();
        return stopping;
      };
      onTestFinished(stop);
      await bundler.watching;
      const { outDir } = watch.mock.calls[0]![0];
      return {
        outDir,
        async build(files) {
          bundler.emitBuild({ outDir, entryFile: path.join(outDir, "bundle.js"), files });
          await waitFor(() => expect(stdout.text()).toContain("[inca] ready"));
        },
        stop,
      };
    }

    it.each([
      ["no outDir", undefined],
      ["an outDir", 'export default { outDir: "out" };\n'],
    ])("hands the watch the dev directory for a config with %s", async (_, config) => {
      const cwd = await scratch.makeApp({});
      if (config) await writeFile(path.join(cwd, "inca.config.ts"), config);

      const { outDir, stop } = await startWatch(cwd);
      await stop();

      expect(outDir).toBe(devDirOf(cwd));
    });

    it("leaves a file under outDir alone through a build", async () => {
      const cwd = await scratch.makeApp({});
      await mkdir(path.join(cwd, "dist"));
      await writeFile(path.join(cwd, "dist/app.txt"), "x");

      const { build, stop } = await startWatch(cwd);
      await build(["bundle.js"]);
      await stop();

      expect(await exists(path.join(cwd, "dist/app.txt"))).toBe(true);
    });

    it("prunes unlisted files of the dev directory at any depth", async () => {
      const cwd = await scratch.makeApp({});
      const dir = devDirOf(cwd);
      await mkdir(path.join(dir, "chunks"), { recursive: true });
      await Promise.all(
        ["keep.js", "old.js", "chunks/old.js"].map((file) => writeFile(path.join(dir, file), "x")),
      );

      const { build, stop } = await startWatch(cwd);
      await build(["keep.js"]);
      await stop();

      expect(
        await Promise.all(
          ["keep.js", "old.js", "chunks/old.js"].map((f) => exists(path.join(dir, f))),
        ),
      ).toEqual([true, false, false]);
    });
  });
});
