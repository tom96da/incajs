// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { pathToFileURL } from "node:url";

import { resolveModuleURL } from "exsolve";

import { IncaError } from "../error.mts";

/**
 * A module whose default export makes the value: its module specifier alone, or the specifier with
 * the argument the default export is called with.
 */
export type ModuleReference = string | readonly [specifier: string, argument?: unknown];

/**
 * Formats a config value for a message.
 *
 * @param value - the value to show
 * @returns its JSON text, or `String(value)` when JSON has none
 */
export function display(value: unknown): string {
  try {
    return JSON.stringify(value) ?? String(value);
  } catch {
    // JSON has no text for a bigint or a cycle.
    return String(value);
  }
}

/**
 * @param value - a setting of `inca.config.ts`
 * @returns whether it is a string, or an array of one or two items whose first is a string
 */
export function isModuleReference(value: unknown): value is ModuleReference {
  if (typeof value === "string") return true;
  return (
    Array.isArray(value) && value.length >= 1 && value.length <= 2 && typeof value[0] === "string"
  );
}

/** How a message names a module of the config. */
function setting(specifier: string): string {
  return `"${specifier}" in inca.config.ts`;
}

/**
 * Finds a module the way the app's own code would import it.
 *
 * @param specifier - the module specifier
 * @param cwd - the app's root directory
 * @returns the module's namespace
 * @throws `ERR_INCA_CONFIG_INVALID` when the module can't be loaded
 */
async function importFrom(specifier: string, cwd: string): Promise<Record<string, unknown>> {
  try {
    const url = resolveModuleURL(specifier, {
      from: pathToFileURL(`${cwd}/`),
      conditions: ["import"],
    });
    return (await import(url)) as Record<string, unknown>;
  } catch (error) {
    throw new IncaError(
      "ERR_INCA_CONFIG_INVALID",
      `${setting(specifier)} can't be loaded: ${(error as Error).message}`,
    );
  }
}

/**
 * Turns a module reference of `inca.config.ts` into the value it stands for: what the default
 * export of the module returns, called with the argument that follows the specifier, if any.
 *
 * @param reference - the module reference
 * @param cwd - the app's root directory
 * @returns the value
 * @throws `ERR_INCA_CONFIG_INVALID` when the module can't be loaded, has no default function or
 * makes no object
 */
export async function loadModuleReference<T>(reference: ModuleReference, cwd: string): Promise<T> {
  const [specifier, argument] = typeof reference === "string" ? [reference] : reference;
  const make = (await importFrom(specifier, cwd)).default;
  if (typeof make !== "function") {
    throw new IncaError(
      "ERR_INCA_CONFIG_INVALID",
      `${setting(specifier)} has no default export that is a function`,
    );
  }
  const made: unknown = await make(argument);
  if (typeof made !== "object" || made === null) {
    throw new IncaError(
      "ERR_INCA_CONFIG_INVALID",
      `${setting(specifier)} made ${display(made)}. it must make an object`,
    );
  }
  return made as T;
}
