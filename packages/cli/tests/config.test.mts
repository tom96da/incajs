// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { mkdir, rm, symlink, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import path from "node:path";

import dedent from "ts-dedent";
import { afterAll, beforeAll, describe, expect, it, onTestFinished, vi } from "vitest";

import {
  loadIncaConfig,
  resolveAppConfig,
  resolveBuildConfig,
  resolveRuntimeConfig,
} from "../src/config/loader.mts";
import { scratchConfigApp } from "./scratchConfigApp.mts";

const { setUp, tearDown, makeApp } = scratchConfigApp("config");

beforeAll(setUp);
afterAll(tearDown);

describe("resolveAppConfig against a real inca.config.ts", () => {
  it("loads a config file that itself imports defineConfig", async () => {
    const app = await makeApp({ name: "scratch-app" });

    const definePath = path
      .relative(app, path.join(import.meta.dirname, "../src/config/index.mts"))
      .split(path.sep)
      .join("/");
    await writeFile(
      path.join(app, "inca.config.ts"),
      dedent`
        import { defineConfig } from "${definePath}";

        export default defineConfig({ productName: "Scratch App" });
      `,
    );

    await expect(resolveAppConfig(app)).resolves.toMatchObject({
      productName: "Scratch App",
    });
  });
});

describe("resolveAppConfig's productName", () => {
  it.each(["My App", "日本語アプリ", "todo-2"])("keeps %j", async (productName) => {
    const app = await makeApp({ name: "scratch-app", inca: { productName } });

    await expect(resolveAppConfig(app)).resolves.toMatchObject({ productName });
  });

  it.each(["../escape", "a/b", "a\\b", "a:b", ".", "..", "   ", "My App ", "a\0b"])(
    "refuses %j, which can't name a directory",
    async (productName) => {
      const app = await makeApp({ name: "scratch-app", inca: { productName } });

      await expect(resolveAppConfig(app)).rejects.toThrow(
        expect.objectContaining({ code: "ERR_INCA_PRODUCT_NAME_INVALID" }),
      );
    },
  );

  it("refuses one that isn't a string", async () => {
    const app = await makeApp({ name: "scratch-app", inca: { productName: 1 } });

    await expect(resolveAppConfig(app)).rejects.toThrow(
      expect.objectContaining({ code: "ERR_INCA_PRODUCT_NAME_INVALID" }),
    );
  });
});

describe("resolveAppConfig's dev", () => {
  it("resolves the default stack path style for an app that declares none", async () => {
    const app = await makeApp({ name: "scratch-app" });

    await expect(resolveAppConfig(app)).resolves.toMatchObject({
      dev: { stackPaths: "relative" },
    });
  });

  it("resolves the stack path style an app declared", async () => {
    const app = await makeApp({ name: "scratch-app", inca: { dev: { stackPaths: "absolute" } } });

    await expect(resolveAppConfig(app)).resolves.toMatchObject({
      dev: { stackPaths: "absolute" },
    });
  });
});

describe("resolveAppConfig's outDir", () => {
  it.each(["", ".", "..", "src", "node_modules"])(
    "refuses %j, which holds the app's sources",
    async (outDir) => {
      const app = await makeApp({ name: "scratch-app", inca: { outDir } });

      await expect(resolveAppConfig(app)).rejects.toThrow(
        expect.objectContaining({
          code: "ERR_INCA_OUT_DIR_INVALID",
          message: expect.stringMatching(
            / set it to a directory the build can own, such as "dist"$/,
          ),
        }),
      );
    },
  );

  it("refuses one that holds a configured entry", async () => {
    const app = await makeApp({
      name: "scratch-app",
      inca: { outDir: "app", entry: "app/main.mts" },
    });

    await expect(resolveAppConfig(app)).rejects.toThrow(
      expect.objectContaining({
        code: "ERR_INCA_OUT_DIR_INVALID",
        message: expect.stringMatching(/ set it to a directory the build can own, such as "dist"$/),
      }),
    );
  });
});

