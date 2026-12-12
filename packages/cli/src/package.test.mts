// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { existsSync } from "node:fs";
import { chmod, mkdir, mkdtemp, readFile, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { Writable } from "node:stream";

import dedent from "ts-dedent";
import { afterEach, describe, expect, it, onTestFinished, vi } from "vitest";

vi.mock("./host/index.mts", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./host/index.mts")>();
  return {
    ...actual,
    resolveHostBin: vi.fn<typeof actual.resolveHostBin>(actual.resolveHostBin),
    hostLicenseFiles: vi.fn<typeof actual.hostLicenseFiles>(() => Promise.resolve([])),
  };
});

import { IncaError } from "./error.mts";
import { hostLicenseFiles, resolveHostBin } from "./host/index.mts";
import { packageApp } from "./package.mts";
import type { PackageTarget } from "./package.mts";
import type { Bundler, BuildOptions, BuildOutput, Frontend, Watcher } from "./types.mts";

const ALPHA: Frontend = {
  peers: [],
  appFile: "App.alpha",
  entryCode: (appImport) => `load(${appImport});`,
  inject: {},
  styleModule: "alpha-style",
};

const mockedResolveHostBin = vi.mocked(resolveHostBin);
const mockedLicenseFiles = vi.mocked(hostLicenseFiles);

let cwd: string | undefined;

afterEach(async () => {
  mockedLicenseFiles.mockClear();
  if (cwd) await rm(cwd, { recursive: true, force: true });
  cwd = undefined;
});

/**
 * A bundler stand-in that writes real content to `outDir`, since packaging
 * copies it onward: an entry plus a chunk, so the copy has to preserve both.
 */
function fakeBundler(): Bundler {
  return {
    watch: (): Promise<Watcher> => Promise.reject(new Error("not used by packageApp()")),
    build: async ({ outDir, sourcemap }): Promise<BuildOutput> => {
      await mkdir(path.join(outDir, "chunks"), { recursive: true });
      await writeFile(path.join(outDir, "bundle.js"), "console.log('packaged');\n");
      await writeFile(path.join(outDir, "chunks", "shared.js"), "export const shared = true;\n");
      const files = ["bundle.js", "chunks/shared.js"];
      if (sourcemap) {
        await writeFile(path.join(outDir, "bundle.js.map"), "{}");
        files.push("bundle.js.map");
      }
      return { outDir, entryFile: path.join(outDir, "bundle.js"), files };
    },
  };
}

/** A stand-in host binary: real content and the executable bit, nothing that runs. */
async function makeHostBin(dir: string): Promise<string> {
  const hostBin = path.join(dir, "inca-host");
  await writeFile(hostBin, "#!/bin/sh\necho stand-in\n");
  await chmod(hostBin, 0o755);
  return hostBin;
}

async function makeApp(pkg: object): Promise<string> {
  cwd = await mkdtemp(path.join(tmpdir(), "inca-package-"));
  // Node needs "type": "module" to load an inca.config.ts without a
  // reparse-as-ESM warning. Every real app already has this.
  await writeFile(path.join(cwd, "package.json"), JSON.stringify({ type: "module", ...pkg }));
  return cwd;
}

function makeSink(): { stream: Writable; text: () => string } {
  const chunks: string[] = [];
  const stream = new Writable({
    write(chunk, _encoding, callback) {
      chunks.push(String(chunk));
      callback();
    },
  });
  return { stream, text: () => chunks.join("") };
}

