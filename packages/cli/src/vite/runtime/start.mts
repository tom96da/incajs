// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { ModuleRunner } from "vite/module-runner";

import { createIncaDevTransport } from "./createIncaDevTransport.mts";
import { createIncaEvaluator } from "./createIncaEvaluator.mts";

/** How long the retry waits for the files of one edit to stop arriving. */
const SETTLE_MS = 100;

/** Whether `error` came from the development server, which has already reported it. */
function isServerFailure(error: unknown): boolean {
  return typeof error === "object" && error !== null && "runnerError" in error;
}

/**
 * Builds a `ModuleRunner` wired to the app's `__inca_dev__` channel and
 * imports `entryId` through it.
 *
 * Sets each of `globals` on `globalThis` before the first import, so the app
 * reads them while it loads.
 *
 * A failed import is retried after a `SETTLE_MS` pass that saw no new `file-changed` payload,
 * until one succeeds. A failure the development server reported stays silent. Any other failure
 * is rethrown as an unhandled rejection. `__inca_dev__.setLoadFailed(true)` follows a failed
 * attempt and `setLoadFailed(false)` precedes each retry.
 *
 * The updates, prunes, full reloads and errors that arrive during an attempt wait until it ends,
 * so an update never meets a module that is still loading. A successful attempt then delivers
 * them in order, and a failed one drops them, since the retry loads every module again.
 *
 * Before each retry the runner clears its cache and sends an `inca:retry` payload, on which the
 * development server transforms every module the retry fetches again from disk.
 *
 * Every inlined module runs through `__inca_dev__.compile`; the import fails
 * when the host lacks it.
 *
 * `sourcemapInterceptor: false` is required: the interceptor reads V8
 * `CallSite` objects off `Error.stack`, and this engine's `Error.stack` is a
 * plain string. The host remaps the frames it reports through each module's
 * inline source map.
 *
 * `hmr.logger` is fully muted: the development server already reports each
 * update, and a failed one, on its own. See `hmr.mts`'s `onError`.
 * @param entryId - the module id the development server serves the entry under
 * @param globals - the values to set on `globalThis` before the first import
 * @returns the entry's exports, once an import succeeds
 */
export async function start(
  entryId: string,
  globals: Record<string, unknown> = {},
): Promise<unknown> {
  Object.assign(globalThis, globals);
  let wake = (): void => {};
  let edits = 0;
  const transport = createIncaDevTransport(() => {
    edits++;
    wake();
  });
  const runner = new ModuleRunner(
    {
      transport: { connect: transport.connect, send: transport.send, timeout: 0 },
      hmr: { logger: { debug: () => {}, error: () => {} } },
      sourcemapInterceptor: false,
    },
    createIncaEvaluator(),
  );
  for (;;) {
    // Armed before the attempt, so an edit that lands during it is caught.
    const changed = new Promise<void>((resolve) => {
      wake = resolve;
    });
    transport.hold();
    try {
      const exports = await runner.import(entryId);
      transport.release(true);
      return exports;
    } catch (error) {
      transport.release(false);
      if (!isServerFailure(error)) void Promise.reject(error);
      globalThis.__inca_dev__?.setLoadFailed?.(true);
    }
    await changed;
    for (let seen = -1; seen !== edits;) {
      seen = edits;
      await new Promise((resolve) => setTimeout(resolve, SETTLE_MS));
    }
    // Clears every cached module, so loaded dependencies evaluate again.
    runner.clearCache();
    void transport.send({ type: "custom", event: "inca:retry" });
    globalThis.__inca_dev__?.setLoadFailed?.(false);
  }
}
