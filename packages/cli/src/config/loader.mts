// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { access, lstat, readFile, realpath } from "node:fs/promises";
import { createRequire } from "node:module";
import path from "node:path";

import { loadConfig } from "c12";

import { IncaError } from "../error.mts";
import { defaultConfig, defaultIdentifier, defaultProductName } from "./defaults.mts";
import { display, isModuleReference, loadModuleReference } from "./moduleReference.mts";
import type { Bundler, Frontend } from "../types.mts";
import type { ModuleReference } from "./moduleReference.mts";
import type { DevConfig, IncaConfig, WindowConfig } from "./types.mts";

/** The parts of an app's `package.json` this loader reads itself. */
interface AppPackageJson {
  name?: string;
  version?: string;
}

/**
 * What a config load looks at: an `inca.config.*` beside the app, and
 * `package.json`'s deprecated `"inca"` key.
 */
const CONFIG_LOOKUP = {
  name: "inca",
  packageJson: "inca",
  rcFile: false,
  globalRc: false,
  giget: false,
  extend: false,
} as const;

/** The script extensions c12 imports for `inca.config`. */
const CONFIG_EXTENSIONS = [".js", ".ts", ".mjs", ".cjs", ".mts", ".cts"];

/** `entry`/`outDir` only: what `build()` needs, with no `package.json` requirement. */
export interface ResolvedBuildConfig {
  /** Absolute path, if `inca.config.ts` set one. */
  entry?: string;
  /** Absolute path. */
  outDir: string;
  /** Whether `build`/`package` write `bundle.js.map`. */
  sourcemap: boolean;
  /** What `frontend` of `inca.config.ts` stands for. Absent when the config sets none. */
  frontend?: Frontend;
  /** What `bundler` of `inca.config.ts` stands for. Absent when the config sets none. */
  bundler?: Bundler;
}

/** What `dev()` needs: {@link ResolvedBuildConfig} and the `dev.hmr` setting. */
export interface ResolvedDevConfig extends ResolvedBuildConfig {
  /** What only `inca dev` applies. */
  dev: Pick<Required<DevConfig>, "hmr">;
}

/** An app's full config, as `inca package` needs it. */
export interface ResolvedAppConfig extends ResolvedDevConfig {
  productName: string;
  identifier: string;
  /** True when `identifier` was generated rather than set explicitly. */
  identifierIsDefault: boolean;
  version: string;
  /** Absolute path, if the app declared one. */
  icon?: string;
  /** What the app declared about its window, if anything. */
  window?: WindowConfig;
  /** What only `inca dev` applies, with each member resolved. */
  dev: Required<DevConfig>;
  /** package.json's `"inca"` key is deprecated; callers warn when this is true. */
  usedPackageJsonKey: boolean;
}

/**
 * What a built app carries for its host to read: the name the platform
 * shows it under, the id it is known by, and its window. Each field is
 * absent unless the app's config sets it.
 */
export interface RuntimeConfig {
  name?: string;
  identifier?: string;
  window?: WindowConfig;
  /** What only `inca dev` writes. */
  dev?: Pick<DevConfig, "stackPaths">;
  /** The app's root, relative to the directory of the `inca.json` it is written to. */
  root?: string;
}

