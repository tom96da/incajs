// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

import dedent from "ts-dedent";
import { DevEnvironment, buildErrorMessage, createServer } from "vite";
import type {
  CustomPayload,
  HotChannel,
  HotChannelClient,
  HotPayload,
  Plugin,
  ViteDevServer,
  Rolldown,
} from "vite";

import { CONFIG_FILE_NAME } from "./emitConfig.mts";
import { integrationPlugins } from "./integration.mts";
import { streamLogger } from "./logger.mts";
import type { AdapterCore, BuildFailure, HmrChannel, HmrOptions } from "../adapterCore.mts";
import type { ViteIntegration } from "./integration.mts";

/**
 * A failed update's detail: the same fields a Rollup/Vite plugin
 * error carries beyond `message`/`stack`, when it has them.
 */
interface UpdateError {
  message: string;
  stack?: string | null;
  plugin?: string | null;
  id?: string | null;
  frame?: string | null;
  loc?: { line: number; column: number } | null;
}

/**
 * Reduces a failed update to a {@link BuildFailure}, with the message and
 * `code` a failed rebuild reports. Plugin, file and frame detail from Vite's
 * `buildErrorMessage` follows the stack.
 */
export function faultOfUpdate(core: AdapterCore, error: UpdateError): BuildFailure {
  const detail = buildErrorMessage(error as unknown as Rolldown.RollupError, [], false);
  const stack = [error.stack, detail].filter((line) => line).join("\n");
  return { ...core.bundlerFault(error.message), stack: stack || null };
}

/** The directory a session's synthesized entry and config are written to. */
function hmrDirOf(cwd: string): string {
  return path.join(cwd, "node_modules/.inca/hmr");
}

/**
 * `dist/vite-runtime.js`, resolved relative to this package's own root. This
 * is correct whether this file is running from `src/` (tests, the workspace)
 * or a built `dist/`.
 */
function resolveHmrRuntimePath(): string {
  let dir = path.dirname(fileURLToPath(import.meta.url));
  while (!existsSync(path.join(dir, "package.json"))) {
    const parent = path.dirname(dir);
    if (parent === dir) throw new Error("could not locate @incajs/cli's own package.json");
    dir = parent;
  }
  return path.join(dir, "dist/vite-runtime.js");
}

/** A relative ES module specifier from `fromDir` to `target`, forward-slashed. */
function importSpecifierTo(fromDir: string, target: string): string {
  const rel = path.relative(fromDir, target).split(path.sep).join("/");
  return rel.startsWith(".") ? rel : `./${rel}`;
}

/** A `define` key that names a global; a dotted key such as `process.env.NODE_ENV` does not. */
const identifierRE = /^[A-Za-z_$][\w$]*$/;

/**
 * The `define` entries set on `globalThis` in the development window, as values: those whose
 * key is a plain identifier and whose code is a JSON literal. A string value is code, and any
 * other value is read as its JSON form.
 * @param define - the development server's resolved `define`
 * @returns the values by key
 */
export function globalsOfDefine(
  define: Record<string, unknown> | undefined,
): Record<string, unknown> {
  const globals: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(define ?? {})) {
    if (!identifierRE.test(key)) continue;
    try {
      globals[key] = JSON.parse(typeof value === "string" ? value : JSON.stringify(value));
    } catch {
      // Code that is no JSON literal has no value before the app runs.
    }
  }
  return globals;
}

/**
 * The id the synthesized entry passes to `start`, and the module graph holds the entry under.
 *
 * @param entry - the entry path
 * @returns the path with `/` separators
 */
function entryIdOf(entry: string): string {
  return entry.split(path.sep).join("/");
}

/**
 * Writes the entry the host evaluates for an HMR session. The entry awaits
 * the bundled module runner's import of the app, so the host opens the
 * development window once the app has mounted. `start` sets `globals` on
 * `globalThis` before the app loads.
 * @param cwd - the directory whose `node_modules/.inca/hmr` holds the entry
 * @param entry - the app's entry file
 * @param globals - the values the entry passes to `start`
 * @param runtimePath - the built `vite-runtime.js`, by default the package's own
 * @returns the path of the written entry
 */
