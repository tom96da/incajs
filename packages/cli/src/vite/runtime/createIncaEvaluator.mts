// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import {
  ESModulesEvaluator,
  ssrDynamicImportKey,
  ssrExportAllKey,
  ssrExportNameKey,
  ssrImportKey,
  ssrImportMetaKey,
  ssrModuleExportsKey,
} from "vite/module-runner";
import type { EvaluatedModuleNode, ModuleEvaluator, ModuleRunnerContext } from "vite/module-runner";

/**
 * Gives a module an `import.meta` that ignores a write to `hot`, so the runner's context stays.
 * Import analysis prepends `import.meta.hot = createHotContext(url)`, which the shim cannot honor.
 * @param context - the context the runner evaluates a module with
 * @returns `context` with that `import.meta`
 */
export function withRunnerHot(context: ModuleRunnerContext): ModuleRunnerContext {
  const meta = new Proxy(context[ssrImportMetaKey], {
    set: (target, key, value, receiver) =>
      key === "hot" || Reflect.set(target, key, value, receiver),
  });
  return { ...context, [ssrImportMetaKey]: meta };
}

// The cast gives the base class the `ModuleEvaluator` signature, which carries the module.
/** Runs each module through `__inca_dev__.compile`. */
class IncaEvaluator extends (ESModulesEvaluator as new () => ModuleEvaluator) {
  // Offsets Vite's source map lookup by the header line `compile` adds.
  override readonly startOffset = 1;

  override async runInlinedModule(
    context: ModuleRunnerContext,
    code: string,
    module: Readonly<EvaluatedModuleNode>,
  ): Promise<void> {
    const dev = globalThis.__inca_dev__;
    if (!dev?.compile) {
      throw new Error(
        "this code needs a host that compiles modules for the development protocol. start the app with `inca dev`",
      );
    }
    // Same parameter order as the stock evaluator.
    const keys: (keyof ModuleRunnerContext)[] = [
      ssrModuleExportsKey,
      ssrImportMetaKey,
      ssrImportKey,
      ssrDynamicImportKey,
      ssrExportAllKey,
      ssrExportNameKey,
    ];
    // `compile` takes the place of `new AsyncFunction`, so a frame names the module and the
    // host can read the module's inline source map.
    // It rejects a NUL byte, so each one is written as `\u0000`, which keeps its value in a
    // literal. A virtual module's id starts with one.
    const initModule = dev.compile(
      keys,
      code.replaceAll("\0", "\\u0000"),
      module.id.replaceAll("\0", "\\u0000"),
    );

    const own = withRunnerHot(context);
    await initModule(...keys.map((key) => own[key]));

    Object.seal(context[ssrModuleExportsKey]);
  }
}

/**
 * Builds a `ModuleEvaluator` that runs each HMR module through the host's
 * `__inca_dev__.compile`. A stack frame of a module names the module's id with each NUL byte
 * written as `\u0000`, plus a `?t=` query on each recompile. The host reports the id and maps a
 * reported frame to the original source through the inline source map Vite appends.
 * Running a module rejects when `globalThis.__inca_dev__` or its `compile`
 * is missing.
 * @returns the evaluator for a `ModuleRunner`
 */
export function createIncaEvaluator(): ModuleEvaluator {
  return new IncaEvaluator();
}