/** Characters no directory name may hold, on any platform this runs on. */
const RESERVED_IN_A_NAME = /[/\\:*?"<>|\0]/;

/** Whether `name` is usable as a directory name. */
function namesADirectory(name: string): boolean {
  return (
    name === name.trim() &&
    name !== "" &&
    name !== "." &&
    name !== ".." &&
    !RESERVED_IN_A_NAME.test(name)
  );
}

/**
 * @param productName - a resolved display name
 * @throws if it can't name the directory a packaged app becomes
 */
function assertUsableProductName(productName: unknown): asserts productName is string {
  if (typeof productName === "string" && namesADirectory(productName)) return;
  throw new IncaError(
    "ERR_INCA_PRODUCT_NAME_INVALID",
    `${JSON.stringify(productName)} can't name a directory. set a "productName" in ` +
      `inca.config.ts with no leading or trailing space, and none of \`/\\:*?"<>|\``,
  );
}

/** Whether the platform's default filesystem ignores case. */
const CASE_INSENSITIVE = process.platform === "darwin" || process.platform === "win32";

/** Whether `target` is `dir` itself or lies under it. */
function isWithin(dir: string, target: string): boolean {
  const fold = (p: string) => (CASE_INSENSITIVE ? p.toLowerCase() : p);
  const rel = path.relative(fold(dir), fold(target));
  return rel === "" || (rel !== ".." && !rel.startsWith(`..${path.sep}`) && !path.isAbsolute(rel));
}

/**
 * Resolves symlinks through the nearest part of a path that exists. The rest
 * may not exist yet and is appended as written.
 *
 * @param target - an absolute or relative path
 * @returns an absolute path with every existing symlink followed
 * @throws if a symlink on the way is dangling or loops
 */
async function realpathThroughAncestor(target: string): Promise<string> {
  const full = path.resolve(target);
  let existing = full;
  const missing = (error: NodeJS.ErrnoException): boolean => {
    if (error.code === "ENOENT") return true;
    throw error;
  };
  for (
    let parent;
    (await lstat(existing).then(() => false, missing)) &&
    (parent = path.dirname(existing)) !== existing;
  ) {
    existing = parent;
  }
  return path.join(await realpath(existing), path.relative(existing, full));
}

/**
 * Refuses an `outDir` that would hold the app's own sources. `inca build` and
 * `inca package` delete whatever a build didn't write under `outDir`. Symlinks
 * are followed on both sides of the comparison.
 *
 * @param cwd - the app's root directory
 * @param outDir - the `outDir`, absolute or relative to `cwd`
 * @param entry - the resolved entry, if any
 * @throws if it is, or contains, the app's root, `src/`, `node_modules/`, or
 * the entry, or if a symlink on the way can't be resolved
 */
export async function assertOutDir(cwd: string, outDir: string, entry?: string): Promise<void> {
  const resolved = path.resolve(cwd, outDir);
  let held: boolean;
  try {
    const real = await realpathThroughAncestor(resolved);
    const owned = [
      cwd,
      path.join(cwd, "src"),
      path.join(cwd, "node_modules"),
      ...(entry ? [entry] : []),
    ];
    held = (await Promise.all(owned.map(realpathThroughAncestor))).some((p) => isWithin(real, p));
  } catch {
    held = true;
  }
  if (held) {
    throw new IncaError(
      "ERR_INCA_OUT_DIR_INVALID",
      `"outDir" resolves to ${resolved}, which holds the app's own files. ` +
        `set it to a directory the build can own, such as "dist"`,
    );
  }
}

/**
 * Resolves `outDir` against the app's root, defaulting to `"dist"`.
 *
 * @param cwd - the app's root directory
 * @param outDir - the configured value, if any
 * @param entry - the resolved `entry`, if the config set one
 * @returns an absolute path
 * @throws if it is, or contains, the app's root, `src/`, `node_modules/`, or
 * the entry
 */
async function resolveOutDir(
  cwd: string,
  outDir: string | undefined,
  entry: string | undefined,
): Promise<string> {
  const resolved = path.resolve(cwd, outDir ?? defaultConfig.outDir);
  await assertOutDir(cwd, resolved, entry);
  return resolved;
}

/**
 * @param raw - the contents of a `package.json`
 * @param pkgPath - its path, named in the error
 * @throws if `raw` holds malformed JSON
 */
function parsePackageJson(raw: string, pkgPath: string): AppPackageJson {
  try {
    return JSON.parse(raw) as AppPackageJson;
  } catch (error) {
    throw new IncaError(
      "ERR_INCA_PACKAGE_JSON_INVALID",
      `${pkgPath} holds malformed JSON: ${(error as Error).message}`,
      pkgPath,
    );
  }
}

/** The sentence c12 appends to the error of a config file that fails to import. */
// Matches the text of c12 4.0.0-rc.2.
const JITI_HINT = /\s+Hint install `jiti` for compatibility\.$/;

/**
 * @param error - what `loadConfig` threw
 * @returns a copy of an `Error` whose message ends with the `jiti` hint, without it and with the
 * same `cause`; any other value unchanged
 */
function withoutJitiHint(error: unknown): unknown {
  if (!(error instanceof Error) || !JITI_HINT.test(error.message)) return error;
  return new Error(error.message.replace(JITI_HINT, ""), { cause: error.cause });
}

/**
 * Refuses a `dev` that is not an object and a `dev.hmr` that is not a boolean.
 *
 * @param config - the merged config
 * @param config.dev - its `dev` setting
 * @throws `ERR_INCA_CONFIG_INVALID` for either
 */
function assertDev({ dev }: IncaConfig): void {
  if (dev === undefined) return;
  const invalid = (setting: string, value: unknown, must: string): IncaError =>
    new IncaError(
      "ERR_INCA_CONFIG_INVALID",
      `${setting} in inca.config.ts is ${display(value)}. it must be ${must}`,
    );
  if (typeof dev !== "object" || Array.isArray(dev)) {
    throw invalid("dev", dev, "an object");
  }
  if (dev.hmr !== undefined && typeof dev.hmr !== "boolean") {
    throw invalid("dev.hmr", dev.hmr, "true or false");
  }
}

/**
 * The value that a `frontend` or `bundler` setting stands for.
 *
 * @param key - the name of the setting
 * @param value - what the config holds
 * @param cwd - the app's root directory
 * @returns the object itself, what a module reference makes, or `undefined` when the config sets
 * nothing
 * @throws `ERR_INCA_CONFIG_INVALID` for any other value, or when a module reference fails
 */
async function stackMember<T extends object>(
  key: string,
  value: T | ModuleReference | undefined,
  cwd: string,
): Promise<T | undefined> {
  if (value === undefined) return undefined;
  if (typeof value === "object" && !Array.isArray(value)) return value as T;
  if (isModuleReference(value)) return loadModuleReference<T>(value, cwd);
  throw new IncaError(
    "ERR_INCA_CONFIG_INVALID",
    `${key} in inca.config.ts is ${display(value)}. it must be an object or a module name`,
  );
}

/**
 * The `frontend` and `bundler` settings of `config`, resolved.
 *
 * @param config - the merged config
 * @param cwd - the app's root directory
 * @returns each setting that the config holds
 * @throws `ERR_INCA_CONFIG_INVALID` when a setting is invalid
 */
async function stackOf(
  config: IncaConfig,
  cwd: string,
): Promise<Pick<ResolvedBuildConfig, "frontend" | "bundler">> {
  return {
    frontend: await stackMember<Frontend>("frontend", config.frontend, cwd),
    bundler: await stackMember<Bundler>("bundler", config.bundler, cwd),
  };
}

/**
 * Applies the overrides of a command to a resolved config.
 *
 * @param resolved - the config that {@link resolveBuildConfig} or {@link resolveAppConfig} returned
 * @param overrides - the `frontend` and `bundler` the command was given
 * @returns the frontend and the bundler the command uses
 * @throws `ERR_INCA_CONFIG_INVALID` when either is still missing, `frontend` first
 */
export function requireStack(
  resolved: Pick<ResolvedBuildConfig, "frontend" | "bundler">,
  overrides: Pick<ResolvedBuildConfig, "frontend" | "bundler">,
): { frontend: Frontend; bundler: Bundler } {
  const frontend = overrides.frontend ?? resolved.frontend;
  if (frontend === undefined) {
    throw new IncaError(
      "ERR_INCA_CONFIG_INVALID",
      `"frontend" is missing in inca.config.ts. set the frontend of the app`,
    );
  }
  const bundler = overrides.bundler ?? resolved.bundler;
  if (bundler === undefined) {
    throw new IncaError(
      "ERR_INCA_CONFIG_INVALID",
      `"bundler" is missing in inca.config.ts. set the bundler of the app`,
    );
  }
  return { frontend, bundler };
}

/** One evaluation of an app's config, which several resolvers can share. */
export interface LoadedConfig {
  /** The merged config, before any default is applied. */
  config: IncaConfig;
  /** True when `package.json`'s `"inca"` key supplied anything. */
  usedPackageJsonKey: boolean;
  /** Resolves `frontend` and `bundler` on the first call and returns the same promise after it. */
  stack: () => Promise<Pick<ResolvedBuildConfig, "frontend" | "bundler">>;
}

/**
 * Evaluates the config of an app.
 *
 * @param cwd - the app's root directory
 * @returns the loaded config
 * @throws `ERR_INCA_CONFIG_INVALID` if `dev` is not an object or `dev.hmr` is not a boolean
 */
export async function loadIncaConfig(cwd: string): Promise<LoadedConfig> {
  // Bun ignores the query c12 adds to re-import a changed config.
  const moduleCache = createRequire(import.meta.url).cache;
  // Bun lists no key of the cache, so each name is deleted directly.
  for (const ext of CONFIG_EXTENSIONS) delete moduleCache[path.join(cwd, "inca.config" + ext)];
  let loaded;
  try {
    loaded = await loadConfig<IncaConfig>({ cwd, ...CONFIG_LOOKUP });
  } catch (error) {
    throw withoutJitiHint(error);
  }
  const { config, layers } = loaded;
  // c12 joins the arrays of the layers, and a module reference is one value of the highest layer.
  const ofHighestLayer = <K extends "frontend" | "bundler">(key: K): void => {
    // A null counts as absent, as it does in c12's own merge.
    const layer = layers?.find((candidate) => (candidate.config?.[key] ?? undefined) !== undefined);
    if (layer) config[key] = layer.config?.[key] as IncaConfig[K];
  };
  ofHighestLayer("frontend");
  ofHighestLayer("bundler");
  assertDev(config);
  const pkgJsonLayer = layers?.find((layer) => layer.configFile === "package.json");
  let stack: ReturnType<LoadedConfig["stack"]> | undefined;
  return {
    config,
    usedPackageJsonKey: Object.keys(pkgJsonLayer?.config ?? {}).length > 0,
    stack: () => (stack ??= stackOf(config, cwd)),
  };
}

/**
 * Loads just `entry`, `outDir`, `sourcemap`, `frontend`, `bundler` and `dev.hmr` from
 * the app's config, with derived defaults. Needs no `package.json`.
 *
 * @param cwd - the app's root directory
 * @param loaded - the config of `cwd`, loaded here when absent
 * @returns those settings, with the paths resolved to absolute paths
 * @throws `ERR_INCA_CONFIG_INVALID` if `dev` is not an object, `dev.hmr` is not a boolean, or
 * `frontend` or `bundler` is invalid
 */
export async function resolveBuildConfig(
  cwd: string,
  loaded?: LoadedConfig,
): Promise<ResolvedDevConfig> {
  const { config, stack } = loaded ?? (await loadIncaConfig(cwd));

  const entry = config.entry ? path.resolve(cwd, config.entry) : undefined;
  return {
    entry,
    outDir: await resolveOutDir(cwd, config.outDir, entry),
    sourcemap: config.sourcemap ?? defaultConfig.sourcemap,
    ...(await stack()),
    dev: { hmr: hmrOf(config) },
  };
}

/** The `dev.hmr` setting of `config`, resolved. */
function hmrOf(config: IncaConfig): Required<DevConfig>["hmr"] {
  return config.dev?.hmr ?? defaultConfig.dev.hmr;
}

/** The `dev.stackPaths` setting of `config`, resolved. */
function stackPathsOf(config: IncaConfig): Required<DevConfig>["stackPaths"] {
  return config.dev?.stackPaths ?? defaultConfig.dev.stackPaths;
}

/**
 * Loads an app's full config for `inca package`: `inca.config.ts` over
 * `package.json`'s `"inca"` key over derived defaults.
 *
 * @param cwd - the app's root directory
 * @param loaded - the config of `cwd`, loaded here when absent
 * @returns the resolved config
 * @throws if `package.json` is missing, holds malformed JSON, has neither a `name` nor a
 * `productName`, an `icon` doesn't resolve to a real file, or `outDir`
 * would hold the app's own files
 */
export async function resolveAppConfig(
  cwd: string,
  loaded?: LoadedConfig,
): Promise<ResolvedAppConfig> {
  const pkgPath = path.join(cwd, "package.json");
  let raw: string;
  try {
    raw = await readFile(pkgPath, "utf8");
  } catch {
    throw new IncaError("ERR_INCA_PACKAGE_JSON_NOT_FOUND", `no package.json found at ${pkgPath}`);
  }
  const pkg = parsePackageJson(raw, pkgPath);

  const { config, usedPackageJsonKey, stack } = loaded ?? (await loadIncaConfig(cwd));

  const productName = config.productName ?? defaultProductName(pkg.name);
  if (!productName) {
    throw new IncaError(
      "ERR_INCA_PRODUCT_NAME_MISSING",
      `${pkgPath} needs a "name", or "productName" in inca.config.ts`,
    );
  }
  assertUsableProductName(productName);

  const version = config.version ?? pkg.version ?? defaultConfig.version;
  const identifier = config.identifier ?? defaultIdentifier(productName);

  let icon: string | undefined;
  if (config.icon) {
    icon = path.resolve(cwd, config.icon);
    const found = await access(icon).then(
      () => true,
      () => false,
    );
    if (!found) {
      throw new IncaError(
        "ERR_INCA_ICON_NOT_FOUND",
        `"icon" points to ${icon}, which doesn't exist`,
        icon,
      );
    }
  }

  const entry = config.entry ? path.resolve(cwd, config.entry) : undefined;
  const outDir = await resolveOutDir(cwd, config.outDir, entry);

  return {
    productName,
    identifier,
    identifierIsDefault: config.identifier === undefined,
    version,
    icon,
    window: config.window,
    dev: { stackPaths: stackPathsOf(config), hmr: hmrOf(config) },
    entry,
    outDir,
    sourcemap: config.sourcemap ?? defaultConfig.sourcemap,
    ...(await stack()),
    usedPackageJsonKey,
  };
}

/**
 * Narrows a full config down to what a build carries for the host.
 *
 * @param config - a config {@link resolveAppConfig} returned
 * @param options - the options
 * @param options.dev - adds the members only `inca dev` writes
 * @returns its name, id and window, and its `dev` members when `options.dev` is true
 */
export function runtimeConfigOf(
  config: ResolvedAppConfig,
  { dev = false }: { dev?: boolean } = {},
): RuntimeConfig {
  return {
    name: config.productName,
    identifier: config.identifier,
    window: config.window,
    ...(dev && { dev: { stackPaths: config.dev.stackPaths } }),
  };
}

/**
 * Loads {@link RuntimeConfig} for an app that may name itself nowhere.
 * An app with no `package.json`, or none that gives it a name, still gets
 * whatever window settings it declared.
 *
 * @param cwd - the app's root directory
 * @param options - the options
 * @param options.dev - adds the members only `inca dev` writes
 * @param options.loaded - the config of `cwd`, loaded here when absent
 * @returns the config, empty when the app declares none of it
 * @throws if `package.json` exists and holds malformed JSON
 */
export async function resolveRuntimeConfig(
  cwd: string,
  { dev = false, loaded }: { dev?: boolean; loaded?: LoadedConfig } = {},
): Promise<RuntimeConfig> {
  const { config } = loaded ?? (await loadIncaConfig(cwd));

  const pkgPath = path.join(cwd, "package.json");
  // An app without a readable package.json names itself only through
  // inca.config.ts, if at all.
  const raw = await readFile(pkgPath, "utf8").catch(() => undefined);
  const pkg: AppPackageJson = raw === undefined ? {} : parsePackageJson(raw, pkgPath);

  const name = config.productName ?? defaultProductName(pkg.name);
  if (name) assertUsableProductName(name);
  const identifier = config.identifier ?? (name ? defaultIdentifier(name) : undefined);
  return {
    name,
    identifier,
    window: config.window,
    ...(dev && { dev: { stackPaths: stackPathsOf(config) } }),
  };
}