describe("resolveBuildConfig's outDir", () => {
  it("refuses the app's root", async () => {
    const app = await makeApp({ name: "scratch-app", inca: { outDir: "." } });

    await expect(resolveBuildConfig(app)).rejects.toThrow(
      expect.objectContaining({ code: "ERR_INCA_OUT_DIR_INVALID" }),
    );
  });

  it.each(["dist", "..foo", "../sibling-out"])("allows %j", async (outDir) => {
    const app = await makeApp({ name: "scratch-app", inca: { outDir } });

    await expect(resolveBuildConfig(app)).resolves.toMatchObject({
      outDir: path.resolve(app, outDir),
    });
  });
});

describe("resolveBuildConfig's sourcemap", () => {
  it("turns on from the inca key", async () => {
    const on = await makeApp({ name: "scratch-app", inca: { sourcemap: true } });

    await expect(resolveBuildConfig(on)).resolves.toMatchObject({ sourcemap: true });
  });
});

describe.skipIf(process.platform === "win32")("outDir through a symlink", () => {
  it("refuses a symlink to src/", async () => {
    const app = await makeApp({ name: "scratch-app", inca: { outDir: "out" } });
    await mkdir(path.join(app, "src"));
    await symlink(path.join(app, "src"), path.join(app, "out"));

    await expect(resolveBuildConfig(app)).rejects.toThrow(
      expect.objectContaining({ code: "ERR_INCA_OUT_DIR_INVALID" }),
    );
  });

  it("refuses src/ reached through a symlink to the app's root", async () => {
    const app = await makeApp({ name: "scratch-app", inca: { outDir: "link/src" } });
    await symlink(app, path.join(app, "link"));

    await expect(resolveBuildConfig(app)).rejects.toThrow(
      expect.objectContaining({ code: "ERR_INCA_OUT_DIR_INVALID" }),
    );
  });

  it("refuses a dangling symlink into src/", async () => {
    const app = await makeApp({ name: "scratch-app", inca: { outDir: "out" } });
    await symlink(path.join(app, "src", "missing"), path.join(app, "out"));

    await expect(resolveBuildConfig(app)).rejects.toThrow(
      expect.objectContaining({ code: "ERR_INCA_OUT_DIR_INVALID" }),
    );
  });

  it("refuses a symlink to a directory that contains the app", async () => {
    const app = await makeApp({ name: "scratch-app", inca: { outDir: "up" } });
    await symlink(path.dirname(app), path.join(app, "up"));

    await expect(resolveBuildConfig(app)).rejects.toThrow(
      expect.objectContaining({ code: "ERR_INCA_OUT_DIR_INVALID" }),
    );
  });

  it("refuses an outDir in the real src/ when the app is reached through a symlink", async () => {
    const app = await makeApp({ name: "scratch-app" });
    await mkdir(path.join(app, "src"));
    const viaLink = `${app}-link`;
    await symlink(app, viaLink);
    await writeFile(
      path.join(app, "package.json"),
      JSON.stringify({
        type: "module",
        name: "scratch-app",
        inca: { outDir: path.join(app, "src") },
      }),
    );

    await expect(resolveBuildConfig(viaLink)).rejects.toThrow(
      expect.objectContaining({ code: "ERR_INCA_OUT_DIR_INVALID" }),
    );
  });

  it("allows a directory that does not exist yet", async () => {
    const app = await makeApp({ name: "scratch-app", inca: { outDir: "a/b/dist" } });

    await expect(resolveBuildConfig(app)).resolves.toMatchObject({
      outDir: path.join(app, "a/b/dist"),
    });
  });
});

