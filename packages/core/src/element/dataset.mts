// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { native } from "../ffi/native.mts";
import { attributeText } from "./arguments.mts";
import { receiverOf, HTML_OR_SVG_RULE } from "./lifecycle.mts";
import type { NodeId } from "../types.mts";
import type { DOMStringMap, HTMLElement } from "./types.mts";

/** The members {@link datasetMembers} builds. */
export type DatasetMembers = Pick<HTMLElement, "dataset">;

/**
 * Builds the `dataset` member of the shared element members. The object is a proxy whose traps
 * forward to the dataset natives. A key that no attribute answers goes to the target and its
 * prototype.
 * @returns the members, with `dataset` as a getter that creates the object once
 */
export function datasetMembers(): DatasetMembers {
  return {
    get dataset() {
      const state = receiverOf(this, HTML_OR_SVG_RULE);
      return (state.dataset ??= proxyOf((this as unknown as HTMLElement).__node_id));
    },
  };
}

/**
 * Builds the dataset object of a node.
 * @param id - the native node's id
 * @returns the proxy
 */
function proxyOf(id: NodeId): DOMStringMap {
  return new Proxy(native().datasetTarget(), {
    get(target, key, receiver) {
      const value = typeof key === "string" ? native().datasetGet(id, key) : undefined;
      return typeof value === "string" ? value : Reflect.get(target, key, receiver);
    },
    set(target, key, value, receiver) {
      if (typeof key !== "string") return Reflect.set(target, key, value, receiver);
      native().datasetSet(id, key, attributeText(value));
      return true;
    },
    deleteProperty(target, key) {
      if (typeof key !== "string") return Reflect.deleteProperty(target, key);
      return native().datasetDelete(id, key);
    },
    defineProperty(target, key, descriptor) {
      if (typeof key !== "string") return Reflect.defineProperty(target, key, descriptor);
      if (!("value" in descriptor)) return false;
      if (descriptor.configurable === false) return false;
      native().datasetSet(id, key, attributeText(descriptor.value));
      return true;
    },
    preventExtensions: () => false,
    has: (target, key) =>
      (typeof key === "string" && native().datasetKeys(id).includes(key)) ||
      Reflect.has(target, key),
    ownKeys: (target) => [...native().datasetKeys(id), ...Reflect.ownKeys(target)],
    getOwnPropertyDescriptor(target, key) {
      const value = typeof key === "string" ? native().datasetGet(id, key) : undefined;
      if (typeof value !== "string") return Reflect.getOwnPropertyDescriptor(target, key);
      return { value, writable: true, enumerable: true, configurable: true };
    },
  }) as DOMStringMap;
}
