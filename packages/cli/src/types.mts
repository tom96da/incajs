// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

/** What the CLI needs to know of a frontend. */
export interface Frontend {
  /** The packages the app provides for the frontend. A build fails when one can't be resolved. */
  readonly peers: readonly string[];
  /** The file name in `src/` that is a whole app, such as `App.vue`. */
  readonly appFile: string;
  /**
   * The source of the synthesized entry for the app file.
   * @param appImport - the JSON-quoted import specifier of the app file, with `/` separators
   * @returns the file text, without a trailing newline
   */
  entryCode(appImport: string): string;
  /** The free names every module binds to an export, such as `{ document: ["incajs", "document"] }`. */
  readonly inject: Readonly<Record<string, readonly [module: string, exportName: string]>>;
  /** The module that exports `updateStyle(id, css)` and `removeStyle(id)`. */
  readonly styleModule: string;
}

/** A running build watch. {@link Bundler.watch} resolves to this value. */
export interface Watcher {
  /** Stops watching and releases the underlying build process. */
  close(): Promise<void>;
}

/** Options for {@link Bundler.build}. */
export interface BuildOptions {
  /** The app's own entry point. It may import the files of the frontend. */
  entry: string;
  /** The frontend the app is written in. */
  frontend: Frontend;
  /** The app's root directory for Vite. `envDir` and `publicDir` default to locations under it. Defaults to the entry's directory. */
  root?: string;
  /** The directory Vite reads `.env*` files from. Defaults to `root`. */
  envDir?: string;
  /** The directory of static files Vite serves and copies. Defaults to `public` under `root`. */
  publicDir?: string;
  /** Where the build's output is written. */
  outDir: string;
  /** Writes `bundle.js.map` beside the bundle. Defaults to `false`. */
  sourcemap?: boolean;
  /**
   * Values the built app carries for the host to read. Any JSON-serializable object.
   */
  runtimeConfig?: unknown;
  /** Where the bundler's own output goes. Defaults to `process.stdout`. */
  stdout?: NodeJS.WritableStream;
  /** Where the bundler's warnings and errors go. Defaults to `process.stderr`. */
  stderr?: NodeJS.WritableStream;
  /**
   * Drops the bundler's progress output and size report, leaving the
   * per-build summary. Set it when the build has to stay silent: part of
   * that output goes to the process's own stdout, not to `stdout` above.
   */
  quiet?: boolean;
}

/** Options for {@link Bundler.watch}. */
export interface BundlerOptions extends BuildOptions {
  /** `"development"` keeps a framework's own warnings; `"production"` strips them. */
  mode: "development" | "production";
  /** Called after each successful (re)build, with what it wrote. */
  onBuild: (output: BuildOutput) => void;
  /** Called instead of `onBuild` when a (re)build fails. */
  onError: (error: BuildFailure) => void;
}

/** A failed build or HMR update, in the one shape every bundler adapter reports. */
export interface BuildFailure {
  message: string;
  /** The stack, plus any further detail worth printing under it. */
  stack: string | null;
  /** An `ERR_INCA_*` identifier, when the failure has one to look up. */
  code?: string | null;
}

/**
 * What a build wrote. It is the result of {@link Bundler.build} and of every
 * {@link BundlerOptions.onBuild} call.
 */
export interface BuildOutput {
  /** Directory holding every file this build emitted. */
  outDir: string;
  /** Absolute path to the entry module the host evaluates. */
  entryFile: string;
  /**
   * Every file this build emitted, including the files copied from `public/`, relative to `outDir`.
   * It may include chunks and assets besides the entry itself.
   */
  files: readonly string[];
  /** The change that triggered this rebuild. Absent from a one-shot build and a watch's first build. */
  changed?: { file: string; at: number };
}

/** Options for {@link Bundler.hmr}. */
export interface HmrOptions {
  /** The app's own entry point. It may import the files of the frontend. */
  entry: string;
  /** The frontend the app is written in. */
  frontend: Frontend;
  /** The directory the app's module urls are relative to. Defaults to the entry's directory. */
  root?: string;
  /** The directory Vite reads `.env*` files from. Defaults to `root`. */
  envDir?: string;
  /** The directory of static files Vite serves. Defaults to `public` under `root`. */
  publicDir?: string;
  /** The app's root directory, where its dev-only scratch files are written. */
  cwd: string;
  /**
   * Values the built app carries for the host to read. Any JSON-serializable object.
   */
  runtimeConfig?: unknown;
  /** Overrides where the synthesized entry imports `vite-runtime.js` from. Test-only. */
  runtimePath?: string;
  /** Where the bundler's own output goes. Defaults to `process.stdout`. */
  stdout?: NodeJS.WritableStream;
  /** Where the bundler's warnings and errors go. Defaults to `process.stderr`. */
  stderr?: NodeJS.WritableStream;
  /** Drops per-update/reload logging; warnings and errors still surface. */
  quiet?: boolean;
  /** Delivers a bundler payload to the running app over the dev channel. */
  notify: (payload: unknown) => void;
  /**
   * Called in place of forwarding a whole-app reload payload to the app, with
   * the edit that caused it when one was waiting.
   */
  reload: (changed?: { file: string; at: number }) => void;
  /**
   * Called when a module fails to compile, either in an update the app fetched or before the
   * session is ready.
   */
  onError: (error: BuildFailure) => void;
  /** Called after a successful update, with the file that changed and how long it took. */
  onUpdate?: (info: { file: string; took: number }) => void;
  /** Aborts when the command is quit. The adapter then ends its start-up work early. */
  signal?: AbortSignal;
}

/** A running HMR session. {@link Bundler.hmr} resolves to this value. */
export interface HmrChannel extends Watcher {
  /** The synthesized entry the host evaluates for this session. */
  entryFile: string;
  /** Feeds a payload the running app sent back into the bundler's dev server. */
  dispatch: (payload: unknown) => void;
}

/**
 * The contract a bundler adapter satisfies. Supporting another bundler
 * means adding a sibling adapter module and injecting its `Bundler` here.
 */
export interface Bundler {
  watch(options: BundlerOptions): Promise<Watcher>;
  /** One-shot production build, used by `inca build`. Rejects on failure. */
  build(options: BuildOptions): Promise<BuildOutput>;
  /**
   * Module-granular dev updates, used by `inca dev` unless `dev.hmr` is false.
   * Optional: omit it when the adapter has no HMR support.
   * Resolves once the entry and the local modules it imports have been transformed or have
   * failed.
   */
  hmr?(options: HmrOptions): Promise<HmrChannel>;
}