describe("resolveRuntimeConfig", () => {
  it("refuses a name that can't name a directory", async () => {
    const app = await makeApp({ name: "scratch-app", inca: { productName: "a/b" } });

    await expect(resolveRuntimeConfig(app)).rejects.toThrow(
      expect.objectContaining({ code: "ERR_INCA_PRODUCT_NAME_INVALID" }),
    );
  });

  it("carries the window an app declared, and the name it is known by", async () => {
    const app = await makeApp({
      name: "scratch-app",
      inca: { productName: "Demo", window: { width: 1024 } },
    });

    await expect(resolveRuntimeConfig(app)).resolves.toEqual({
      name: "Demo",
      identifier: "org.inca.demo",
      window: { width: 1024 },
    });
  });

  it("throws one coded error naming the file when package.json is malformed", async () => {
    const app = await makeApp({});
    await writeFile(path.join(app, "package.json"), "{ not json");

    await expect(resolveRuntimeConfig(app)).rejects.toThrow(
      expect.objectContaining({
        code: "ERR_INCA_PACKAGE_JSON_INVALID",
        message: expect.stringContaining(path.join(app, "package.json")),
      }),
    );
  });

  it("carries only the window of an app with no package.json", async () => {
    const app = await makeApp({});
    await rm(path.join(app, "package.json"));
    await writeFile(path.join(app, "inca.config.json"), JSON.stringify({ window: { width: 800 } }));

    await expect(resolveRuntimeConfig(app)).resolves.toEqual({
      name: undefined,
      identifier: undefined,
      window: { width: 800 },
    });
  });

  it("resolves to an empty config for an app that declares nothing", async () => {
    const app = await makeApp({});

    await expect(resolveRuntimeConfig(app)).resolves.toEqual({});
  });

  it("carries the default stack path style with dev", async () => {
    const app = await makeApp({});

    await expect(resolveRuntimeConfig(app, { dev: true })).resolves.toEqual({
      dev: { stackPaths: "relative" },
    });
  });

  it("leaves dev.hmr out of what the host reads", async () => {
    const app = await makeApp({ inca: { dev: { stackPaths: "absolute", hmr: false } } });

    await expect(resolveRuntimeConfig(app, { dev: true })).resolves.toEqual({
      dev: { stackPaths: "absolute" },
    });
  });

  it("carries the stack path style an app declared with dev", async () => {
    const app = await makeApp({ inca: { dev: { stackPaths: "absolute" } } });

    await expect(resolveRuntimeConfig(app, { dev: true })).resolves.toMatchObject({
      dev: { stackPaths: "absolute" },
    });
  });

  it("resolves no frontend or bundler, so an invalid bundler passes", async () => {
    const app = await makeApp({ inca: { bundler: 3 } });

    await expect(resolveRuntimeConfig(app)).resolves.toEqual({});
  });

  it("leaves dev out without dev", async () => {
    const app = await makeApp({ inca: { dev: { stackPaths: "absolute" } } });

    expect(await resolveRuntimeConfig(app)).not.toHaveProperty("dev");
  });
});

describe("the config module cache", () => {
  it.each([".js", ".ts", ".mjs", ".cjs", ".mts", ".cts"])(
    "drops a cached inca.config%s before a load",
    async (ext) => {
      const app = await makeApp({ name: "scratch-app" });
      const key = path.join(app, "inca.config" + ext);
      const cache = createRequire(import.meta.url).cache;
      cache[key] = {} as NodeJS.Module;

      await resolveBuildConfig(app);

      expect(key in cache).toBe(false);
    },
  );
});

/** Writes the package `name` into the `node_modules` of `app`, with `source` as its module. */
async function writePackage(
  app: string,
  name: string,
  source: string,
  files: Record<string, string> = {},
  exports: object = { import: "./index.mjs" },
): Promise<void> {
  const dir = path.join(app, "node_modules", name);
  await mkdir(dir, { recursive: true });
  await writeFile(path.join(dir, "package.json"), JSON.stringify({ name, exports }));
  await writeFile(path.join(dir, "index.mjs"), source);
  for (const [file, text] of Object.entries(files)) await writeFile(path.join(dir, file), text);
}

/** Loads the config of `app` that sets `frontend` to the source text `value`. */
async function frontendOf(app: string, value: string): Promise<unknown> {
  await writeFile(path.join(app, "inca.config.mjs"), `export default { frontend: ${value} };\n`);
  return (await resolveBuildConfig(app)).frontend;
}