export async function writeHmrEntry(
  cwd: string,
  entry: string,
  globals: Record<string, unknown>,
  runtimePath?: string,
): Promise<string> {
  const dir = hmrDirOf(cwd);

  const entryPath = path.join(dir, "entry.js");
  const runtimeImport = importSpecifierTo(dir, runtimePath ?? resolveHmrRuntimePath());
  const entryId = entryIdOf(entry);
  await writeFile(
    entryPath,
    dedent`
      import { start } from ${JSON.stringify(runtimeImport)};
      await start(${JSON.stringify(entryId)}, ${JSON.stringify(globals)});
    `,
  );
  return entryPath;
}

/**
 * Pulls a failed update's detail out of the two shapes it reaches this
 * channel in: a direct `type: "error"` push, or a `fetchModule` RPC's own
 * error response (the shape `vite:invoke`'s response wraps it in).
 */
function updateErrorOf(payload: HotPayload): UpdateError | undefined {
  if (payload.type === "error") return payload.err;
  if (payload.type === "custom" && payload.event === "vite:invoke") {
    return (payload.data as { data?: { error?: UpdateError } })?.data?.error;
  }
  return undefined;
}

/**
 * Whether `payload` is a successful `fetchModule` `vite:invoke` response.
 * It is the module runner's own RPC for pulling an updated module's compiled
 * code, and the actual verdict on an HMR update. An `update` payload only
 * announces that a fetch is coming; its own failure is caught separately
 * by {@link updateErrorOf} on this same response.
 */
function isFetchModuleSuccess(payload: HotPayload): boolean {
  if (payload.type !== "custom" || payload.event !== "vite:invoke") return false;
  const invoke = payload.data as { name?: string; data?: { error?: unknown } };
  return invoke.name === "fetchModule" && !invoke.data?.error;
}

/**
 * A minimal server-side {@link HotChannel}. `send` relays to `notify`.
 * A `full-reload` payload calls `reload` instead: that needs a fresh
 * `Engine`/`Host`, which only the host's `reload` RPC gives it.
 * A failed update also calls `onError`; a successful one calls `onUpdate`
 * with how long it took since `changed` last saw a file, when there was
 * one waiting. It is gated on the module runner's own `fetchModule` response,
 * so a broken edit never reports success ahead of its own failure. Either
 * way the payload is still relayed to the app afterward, since its own
 * pending call may be waiting on it. `dispatch` feeds a payload the app
 * sent back into `DevEnvironment`'s own `fetchModule`/HMR machinery.
 */
function createIncaHotChannel(
  notify: (payload: unknown) => void,
  reload: (changed?: { file: string; at: number }) => void,
  onError: (error: UpdateError) => void,
  onUpdate: (info: { file: string; took: number }) => void,
  changed: { current: { file: string; at: number } | undefined },
): { channel: HotChannel; dispatch: (payload: unknown) => void } {
  const listeners = new Map<string, Set<(data: unknown, client: HotChannelClient) => void>>();
  const client: HotChannelClient = { send: outbound };

  function outbound(payload: HotPayload): void {
    if (payload.type === "full-reload") {
      // The fetch of the restarted app must not report this edit as an update.
      const edit = changed.current;
      changed.current = undefined;
      reload(edit);
      return;
    }
    const error = updateErrorOf(payload);
    if (error) {
      onError(error);
      changed.current = undefined;
    } else if (isFetchModuleSuccess(payload) && changed.current) {
      onUpdate({ file: changed.current.file, took: Date.now() - changed.current.at });
      changed.current = undefined;
    }
    notify(payload);
  }

  const channel: HotChannel = {
    send: outbound,
    on(event: string, listener: (data: unknown, client: HotChannelClient) => void) {
      let forEvent = listeners.get(event);
      if (!forEvent) listeners.set(event, (forEvent = new Set()));
      forEvent.add(listener);
    },
    off(event, listener) {
      listeners.get(event)?.delete(listener as (data: unknown, client: HotChannelClient) => void);
    },
  };

  return {
    channel,
    dispatch(payload) {
      const custom = payload as Partial<CustomPayload>;
      if (custom?.type !== "custom" || typeof custom.event !== "string") return;
      for (const listener of listeners.get(custom.event) ?? []) listener(custom.data, client);
    },
  };
}