describe("packageApp", () => {
  it("resolves the host for the app with its own stderr", async () => {
    const app = await makeApp({ name: "click_counter" });
    const stderr = makeSink();
    mockedResolveHostBin.mockRejectedValueOnce(new IncaError("ERR_INCA_HOST_BIN_UNRESOLVED", "m"));

    await expect(
      packageApp({
        cwd: app,
        entry: "unused",
        frontend: ALPHA,
        bundler: fakeBundler(),
        target: "linux",
        stdout: makeSink().stream,
        stderr: stderr.stream,
      }),
    ).rejects.toThrow(expect.objectContaining({ code: "ERR_INCA_HOST_BIN_UNRESOLVED" }));

    expect(mockedResolveHostBin).toHaveBeenCalledWith(app, stderr.stream);
  });

  it("hands the bundler no dev member when packaging", async () => {
    const app = await makeApp({
      name: "click_counter",
      inca: { dev: { stackPaths: "absolute" } },
    });
    const hostBin = await makeHostBin(app);
    const bundler = fakeBundler();
    let seen: BuildOptions | undefined;
    const build = bundler.build.bind(bundler);
    bundler.build = (options) => {
      seen = options;
      return build(options);
    };

    await packageApp({
      cwd: app,
      entry: "unused",
      frontend: ALPHA,
      bundler,
      hostBin,
      target: "linux",
      stdout: makeSink().stream,
      stderr: makeSink().stream,
    });

    expect(seen?.runtimeConfig).not.toHaveProperty("dev");
  });

  it("hands the frontend to the build", async () => {
    const app = await makeApp({ name: "click_counter" });
    await mkdir(path.join(app, "src"));
    await writeFile(path.join(app, "src/App.alpha"), "alpha\n");
    const hostBin = await makeHostBin(app);
    const bundler = fakeBundler();
    let seen: BuildOptions | undefined;
    const build = bundler.build.bind(bundler);
    bundler.build = (options) => {
      seen = options;
      return build(options);
    };

    await packageApp({
      cwd: app,
      frontend: ALPHA,
      bundler,
      hostBin,
      target: "linux",
      stdout: makeSink().stream,
      stderr: makeSink().stream,
    });

    expect(seen?.entry).toBe(path.join(app, "node_modules/.inca/entry.mts"));
  });

  it("builds with the frontend and the bundler of the config when the options give none", async () => {
    const app = await makeApp({ name: "click_counter" });
    await writeFile(
      path.join(app, "inca.config.mjs"),
      dedent`
        export default {
          frontend: { peers: [], appFile: "App.alpha", entryCode: () => "", inject: {}, styleModule: "s" },
          bundler: {
            watch: () => Promise.reject(new Error("unused")),
            build: async ({ outDir, frontend }) => {
              const { mkdir, writeFile } = await import("node:fs/promises");
              await mkdir(outDir, { recursive: true });
              await writeFile(outDir + "/bundle.js", frontend.appFile);
              return { outDir, entryFile: outDir + "/bundle.js", files: ["bundle.js"] };
            },
          },
        };
      `,
    );
    const hostBin = await makeHostBin(app);

    const { appPath } = await packageApp({
      cwd: app,
      entry: "unused",
      hostBin,
      target: "linux",
      stdout: makeSink().stream,
      stderr: makeSink().stream,
    });

    expect(await readFile(path.join(appPath, "bundle.js"), "utf8")).toBe("App.alpha");
  });

  it("refuses a config the host cannot read before laying out the app", async () => {
    const app = await makeApp({ name: "click_counter" });
    const hostBin = path.join(app, "inca-host");
    await writeFile(hostBin, "#!/bin/sh\necho 'failed to read x: permission denied' >&2\nexit 1\n");
    await chmod(hostBin, 0o755);

    await expect(
      packageApp({
        cwd: app,
        entry: "unused",
        frontend: ALPHA,
        bundler: fakeBundler(),
        hostBin,
        target: "linux",
        stdout: makeSink().stream,
        stderr: makeSink().stream,
      }),
    ).rejects.toThrow(expect.objectContaining({ code: "ERR_INCA_CONFIG_INVALID" }));
    expect(existsSync(path.join(app, "dist/click_counter"))).toBe(false);
  });

  it("lays out a macOS .app with the host, bundle and Info.plist", async () => {
    const app = await makeApp({ name: "click_counter", version: "1.2.3" });
    const hostBin = await makeHostBin(app);

    const { appPath } = await packageApp({
      cwd: app,
      entry: "unused",
      frontend: ALPHA,
      bundler: fakeBundler(),
      hostBin,
      target: "macos",
      stdout: makeSink().stream,
      stderr: makeSink().stream,
    });

    expect(appPath).toBe(path.join(app, "dist/click_counter.app"));

    const executable = path.join(appPath, "Contents/MacOS/click_counter");
    expect(await readFile(executable, "utf8")).toContain("stand-in");
    expect((await stat(executable)).mode & 0o111).not.toBe(0);

    expect(await readFile(path.join(appPath, "Contents/Resources/bundle.js"), "utf8")).toContain(
      "packaged",
    );
    expect(
      await readFile(path.join(appPath, "Contents/Resources/chunks/shared.js"), "utf8"),
    ).toContain("shared");
    expect(await readFile(path.join(appPath, "Contents/PkgInfo"), "utf8")).toBe("APPL????");

    const plist = await readFile(path.join(appPath, "Contents/Info.plist"), "utf8");
    expect(plist).toContain("<key>CFBundleExecutable</key>\n\t<string>click_counter</string>");
    expect(plist).toContain(
      "<key>CFBundleIdentifier</key>\n\t<string>org.inca.click-counter</string>",
    );
    expect(plist).toContain("<key>CFBundleVersion</key>\n\t<string>1.2.3</string>");
    expect(plist).toContain("<key>NSHighResolutionCapable</key>\n\t<true/>");
  });

  it("lays out a plain Linux directory with the host and bundle", async () => {
    const app = await makeApp({ name: "click_counter", version: "1.2.3" });
    const hostBin = await makeHostBin(app);

    const { appPath } = await packageApp({
      cwd: app,
      entry: "unused",
      frontend: ALPHA,
      bundler: fakeBundler(),
      hostBin,
      target: "linux",
      stdout: makeSink().stream,
      stderr: makeSink().stream,
    });

    expect(appPath).toBe(path.join(app, "dist/click-counter"));
    expect(await readFile(path.join(appPath, "click-counter"), "utf8")).toContain("stand-in");
    expect(await readFile(path.join(appPath, "bundle.js"), "utf8")).toContain("packaged");
    expect(await readFile(path.join(appPath, "chunks/shared.js"), "utf8")).toContain("shared");
  });

  it("copies bundle.js.map into the Linux directory when the build writes it", async () => {
    const app = await makeApp({ name: "click_counter", version: "1.2.3" });
    const hostBin = await makeHostBin(app);
    const { appPath } = await packageApp({
      cwd: app,
      entry: "unused",
      frontend: ALPHA,
      bundler: fakeBundler(),
      hostBin,
      sourcemap: true,
      target: "linux",
      stdout: makeSink().stream,
      stderr: makeSink().stream,
    });

    expect(await readFile(path.join(appPath, "bundle.js.map"), "utf8")).toBe("{}");
  });

  it("reports a generated identifier when the app didn't set one", async () => {
    const app = await makeApp({ name: "click_counter", version: "1.0.0" });
    const hostBin = await makeHostBin(app);
    const sink = makeSink();

    await packageApp({
      cwd: app,
      entry: "unused",
      frontend: ALPHA,
      bundler: fakeBundler(),
      hostBin,
      target: "linux",
      stdout: makeSink().stream,
      stderr: sink.stream,
    });

    expect(sink.text()).toContain("org.inca.click-counter");
  });

  it("stays quiet about the identifier when the app set one", async () => {
    const app = await makeApp({ name: "click_counter", version: "1.0.0" });
    await writeFile(
      path.join(app, "inca.config.ts"),
      `export default { identifier: "com.example.click-counter" };\n`,
    );
    const hostBin = await makeHostBin(app);
    const sink = makeSink();

    await packageApp({
      cwd: app,
      entry: "unused",
      frontend: ALPHA,
      bundler: fakeBundler(),
      hostBin,
      target: "linux",
      stdout: makeSink().stream,
      stderr: sink.stream,
    });

    expect(sink.text()).toBe("");
  });

  it('warns when package.json\'s deprecated "inca" key supplied anything', async () => {
    const app = await makeApp({
      name: "click_counter",
      version: "1.0.0",
      inca: { identifier: "com.example.click-counter" },
    });
    const hostBin = await makeHostBin(app);
    const sink = makeSink();

    await packageApp({
      cwd: app,
      entry: "unused",
      frontend: ALPHA,
      bundler: fakeBundler(),
      hostBin,
      target: "linux",
      stdout: makeSink().stream,
      stderr: sink.stream,
    });

    expect(sink.text()).toContain('the "inca" key in package.json is deprecated');
  });

  it("lets inca.config.ts supply productName", async () => {
    const app = await makeApp({ name: "click_counter", version: "1.0.0" });
    await writeFile(
      path.join(app, "inca.config.ts"),
      `export default { productName: "Click Counter" };\n`,
    );
    const hostBin = await makeHostBin(app);

    const { appPath } = await packageApp({
      cwd: app,
      entry: "unused",
      frontend: ALPHA,
      bundler: fakeBundler(),
      hostBin,
      target: "linux",
      stdout: makeSink().stream,
      stderr: makeSink().stream,
    });

    expect(appPath).toBe(path.join(app, "dist/click-counter"));
    expect(await readFile(path.join(appPath, "click-counter"), "utf8")).toContain("stand-in");
  });

  it("rejects a missing host binary with a clear message", async () => {
    const app = await makeApp({ name: "click_counter", version: "1.0.0" });

    await expect(
      packageApp({
        cwd: app,
        entry: "unused",
        frontend: ALPHA,
        bundler: fakeBundler(),
        hostBin: path.join(app, "nonexistent-host"),
        target: "linux",
        stdout: makeSink().stream,
        stderr: makeSink().stream,
      }),
    ).rejects.toThrow(/no host binary/);
  });

  /** Packages a Linux app named `productName` from a build that also lists `extraFile`. */
  async function packageWithOutputFile(productName: string, extraFile: string) {
    const app = await makeApp({ name: "click_counter", version: "1.0.0" });
    await writeFile(
      path.join(app, "inca.config.ts"),
      `export default { productName: ${JSON.stringify(productName)} };\n`,
    );
    const hostBin = await makeHostBin(app);
    const inner = fakeBundler();
    const bundler: Bundler = {
      ...inner,
      build: async (args) => {
        const out = await inner.build(args);
        await mkdir(path.dirname(path.join(args.outDir, extraFile)), { recursive: true });
        await writeFile(path.join(args.outDir, extraFile), "x");
        return { ...out, files: [...out.files, extraFile] };
      },
    };
    return packageApp({
      cwd: app,
      entry: "unused",
      frontend: ALPHA,
      bundler,
      hostBin,
      target: "linux",
      stdout: makeSink().stream,
      stderr: makeSink().stream,
    });
  }

  it.each([
    ["Assets", "assets/a.png"],
    ["chunks", "chunks/other.js"],
    ["Assets", "Assets/x.js"],
  ])("refuses productName %s beside build output %s", async (productName, extraFile) => {
    await expect(packageWithOutputFile(productName, extraFile)).rejects.toMatchObject({
      code: "ERR_INCA_PRODUCT_NAME_INVALID",
      message: expect.stringMatching(/ set a different "productName" in inca\.config\.ts$/),
    });
  });

  it("allows a productName that only resembles a build output entry", async () => {
    const { appPath } = await packageWithOutputFile("assets-x", "assets/a.png");
    expect(await readFile(path.join(appPath, "assets/a.png"), "utf8")).toBe("x");
  });

  async function exists(file: string): Promise<boolean> {
    return (await stat(file).catch(() => undefined)) !== undefined;
  }

  const LICENSE_NAMES = ["NOTICE", "LICENSE-MIT", "LICENSE-APACHE"];

  /** Writes the named files with their name as content, returning their paths. */
  async function makeLicenseFiles(names: string[]): Promise<string[]> {
    const dir = await mkdtemp(path.join(tmpdir(), "inca-license-"));
    onTestFinished(() => rm(dir, { recursive: true, force: true }));
    return Promise.all(
      names.map(async (name) => {
        await writeFile(path.join(dir, name), `text of ${name}`);
        return path.join(dir, name);
      }),
    );
  }

  /** Packages with the host package resolved (no `hostBin` option), as installed. */
  async function packageWithPackagedHost(
    target: PackageTarget,
    licenseFiles: string[],
    extraFile?: string,
    stdout: Writable = makeSink().stream,
  ) {
    const app = await makeApp({ name: "click_counter", version: "1.0.0" });
    mockedResolveHostBin.mockResolvedValueOnce(await makeHostBin(app));
    mockedLicenseFiles.mockResolvedValueOnce(licenseFiles);
    const inner = fakeBundler();
    const bundler: Bundler = {
      ...inner,
      build: async (args) => {
        const out = await inner.build(args);
        if (extraFile === undefined) return out;
        await mkdir(path.dirname(path.join(args.outDir, extraFile)), { recursive: true });
        await writeFile(path.join(args.outDir, extraFile), "mine");
        return { ...out, files: [...out.files, extraFile] };
      },
    };
    return packageApp({
      cwd: app,
      entry: "unused",
      frontend: ALPHA,
      bundler,
      target,
      stdout,
      stderr: makeSink().stream,
    });
  }

  it("copies the license files into Contents/Resources of the macOS app", async () => {
    const { appPath } = await packageWithPackagedHost(
      "macos",
      await makeLicenseFiles(LICENSE_NAMES),
    );

    for (const name of LICENSE_NAMES) {
      expect(await readFile(path.join(appPath, "Contents/Resources", name), "utf8")).toBe(
        `text of ${name}`,
      );
    }
  });

  it("copies the license files into the Linux directory", async () => {
    const { appPath } = await packageWithPackagedHost(
      "linux",
      await makeLicenseFiles(LICENSE_NAMES),
    );

    for (const name of LICENSE_NAMES) {
      expect(await readFile(path.join(appPath, name), "utf8")).toBe(`text of ${name}`);
    }
  });

  it("packages without license files when the host package has none", async () => {
    const stdout = makeSink();
    const { appPath } = await packageWithPackagedHost("linux", [], undefined, stdout.stream);

    for (const name of LICENSE_NAMES) expect(await exists(path.join(appPath, name))).toBe(false);
    expect(stdout.text()).not.toMatch(/license|notice/i);
  });

  it("hands hostLicenseFiles the hostBin option", async () => {
    const app = await makeApp({ name: "click_counter", version: "1.0.0" });
    const hostBin = await makeHostBin(app);
    await packageApp({
      cwd: app,
      entry: "unused",
      frontend: ALPHA,
      bundler: fakeBundler(),
      hostBin,
      target: "linux",
      stdout: makeSink().stream,
      stderr: makeSink().stream,
    });

    expect(mockedLicenseFiles).toHaveBeenCalledWith(hostBin);
  });

  it.each([
    ["exact", (name: string) => name],
    ["lower case", (name: string) => name.toLowerCase()],
  ])("refuses a package whose build output holds NOTICE in %s", async (_form, spell) => {
    const licenseFiles = await makeLicenseFiles(LICENSE_NAMES);

    await expect(
      packageWithPackagedHost("linux", licenseFiles, spell("NOTICE")),
    ).rejects.toMatchObject({ code: "ERR_INCA_PUBLIC_FILE_RESERVED" });
    expect(await exists(path.join(cwd ?? "", "dist/click-counter"))).toBe(false);
  });

  it("refuses a package whose build output holds a directory named NOTICE", async () => {
    const licenseFiles = await makeLicenseFiles(LICENSE_NAMES);

    await expect(
      packageWithPackagedHost("linux", licenseFiles, "NOTICE/file.txt"),
    ).rejects.toMatchObject({ code: "ERR_INCA_PUBLIC_FILE_RESERVED" });
    expect(await exists(path.join(cwd ?? "", "dist/click-counter"))).toBe(false);
  });

  it("keeps a reserved name in the build output when the host package has no such file", async () => {
    const { appPath } = await packageWithPackagedHost(
      "linux",
      await makeLicenseFiles(["LICENSE-MIT"]),
      "NOTICE",
    );

    expect(await readFile(path.join(appPath, "NOTICE"), "utf8")).toBe("mine");
  });
});