describe("a frontend that a config names by module", () => {
  it("is what the default export makes, called with no argument for a name", async () => {
    const app = await makeApp({ name: "scratch-app" });
    await writePackage(app, "alpha", "export default (...args) => ({ args });\n");

    expect(await frontendOf(app, '"alpha"')).toEqual({ args: [undefined] });
  });

  it("is what the default export makes, called with the second item of a pair", async () => {
    const app = await makeApp({ name: "scratch-app" });
    await writePackage(app, "alpha", "export default (...args) => ({ args });\n");

    expect(await frontendOf(app, '["alpha", { mode: 1 }]')).toEqual({ args: [{ mode: 1 }] });
  });

  it("is what the default export makes, called with no argument for a pair of one", async () => {
    const app = await makeApp({ name: "scratch-app" });
    await writePackage(app, "alpha", "export default (...args) => ({ args });\n");

    expect(await frontendOf(app, '["alpha"]')).toEqual({ args: [undefined] });
  });

  it("is what the promise of the default export resolves to", async () => {
    const app = await makeApp({ name: "scratch-app" });
    await writePackage(app, "alpha", "export default async () => ({ late: true });\n");

    expect(await frontendOf(app, '"alpha"')).toEqual({ late: true });
  });

  it("resolves from the app root with the import condition only", async () => {
    const app = await makeApp({ name: "scratch-app" });
    await writePackage(
      app,
      "alpha",
      "export default () => ({ from: 'import' });\n",
      { "node.mjs": "export default () => ({ from: 'node' });\n" },
      { node: "./node.mjs", import: "./index.mjs" },
    );

    expect(await frontendOf(app, '"alpha"')).toEqual({ from: "import" });
  });

  it("is refused when the module can't be found", async () => {
    const app = await makeApp({ name: "scratch-app" });

    await expect(frontendOf(app, '"missing-frontend"')).rejects.toThrow(
      expect.objectContaining({
        code: "ERR_INCA_CONFIG_INVALID",
        message: expect.stringContaining('"missing-frontend" in inca.config.ts can\'t be loaded: '),
      }),
    );
  });

  it("is refused when the default export is no function", async () => {
    const app = await makeApp({ name: "scratch-app" });
    await writePackage(app, "alpha", "export default { not: 'a function' };\n");

    await expect(frontendOf(app, '"alpha"')).rejects.toThrow(
      expect.objectContaining({
        code: "ERR_INCA_CONFIG_INVALID",
        message: '"alpha" in inca.config.ts has no default export that is a function',
      }),
    );
  });

  it.each([
    ["3", "3"],
    ["Promise.resolve(null)", "null"],
  ])("is refused when the default export makes %s", async (made, shown) => {
    const app = await makeApp({ name: "scratch-app" });
    await writePackage(app, "alpha", `export default () => ${made};\n`);

    await expect(frontendOf(app, '"alpha"')).rejects.toThrow(
      expect.objectContaining({
        code: "ERR_INCA_CONFIG_INVALID",
        message: `"alpha" in inca.config.ts made ${shown}. it must make an object`,
      }),
    );
  });
});

describe("one loaded config given to the three resolvers", () => {
  it("runs no config or factory a second time", async () => {
    const app = await makeApp({ name: "scratch-app" });
    const counts = { config: 0, frontend: 0, bundler: 0 };
    vi.stubGlobal("incaCounts", counts);
    onTestFinished(() => void vi.unstubAllGlobals());
    for (const name of ["frontend", "bundler"]) {
      await writePackage(
        app,
        `counted-${name}`,
        `export default () => (globalThis.incaCounts.${name}++, {});\n`,
      );
    }
    await writeFile(
      path.join(app, "inca.config.mjs"),
      dedent`
        globalThis.incaCounts.config++;
        export default { frontend: "counted-frontend", bundler: "counted-bundler" };
      `,
    );

    const loaded = await loadIncaConfig(app);
    await resolveBuildConfig(app, loaded);
    await resolveAppConfig(app, loaded);
    await resolveRuntimeConfig(app, { loaded });

    expect(counts).toEqual({ config: 1, frontend: 1, bundler: 1 });
  });
});