/**
 * Stubs out `/@vite/client` (the browser HMR client import analysis
 * injects wherever `import.meta.hot` appears). The module runner's own
 * `hot` getter creates the real context instead. The module also re-exports the style helpers
 * that the development output of a stylesheet imports from it.
 *
 * Vite's built-in `resolve.alias` entry for `/@vite/client` runs before any
 * plugin's own `resolveId`, rewriting it to an `/@fs/…/dist/client/client.mjs`
 * absolute id first. So this has to match the resolved path, not the raw
 * specifier, or the real client (which opens a WebSocket) loads instead.
 */
function shimViteClient(styleModule: string): Plugin {
  const shimId = "\0inca:vite-client-shim";
  return {
    name: "inca:shim-vite-client",
    enforce: "pre",
    resolveId(id) {
      return id === "/@vite/client" || id.endsWith("/dist/client/client.mjs") ? shimId : null;
    },
    load(id) {
      return id === shimId
        ? dedent`
            export function createHotContext() { return undefined; }
            export { updateStyle, removeStyle } from ${JSON.stringify(styleModule)};
          `
        : null;
    },
  };
}

/** The content hash of `file`, or `undefined` when it can't be read as a file. */
async function contentHashOf(file: string): Promise<string | undefined> {
  try {
    return createHash("sha1")
      .update(await readFile(file))
      .digest("hex");
  } catch {
    return undefined;
  }
}

/** The files whose every event passes: a changed dependency retries a failed start. */
const dependencyFiles = new Set([
  "package.json",
  "pnpm-lock.yaml",
  "package-lock.json",
  "yarn.lock",
  "bun.lock",
  "bun.lockb",
]);

/**
 * Drops the update event of a file whose content equals what the server last loaded or handled,
 * and of a file for which no plugin chose a module to update. The watcher also reports a rewrite
 * of identical content, a touch and, on macOS, writes that finished before it started. The
 * events of the dependency files pass unchanged.
 *
 * Forwards every other changed file as the `file-changed` event that the HMR support of a
 * frontend plugin expects over the server-wide WebSocket client, which this custom environment
 * doesn't have. Also records when this happened, for `createIncaHotChannel`'s own `onUpdate`
 * timing.
 *
 * Two plugins share the state. The first runs before every other `hotUpdate`, so the baseline
 * moves even when a plugin's update throws, and each event keeps its own verdict while events
 * of one file overlap. The second runs last, so that emptying the modules cancels the update the
 * other plugins prepared.
 */
function fileChangedPlugins(changed: {
  current: { file: string; at: number } | undefined;
}): Plugin[] {
  // One hash per file the server has loaded or seen change.
  const hashes = new Map<string, string>();
  // What each event did to its file's hash. The event's options object is the key.
  const verdicts = new WeakMap<object, "same" | "changed" | "unseen">();
  // One pass per event: a second environment would find the verdict consumed and pass it.
  const client = (environment: { name: string }) => environment.name === "client";
  return [
    {
      name: "inca:file-baseline",
      enforce: "pre",
      applyToEnvironment: client,
      load: {
        order: "pre",
        async handler(id) {
          const file = id.split("?")[0]!;
          if (!path.isAbsolute(file) || file.includes("/node_modules/") || hashes.has(file)) {
            return null;
          }
          const hash = await contentHashOf(file);
          if (hash && !hashes.has(file)) hashes.set(file, hash);
          return null;
        },
      },
      async hotUpdate(options) {
        const hash = options.type === "delete" ? undefined : await contentHashOf(options.file);
        const previous = hashes.get(options.file);
        if (hash) hashes.set(options.file, hash);
        else hashes.delete(options.file);
        if (!hash || dependencyFiles.has(path.basename(options.file))) return;
        // A replayed write can arrive as a creation before the watcher knows the file.
        if (hash === previous) verdicts.set(options, "same");
        else if (options.type === "update") verdicts.set(options, previous ? "changed" : "unseen");
      },
    },
    {
      name: "inca:file-changed",
      enforce: "post",
      applyToEnvironment: client,
      hotUpdate: {
        order: "post",
        handler(options) {
          const verdict = verdicts.get(options);
          if (verdict === "same" || (verdict === "unseen" && !options.modules.length)) return [];

          changed.current = { file: options.file, at: Date.now() };
          this.environment.hot.send({
            type: "custom",
            event: "file-changed",
            data: { file: options.file },
          } satisfies CustomPayload);
        },
      },
    },
  ];
}

