// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { Writable } from "node:stream";

import { DevEnvironment } from "vite";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { HotPayload, PluginOption } from "vite";

import * as adapterCore from "../../src/adapterCore.mts";
import { fsLag } from "../support/fsLag.mts";
import { connectRunner, discard, useHmr } from "./hmrApp.mts";
import { TEST_PLUGINS } from "./scratchApp.mts";
import type { BuildFailure, HmrOptions } from "../../src/types.mts";

const { hmr, makeApp, channels } = useHmr("hmr-warm-up");

describe("entry warm-up", () => {
  const APP = `<script setup>\nconst msg = "first";\n</script>\n<template><div>{{ msg }}</div></template>\n`;

  /** Records the entry transforms and whether each had settled when `hmr()` resolved. */
  function watchTransforms() {
    const calls: { url: string; settled: boolean }[] = [];
    const environments: DevEnvironment[] = [];
    const original = Reflect.get(
      DevEnvironment.prototype,
      "transformRequest",
    ) as DevEnvironment["transformRequest"];
    vi.spyOn(DevEnvironment.prototype, "transformRequest").mockImplementation(function (
      this: DevEnvironment,
      url,
    ) {
      const call = { url, settled: false };
      calls.push(call);
      environments.push(this);
      const result = original.call(this, url);
      void result.then(
        () => (call.settled = true),
        () => (call.settled = true),
      );
      return result;
    });
    return Object.assign(calls, { environments });
  }

  afterEach(() => vi.restoreAllMocks());

  function options(entry: string, streams: object, extra: Partial<HmrOptions> = {}) {
    return {
      entry,
      cwd: path.dirname(entry),
      stdout: discard(),
      stderr: discard(),
      notify: () => {},
      reload: () => {},
      onError: () => {},
      ...streams,
      ...extra,
    } as HmrOptions;
  }

  /** Starts a session whose failures are collected, with a runner connected to it. */
  async function startSession(entry: string, streams: object) {
    const errors: BuildFailure[] = [];
    const notified: HotPayload[] = [];
    let client: ReturnType<typeof connectRunner>;
    const channel = await hmr(
      options(entry, streams, {
        notify: (p) => {
          notified.push(p as HotPayload);
          client.notify(p as HotPayload);
        },
        onError: (error) => errors.push(error),
      }),
    );
    channels.push(channel);
    client = connectRunner(channel.dispatch);
    return { errors, notified, channel, runner: client.runner };
  }

  /** An app whose entry imports `broken.mts`, which has a syntax error. */
  async function makeBrokenImport() {
    const app = await makeApp(APP);
    const broken = path.join(path.dirname(app.entry), "broken.mts");
    await writeFile(broken, "export default (;\n");
    await writeFile(app.entry, `import "./broken.mts";\nexport default 1;\n`);
    return { ...app, broken };
  }

  it("transforms the entry and its local imports once, before hmr() resolves", async () => {
    const { entry, streams } = await makeApp(APP);
    await writeFile(entry, `import "incajs";\nimport App from "./App.vue";\nexport default App;\n`);
    const errors: unknown[] = [];
    const calls = watchTransforms();

    channels.push(await hmr(options(entry, streams, { onError: (e) => errors.push(e) })));

    expect(calls.map(({ url, settled }) => ({ url, settled }))).toEqual([
      { url: entry, settled: true },
      { url: "/App.vue", settled: true },
      { url: "\0plugin-vue:export-helper", settled: true },
    ]);
    expect(errors).toEqual([]);
  }, 20000);

  it("reports the entry's own failure before hmr() resolves", async () => {
    const { entry, streams } = await makeApp(APP);
    await writeFile(entry, "export default (;\n");

    const { errors } = await startSession(entry, streams);

    expect(errors).toHaveLength(1);
  }, 20000);

  it("does not report the entry's own failure again when the host fetches it", async () => {
    const { entry, streams } = await makeApp(APP);
    await writeFile(entry, "export default (;\n");
    const { errors, runner } = await startSession(entry, streams);

    await expect(runner.import(entry)).rejects.toThrow("entry");

    expect(errors).toHaveLength(1);
  }, 20000);

  it("reports a broken import of the entry with the fault of a failed update", async () => {
    const { entry, streams } = await makeBrokenImport();

    const { errors } = await startSession(entry, streams);

    expect(errors).toEqual([
      expect.objectContaining({
        ...adapterCore.bundlerFault(errors[0]!.message),
        stack: expect.stringContaining("broken.mts") as string,
      }),
    ]);
  }, 20000);

  it("prints no line of Vite's own for a broken import", async () => {
    const { entry } = await makeBrokenImport();
    const chunks: string[] = [];
    const sink = new Writable({
      write(chunk, _encoding, callback) {
        chunks.push(String(chunk));
        callback();
      },
    });

    channels.push(await hmr(options(entry, { stdout: sink, stderr: sink, quiet: false })));

    expect(chunks.join("")).toBe("");
  }, 20000);

  it("transforms no further module once the signal aborts", async () => {
    const { entry } = await makeBrokenImport();
    const controller = new AbortController();
    const quitting = (): PluginOption[] => [
      TEST_PLUGINS(),
      {
        name: "quit-at-entry",
        transform(_code, id) {
          if (id === entry) controller.abort();
        },
      },
    ];
    const calls = watchTransforms();

    channels.push(await hmr(options(entry, {}, { signal: controller.signal }), quitting));

    expect(calls.map(({ url }) => url)).toEqual([entry]);
  }, 20000);

  it("reports every broken module", async () => {
    const { entry, streams } = await makeApp(APP);
    const dir = path.dirname(entry);
    await writeFile(path.join(dir, "a.mts"), "export default (;\n");
    await writeFile(path.join(dir, "b.mts"), "export default );\n");
    await writeFile(entry, `import "./a.mts";\nimport "./b.mts";\nexport default 1;\n`);

    const { errors } = await startSession(entry, streams);

    expect(errors.map(({ message }) => message).sort()).toEqual([
      expect.stringContaining("a.mts"),
      expect.stringContaining("b.mts"),
    ]);
  }, 20000);

  it("reports a broken module two imports down", async () => {
    const { entry, streams } = await makeApp(APP);
    const dir = path.dirname(entry);
    await writeFile(path.join(dir, "a.mts"), `import "./deep.mts";\n`);
    await writeFile(path.join(dir, "deep.mts"), "export default (;\n");
    await writeFile(entry, `import "./a.mts";\nexport default 1;\n`);

    const { errors } = await startSession(entry, streams);

    expect(errors.map(({ message }) => message)).toEqual([expect.stringContaining("deep.mts")]);
  }, 20000);

  it("reports no failure for a file that a plugin watches from a module", async () => {
    const { entry, streams } = await makeApp(APP);
    const notes = path.join(path.dirname(entry), "notes.md");
    await writeFile(notes, "# notes\n");
    const watching = (): PluginOption[] => [
      TEST_PLUGINS(),
      {
        name: "watch-notes",
        transform(_code, id) {
          if (id === entry) this.addWatchFile(notes);
        },
      },
    ];
    const errors: BuildFailure[] = [];

    channels.push(await hmr(options(entry, streams, { onError: (e) => errors.push(e) }), watching));

    expect(errors).toEqual([]);
  }, 20000);

  it("reports no failure for an import of a data URL", async () => {
    const { entry, streams } = await makeApp(APP);
    await writeFile(entry, `import "data:text/javascript,export default 1";\nexport default 1;\n`);

    const { errors } = await startSession(entry, streams);

    expect(errors).toEqual([]);
  }, 20000);

  it("reports a broken module imported through a virtual module", async () => {
    const { entry, streams, broken } = await makeBrokenImport();
    await writeFile(entry, `import "virtual:routes";\nexport default 1;\n`);
    const routing = (): PluginOption[] => [
      TEST_PLUGINS(),
      {
        name: "routes",
        resolveId: (id) => (id === "virtual:routes" ? "\0routes" : undefined),
        load: (id) =>
          id === "\0routes" ? `export default () => import(${JSON.stringify(broken)});` : undefined,
      },
    ];
    const errors: BuildFailure[] = [];

    channels.push(await hmr(options(entry, streams, { onError: (e) => errors.push(e) }), routing));

    expect(errors).toHaveLength(1);
  }, 20000);

  it("resolves when local modules import each other", async () => {
    const { entry, streams } = await makeApp(APP);
    const dir = path.dirname(entry);
    await writeFile(path.join(dir, "a.mts"), `import "./b.mts";\n`);
    await writeFile(path.join(dir, "b.mts"), `import "./a.mts";\n`);
    await writeFile(entry, `import "./a.mts";\nexport default 1;\n`);

    const { errors } = await startSession(entry, streams);

    expect(errors).toEqual([]);
  }, 20000);

  it("does not report a broken import again when the host fetches it", async () => {
    const { entry, streams, broken } = await makeBrokenImport();
    const { errors, runner } = await startSession(entry, streams);

    await expect(runner.import(broken)).rejects.toThrow("broken.mts");

    expect(errors).toHaveLength(1);
  }, 20000);

  /** Waits long enough for the events of the writes before it, which report nothing to wait on. */
  const eventsToSettle = () => new Promise((resolve) => setTimeout(resolve, 1000));

  it("does not report a broken import again after a file it never loads appears", async () => {
    const { entry, streams, broken } = await makeBrokenImport();
    await fsLag();
    const { errors, runner } = await startSession(entry, streams);
    await fsLag();

    await writeFile(path.join(path.dirname(entry), "notes.md"), "# notes\n");
    await eventsToSettle();
    await expect(runner.import(broken)).rejects.toThrow("broken.mts");

    expect(errors).toHaveLength(1);
  }, 30000);

  it("does not report a broken import again after a file it never loads is removed", async () => {
    const { entry, streams, broken } = await makeBrokenImport();
    const unrelated = path.join(path.dirname(entry), "notes.md");
    await writeFile(unrelated, "# notes\n");
    await fsLag();
    const { errors, runner } = await startSession(entry, streams);
    await fsLag();

    await rm(unrelated);
    await eventsToSettle();
    await expect(runner.import(broken)).rejects.toThrow("broken.mts");

    expect(errors).toHaveLength(1);
  }, 30000);

  it("does not report a broken component again when a write leaves its content", async () => {
    const source = `<script setup>\nconst oops = (;\n</script>\n<template><div></div></template>\n`;
    const { entry, streams, vuePath } = await makeApp(source);
    await fsLag();
    const { errors } = await startSession(entry, streams);
    await fsLag();

    await writeFile(vuePath, source);
    await eventsToSettle();

    expect(errors).toHaveLength(1);
  }, 30000);

  it("does not report a failure again at the host's second fetch of it", async () => {
    const { entry, streams, broken } = await makeBrokenImport();
    const { errors, runner } = await startSession(entry, streams);

    await expect(runner.import(broken)).rejects.toThrow("broken.mts");
    await expect(runner.import(broken)).rejects.toThrow("broken.mts");

    expect(errors).toHaveLength(1);
  }, 20000);

  it("reports a failure that is left after an edit", async () => {
    const { entry, streams, broken } = await makeBrokenImport();
    await fsLag();
    const { errors, notified, runner } = await startSession(entry, streams);
    await fsLag();

    // The same error on the same line, so the key of the failure stays.
    await writeFile(broken, "export default (;\n// edited\n");
    await vi.waitFor(
      () =>
        expect(notified).toContainEqual({
          type: "custom",
          event: "file-changed",
          data: { file: broken },
        }),
      { timeout: 15000 },
    );
    await expect(runner.import(broken)).rejects.toThrow("broken.mts");

    expect(errors.map(({ message }) => message)).toEqual([errors[0]!.message, errors[0]!.message]);
  }, 20000);

  it("does not report a failure again after a retry that finds the files unchanged", async () => {
    const { entry, streams, broken } = await makeBrokenImport();
    const { errors, channel, runner } = await startSession(entry, streams);

    channel.dispatch({ type: "custom", event: "inca:retry" });
    await expect(runner.import(broken)).rejects.toThrow("broken.mts");

    expect(errors).toHaveLength(1);
  }, 20000);

  it("serves a repaired file with its new code by the next fetch", async () => {
    const { entry, streams, broken } = await makeBrokenImport();
    const { runner } = await startSession(entry, streams);

    await writeFile(broken, `export default "repaired";\n`);

    await expect(runner.import(broken)).resolves.toMatchObject({ default: "repaired" });
  }, 20000);

  it("emits file-changed for a save after hmr() resolves", async () => {
    const { entry, vuePath, streams } = await makeApp(APP);
    const notified: unknown[] = [];
    let client: ReturnType<typeof connectRunner>;
    const channel = await hmr(
      options(entry, streams, {
        notify: (p) => {
          notified.push(p);
          client.notify(p as HotPayload);
        },
      }),
    );
    channels.push(channel);
    client = connectRunner(channel.dispatch);
    await fsLag();

    await writeFile(vuePath, APP.replace("{{ msg }}", "saved {{ msg }}"));

    await vi.waitFor(
      () =>
        expect(notified).toContainEqual({
          type: "custom",
          event: "file-changed",
          data: { file: vuePath },
        }),
      { timeout: 15000 },
    );
    const app = (await client.runner.import(vuePath)) as { default: { render: () => void } };
    expect(String(app.default.render)).toContain("saved ");
  }, 20000);
});
