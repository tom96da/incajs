// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { mkdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import path from "node:path";

import dedent from "ts-dedent";
import { afterAll, afterEach, beforeAll, describe, expect, it } from "vitest";

import { vite } from "../../src/vite/index.mts";
import { scratchApp, TEST_FRONTEND, TEST_PLUGINS } from "./scratchApp.mts";
import type { BuildOutput, Bundler, Watcher } from "../../src/types.mts";

const bundler = vite({ plugins: TEST_PLUGINS });
const watch: Bundler["watch"] = (options) => bundler.watch(options);

const { setUp, tearDown, makeApp } = scratchApp("watch");

let watchers: Watcher[] = [];

beforeAll(setUp);
afterAll(tearDown);
afterEach(async () => {
  await Promise.all(watchers.map((watcher) => watcher.close()));
  watchers = [];
});

describe("watch", () => {
  it("compiles a .vue file, reporting the entry it wrote", async () => {
    const { entry, outDir, streams } = await makeApp(
      `<script setup>\nconst msg = "hello";\n</script>\n<template><div>{{ msg }}</div></template>\n`,
    );

    const output = await new Promise<BuildOutput>((resolve, reject) => {
      watch({
        entry,
        outDir,
        mode: "development",
        frontend: TEST_FRONTEND,
        ...streams,
        onBuild: resolve,
        onError: (error) => reject(new Error(error.message)),
      })
        .then((w) => watchers.push(w))
        .catch(reject);
    });

    expect(output.outDir).toBe(outDir);
    const bundle = await readFile(output.entryFile, "utf8");
    expect(bundle).not.toMatch(/from\s+["']vue["']/);
  }, 20000);

  it("reads .env from the given envDir", async () => {
    const { entry, outDir, streams } = await makeApp(
      `<script setup>\nconst msg = import.meta.env.VITE_FROM_ROOT;\n</script>\n<template><div>{{ msg }}</div></template>\n`,
    );
    const envDir = path.dirname(entry);
    const root = path.join(envDir, "src");
    await mkdir(root);
    await writeFile(path.join(envDir, ".env"), "VITE_FROM_ROOT=env-in-app\n");

    const output = await new Promise<BuildOutput>((resolve, reject) => {
      watch({
        entry,
        root,
        envDir,
        outDir,
        mode: "development",
        frontend: TEST_FRONTEND,
        ...streams,
        onBuild: resolve,
        onError: (error) => reject(new Error(error.message)),
      })
        .then((w) => watchers.push(w))
        .catch(reject);
    });

    expect(await readFile(output.entryFile, "utf8")).toContain("env-in-app");
  }, 20000);

  it("rebuilds when the .vue file changes", async () => {
    const { entry, outDir, vuePath, streams } = await makeApp(
      `<script setup>\nconst msg = "first";\n</script>\n<template><div>{{ msg }}</div></template>\n`,
    );

    let builds = 0;
    let resolveBuild!: (output: BuildOutput) => void;
    let nextBuild = new Promise<BuildOutput>((resolve) => {
      resolveBuild = resolve;
    });

    const watcher = await watch({
      entry,
      outDir,
      mode: "development",
      frontend: TEST_FRONTEND,
      ...streams,
      onBuild: (output) => {
        builds += 1;
        resolveBuild(output);
      },
      onError: (error) => {
        throw new Error(error.message);
      },
    });
    watchers.push(watcher);

    await nextBuild;
    nextBuild = new Promise((resolve) => {
      resolveBuild = resolve;
    });

    await writeFile(
      vuePath,
      `<script setup>\nconst msg = "second";\n</script>\n<template><div>{{ msg }}</div></template>\n`,
    );
    const output = await nextBuild;

    expect(builds).toBe(2);
    expect(output.changed?.file).toBe(vuePath);
    const bundle = await readFile(output.entryFile, "utf8");
    expect(bundle).toContain("second");
  }, 20000);

  it("rebuilds once, without an error, when a save replaces the file", async () => {
    const { entry, outDir, vuePath, streams } = await makeApp(
      `<script setup>\nconst msg = "first";\n</script>\n<template><div>{{ msg }}</div></template>\n`,
    );

    const errors: string[] = [];
    let resolveBuild!: (output: BuildOutput) => void;
    let nextBuild = new Promise<BuildOutput>((resolve) => {
      resolveBuild = resolve;
    });
    const watcher = await watch({
      entry,
      outDir,
      mode: "development",
      frontend: TEST_FRONTEND,
      ...streams,
      onBuild: (output) => resolveBuild(output),
      onError: (error) => errors.push(error.message),
    });
    watchers.push(watcher);

    await nextBuild;
    nextBuild = new Promise((resolve) => {
      resolveBuild = resolve;
    });

    const temp = `${vuePath}.tmp`;
    await writeFile(
      temp,
      `<script setup>\nconst msg = "second";\n</script>\n<template><div>{{ msg }}</div></template>\n`,
    );
    await rm(vuePath);
    await new Promise((resolve) => setTimeout(resolve, 20));
    await rename(temp, vuePath);
    await nextBuild;

    expect(errors).toEqual([]);
  }, 20000);

  it("rewrites the app's config on every rebuild", async () => {
    const { entry, outDir, vuePath, streams } = await makeApp(
      `<script setup>\nconst msg = "first";\n</script>\n<template><div>{{ msg }}</div></template>\n`,
    );

    let resolveBuild!: (output: BuildOutput) => void;
    let nextBuild = new Promise<BuildOutput>((resolve) => {
      resolveBuild = resolve;
    });

    const watcher = await watch({
      entry,
      outDir,
      mode: "development",
      runtimeConfig: { name: "Demo" },
      frontend: TEST_FRONTEND,
      ...streams,
      onBuild: (output) => resolveBuild(output),
      onError: (error) => {
        throw new Error(error.message);
      },
    });
    watchers.push(watcher);

    expect((await nextBuild).files).toContain("inca.json");
    nextBuild = new Promise((resolve) => {
      resolveBuild = resolve;
    });

    await rm(path.join(outDir, "inca.json"));
    await writeFile(
      vuePath,
      `<script setup>\nconst msg = "second";\n</script>\n<template><div>{{ msg }}</div></template>\n`,
    );

    expect((await nextBuild).files).toContain("inca.json");
    expect(JSON.parse(await readFile(path.join(outDir, "inca.json"), "utf8"))).toEqual({
      name: "Demo",
    });
  }, 20000);

  it("rebuilds a changed stylesheet and keeps the call of an unchanged one", async () => {
    const { entry, outDir, streams } = await makeApp(
      dedent`
        <script setup>
        import "./a.css";
        import "./b.css";
        </script>
        <template><div /></template>
      `,
    );
    const appDir = path.dirname(entry);
    await writeFile(path.join(appDir, "a.css"), ".a { width: 1px; }\n");
    await writeFile(path.join(appDir, "b.css"), ".b { width: 2px; }\n");

    let resolveBuild!: (output: BuildOutput) => void;
    let nextBuild = new Promise<BuildOutput>((resolve) => {
      resolveBuild = resolve;
    });
    const watcher = await watch({
      entry,
      outDir,
      mode: "development",
      frontend: TEST_FRONTEND,
      ...streams,
      onBuild: (output) => resolveBuild(output),
      onError: (error) => {
        throw new Error(error.message);
      },
    });
    watchers.push(watcher);

    await nextBuild;
    nextBuild = new Promise((resolve) => {
      resolveBuild = resolve;
    });

    await writeFile(path.join(appDir, "a.css"), ".a { width: 3px; }\n");
    const output = await nextBuild;

    const bundle = await readFile(output.entryFile, "utf8");
    expect(bundle.match(/^updateStyle\(/gm)).toHaveLength(2);
    expect(bundle).toContain(".a { width: 3px; }");
    expect(bundle).toContain(".b { width: 2px; }");
    expect(bundle).not.toContain(".a { width: 1px; }");
  }, 20000);

  it("reports a syntax error without throwing", async () => {
    const { entry, outDir, streams } = await makeApp(
      `<script setup>\nconst broken = ;\n</script>\n<template><div/></template>\n`,
    );

    const error = await new Promise<{ message: string; stack: string | null }>(
      (resolve, reject) => {
        watch({
          entry,
          outDir,
          mode: "development",
          frontend: TEST_FRONTEND,
          ...streams,
          onBuild: () => reject(new Error("expected a build error, got a successful build")),
          onError: resolve,
        })
          .then((watcher) => watchers.push(watcher))
          .catch(reject);
      },
    );

    expect(error.message).toBeTruthy();
  }, 20000);
});
