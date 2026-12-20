// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { mkdir, mkdtemp, realpath, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";

import dedent from "ts-dedent";
import { describe, expect, it, onTestFinished, vi } from "vitest";

import { build } from "./build.mts";
import type { Bundler, BuildOptions, BuildOutput, Frontend } from "./types.mts";

const ALPHA: Frontend = {
  peers: ["@alpha/core"],
  appFile: "App.alpha",
  entryCode: (appImport) => `load(${appImport});`,
  inject: {},
  styleModule: "alpha-style",
};

type RecordingBundler = Bundler & { seen: BuildOptions | undefined };

function makeFakeBundler(
  result: (options: BuildOptions) => Promise<BuildOutput>,
): RecordingBundler {
  const bundler: RecordingBundler = {
    seen: undefined,
    watch: () => Promise.reject(new Error("not used by build()")),
    build: (options) => {
      bundler.seen = options;
      return result(options);
    },
  };
  return bundler;
}

const writeNothing = (options: BuildOptions): Promise<BuildOutput> =>
  Promise.resolve({ outDir: options.outDir, entryFile: "bundle.js", files: [] });

describe("build", () => {
  it("builds through the bundler and returns what it wrote", async () => {
    const bundler = makeFakeBundler((options) =>
      Promise.resolve({
        outDir: options.outDir,
        entryFile: path.join(options.outDir, "bundle.js"),
        files: ["bundle.js"],
      }),
    );

    const output = await build({ cwd: "/app", entry: "unused", frontend: ALPHA, bundler });

    expect(bundler.seen).toEqual({
      entry: "unused",
      frontend: ALPHA,
      root: ".",
      envDir: "/app",
      publicDir: "/app/public",
      outDir: "/app/dist",
      sourcemap: false,
      runtimeConfig: { root: ".." },
    });
    expect(output.entryFile).toBe("/app/dist/bundle.js");
  });

  it("hands the bundler the root relative to outDir", async () => {
    const bundler = makeFakeBundler(writeNothing);

    await build({
      cwd: "/app",
      entry: "unused",
      frontend: ALPHA,
      bundler,
      config: { outDir: "/app/out/nested", entry: undefined, sourcemap: false },
      runtimeConfig: { name: "Demo" },
    });

    expect(bundler.seen?.runtimeConfig).toEqual({ name: "Demo", root: "../.." });
  });

  it("hands the bundler no dev member, also for an app that sets dev.stackPaths", async () => {
    const cwd = await mkdtemp(path.join(tmpdir(), "inca-build-"));
    onTestFinished(() => rm(cwd, { recursive: true, force: true }));
    await writeFile(
      path.join(cwd, "package.json"),
      JSON.stringify({ type: "module", inca: { dev: { stackPaths: "absolute" } } }),
    );
    const bundler = makeFakeBundler(writeNothing);

    await build({ cwd, entry: "unused", frontend: ALPHA, bundler });

    expect(bundler.seen?.runtimeConfig).not.toHaveProperty("dev");
  });

  const config = { outDir: "dist", entry: undefined, sourcemap: false };

  it.each([
    { given: "no config", options: {}, evaluations: 1 },
    {
      given: "a config and a runtime config",
      options: { config, runtimeConfig: {} },
      evaluations: 0,
    },
    { given: "a config and no runtime config", options: { config }, evaluations: 1 },
  ])("given $given, has a config evaluation count of $evaluations", async (row) => {
    const cwd = await realpath(await mkdtemp(path.join(tmpdir(), "inca-build-")));
    onTestFinished(() => rm(cwd, { recursive: true, force: true }));
    await writeFile(
      path.join(cwd, "inca.config.mjs"),
      dedent`
        globalThis.incaCounts.config++;
        export default {};
      `,
    );
    const counts = { config: 0 };
    vi.stubGlobal("incaCounts", counts);
    onTestFinished(() => void vi.unstubAllGlobals());

    await build({
      cwd,
      entry: "unused",
      frontend: ALPHA,
      bundler: makeFakeBundler(writeNothing),
      ...row.options,
    });

    expect(counts.config).toBe(row.evaluations);
  });

  it("builds the entry synthesized for src/App.vue with src as the root", async () => {
    const bundler = makeFakeBundler(writeNothing);

    await build({
      cwd: "/app",
      entry: "/app/node_modules/.inca/entry.mts",
      frontend: ALPHA,
      bundler,
      config: { outDir: "/app/dist", entry: undefined, sourcemap: false },
    });

    expect(bundler.seen?.root).toBe("/app/src");
  });

  it("resolves the entry from the app file of the frontend", async () => {
    const cwd = await mkdtemp(path.join(tmpdir(), "inca-build-"));
    onTestFinished(() => rm(cwd, { recursive: true, force: true }));
    await mkdir(path.join(cwd, "src"));
    await writeFile(path.join(cwd, "src/App.alpha"), "alpha\n");
    const bundler = makeFakeBundler(writeNothing);

    await build({
      cwd,
      frontend: ALPHA,
      bundler,
      config: { outDir: path.join(cwd, "dist"), entry: undefined, sourcemap: false },
    });

    expect(bundler.seen?.entry).toBe(path.join(cwd, "node_modules/.inca/entry.mts"));
    expect(bundler.seen?.root).toBe(path.join(cwd, "src"));
  });

  it("refuses a supplied config whose outDir holds the app, without building", async () => {
    const buildSpy = vi.fn<Bundler["build"]>();
    const bundler: Bundler = { watch: () => Promise.reject(new Error("unused")), build: buildSpy };

    await expect(
      build({
        cwd: "/app",
        entry: "unused",
        frontend: ALPHA,
        bundler,
        config: { outDir: "/app", entry: undefined, sourcemap: false },
      }),
    ).rejects.toThrow(expect.objectContaining({ code: "ERR_INCA_OUT_DIR_INVALID" }));
    expect(buildSpy).not.toHaveBeenCalled();
  });

  it("refuses a relative outDir that holds the app when cwd is not the process cwd", async () => {
    const buildSpy = vi.fn<Bundler["build"]>();
    const bundler: Bundler = { watch: () => Promise.reject(new Error("unused")), build: buildSpy };

    await expect(
      build({
        cwd: "/app",
        entry: "/app/src/main.mts",
        frontend: ALPHA,
        bundler,
        config: { outDir: ".", entry: undefined, sourcemap: false },
      }),
    ).rejects.toThrow(expect.objectContaining({ code: "ERR_INCA_OUT_DIR_INVALID" }));
    expect(buildSpy).not.toHaveBeenCalled();
  });

  it("passes sourcemap: true when the option overrides a config that leaves it off", async () => {
    const bundler = makeFakeBundler(writeNothing);

    await build({
      cwd: "/app",
      entry: "unused",
      frontend: ALPHA,
      bundler,
      sourcemap: true,
      config: { outDir: "/app/dist", entry: undefined, sourcemap: false },
    });

    expect(bundler.seen?.sourcemap).toBe(true);
  });

  it("lets an explicit sourcemap option turn off a config that turns it on", async () => {
    const bundler = makeFakeBundler(writeNothing);

    await build({
      cwd: "/app",
      entry: "unused",
      frontend: ALPHA,
      bundler,
      sourcemap: false,
      config: { outDir: "/app/dist", entry: undefined, sourcemap: true },
    });

    expect(bundler.seen?.sourcemap).toBe(false);
  });

  it("uses the config's sourcemap when no option is given", async () => {
    const bundler = makeFakeBundler(writeNothing);

    await build({
      cwd: "/app",
      entry: "unused",
      frontend: ALPHA,
      bundler,
      config: { outDir: "/app/dist", entry: undefined, sourcemap: true },
    });

    expect(bundler.seen?.sourcemap).toBe(true);
  });

  it("propagates a bundler build failure", async () => {
    const bundler = makeFakeBundler(() => Promise.reject(new Error("syntax error")));

    await expect(build({ cwd: "/app", entry: "unused", frontend: ALPHA, bundler })).rejects.toThrow(
      "syntax error",
    );
  });

  it("takes the frontend and the bundler of the config when no option is given", async () => {
    const bundler = makeFakeBundler(writeNothing);

    await build({
      cwd: "/app",
      entry: "unused",
      config: {
        outDir: "/app/dist",
        entry: undefined,
        sourcemap: false,
        frontend: ALPHA,
        bundler,
      },
    });

    expect(bundler.seen?.frontend).toBe(ALPHA);
  });

  it("lets the options override the frontend and the bundler of the config", async () => {
    const configured = makeFakeBundler(writeNothing);
    const bundler = makeFakeBundler(writeNothing);
    const frontend: Frontend = { ...ALPHA, appFile: "Other.alpha" };

    await build({
      cwd: "/app",
      entry: "unused",
      frontend,
      bundler,
      config: {
        outDir: "/app/dist",
        entry: undefined,
        sourcemap: false,
        frontend: ALPHA,
        bundler: configured,
      },
    });

    expect(bundler.seen?.frontend).toBe(frontend);
    expect(configured.seen).toBeUndefined();
  });

  it("names the frontend when the config and the options give neither", async () => {
    await expect(
      build({
        cwd: "/app",
        entry: "unused",
        config: { outDir: "/app/dist", entry: undefined, sourcemap: false },
      }),
    ).rejects.toMatchObject({
      code: "ERR_INCA_CONFIG_INVALID",
      message: '"frontend" is missing in inca.config.ts. set the frontend of the app',
    });
  });

  it("names the bundler when only the frontend is given", async () => {
    await expect(
      build({
        cwd: "/app",
        entry: "unused",
        frontend: ALPHA,
        config: { outDir: "/app/dist", entry: undefined, sourcemap: false },
      }),
    ).rejects.toMatchObject({
      code: "ERR_INCA_CONFIG_INVALID",
      message: '"bundler" is missing in inca.config.ts. set the bundler of the app',
    });
  });
});