/**
 * Starts a Vite dev server driving the app over its dev channel instead of
 * a browser: a `"client"` environment with a custom {@link HotChannel}
 * standing in for the WebSocket server `server.ws: false` disables. Resolves once the
 * entry has been transformed, so the module graph holds it when the host asks.
 */
export async function hmr(
  core: AdapterCore,
  integration: ViteIntegration,
  {
    entry,
    root = path.dirname(entry),
    envDir,
    publicDir,
    cwd,
    runtimeConfig,
    runtimePath,
    stdout = process.stdout,
    stderr = process.stderr,
    quiet = false,
    notify,
    reload,
    onError,
    onUpdate = () => {},
  }: HmrOptions,
): Promise<HmrChannel> {
  await mkdir(hmrDirOf(cwd), { recursive: true });

  const config = core.withAppRoot(runtimeConfig, cwd, hmrDirOf(cwd));
  await writeFile(
    path.join(hmrDirOf(cwd), CONFIG_FILE_NAME),
    `${JSON.stringify(config, undefined, 2)}\n`,
  );

  const changed: { current: { file: string; at: number } | undefined } = { current: undefined };
  const { channel, dispatch } = createIncaHotChannel(
    notify,
    reload,
    (error) => onError(faultOfUpdate(core, error)),
    onUpdate,
    changed,
  );

  const server: ViteDevServer = await createServer({
    configFile: false,
    root,
    envDir,
    publicDir,
    mode: "development",
    clearScreen: false,
    logLevel: quiet ? "silent" : "info",
    customLogger: streamLogger(stdout, stderr, quiet),
    define: { "process.env.NODE_ENV": JSON.stringify("development") },
    server: {
      middlewareMode: true,
      ws: false,
      // Coalesces saves that land within the watcher's 50 ms per-file throttle into one change event.
      watch: { awaitWriteFinish: { stabilityThreshold: 20, pollInterval: 10 } },
    },
    optimizeDeps: { noDiscovery: true },
    environments: {
      client: {
        consumer: "client",
        dev: {
          moduleRunnerTransform: true,
          createEnvironment: (name, config) =>
            new DevEnvironment(name, config, { hot: true, transport: channel }),
        },
      },
    },
    plugins: [
      ...integrationPlugins(core, integration, root),
      shimViteClient(integration.styleModule),
      ...fileChangedPlugins(changed),
    ],
  });
  // A retry of a failed start reads every file from disk, also one whose save the watcher missed.
  server.environments.client.hot.on("inca:retry", () =>
    server.environments.client.moduleGraph.invalidateAll(),
  );

  let entryFile: string;
  try {
    entryFile = await writeHmrEntry(
      cwd,
      entry,
      globalsOfDefine(server.environments.client.config.define),
      runtimePath,
    );
  } catch (error) {
    await server.close();
    throw error;
  }

  try {
    await server.environments.client.transformRequest(entryIdOf(entry));
  } catch {
    // The host's own fetch of the entry reports the failure.
  }

  return {
    entryFile,
    dispatch,
    close: () => server.close(),
  };
}
