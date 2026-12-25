// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { leftSubtrees, markFreed, nodeOf } from "./element/lifecycle.mts";
import { native } from "./ffi/native.mts";
import { createIdTable } from "./idTable.mts";
import type { Node } from "./element/nodeTypes.mts";
import type { EventTargetId, HostCallback } from "./ffi/types.mts";
import type { CallbackId, EventListenerOrEventListenerObject, NodeId } from "./types.mts";

type Listener = EventListenerOrEventListenerObject<never, never>;

/** One registration of a node: the id the host gave and the function the host calls. */
interface NodeRecord {
  id: CallbackId;
  /** Held here so the weak table entry of the host lives as long as the node's handle. */
  run: HostCallback;
}

/**
 * The registrations of each node, kept with its handle and keyed by the event and the capture
 * flag, then by the listener.
 */
const nodeRecords = new WeakMap<Node, Map<string, Map<Listener, NodeRecord>>>();

/**
 * Finds the id of a registration of the window or of a signal from its group and listener, when a
 * listener is added or removed.
 */
const otherRecords = new Map<string, Map<Listener, CallbackId>>();

/**
 * Finds the owner of a registration from its id, when the host reports the id released. A node
 * registration names the node and its key and holds nothing that reaches the handle or the
 * listener.
 */
const ownerById = createIdTable<
  { node: NodeId; key: string } | { group: string; listener: Listener }
>();

/** The key of a registration inside the records of a node. */
const nodeKey = (event: string, capture: boolean | undefined): string =>
  `${event}:${capture === true}`;

/**
 * Records the registration of `listener` under `callbackId`. The host keeps the function it runs.
 * A node registration is kept with the handle of the node.
 * @param target - the event target (a node id, the window target or a signal object)
 * @param event - the event name
 * @param capture - the capture flag of the registration
 * @param listener - the listener the caller registered, which identifies the registration
 * @param callbackId - the id the host returned for the registration
 * @param run - the function the host calls for the registration
 */
export function addCallback(
  target: EventTargetId,
  event: string,
  capture: boolean | undefined,
  listener: Listener,
  callbackId: CallbackId,
  run: HostCallback,
): void {
  if (typeof target === "number") {
    const key = nodeKey(event, capture);
    const handle = nodeOf(target) as Node;
    let keys = nodeRecords.get(handle);
    if (!keys) nodeRecords.set(handle, (keys = new Map()));
    let records = keys.get(key);
    if (!records) keys.set(key, (records = new Map()));
    records.set(listener, { id: callbackId, run });
    ownerById.set(callbackId, { node: target, key });
    return;
  }
  const group = groupOf(target, event, capture);
  let ids = otherRecords.get(group);
  if (!ids) otherRecords.set(group, (ids = new Map()));
  ids.set(listener, callbackId);
  ownerById.set(callbackId, { group, listener });
}

/**
 * @param target - the event target (a node id, the window target or a signal object)
 * @param event - the event name
 * @param capture - the capture flag of the registration
 * @param listener - the listener the caller registered
 * @returns the id registered for the pair, or `undefined`
 */
export function callbackIdFor(
  target: EventTargetId,
  event: string,
  capture: boolean | undefined,
  listener: Listener,
): CallbackId | undefined {
  if (typeof target === "number") {
    const handle = nodeOf(target);
    const keys = handle && nodeRecords.get(handle as Node);
    return keys?.get(nodeKey(event, capture))?.get(listener)?.id;
  }
  return otherRecords.get(groupOf(target, event, capture))?.get(listener);
}

/**
 * Forgets `callbackId` and the listener it names. An id that was never
 * registered, or was released already, changes nothing.
 * @param callbackId - the id to drop
 */
export function releaseCallback(callbackId: CallbackId): void {
  const owner = ownerById.get(callbackId);
  if (owner === undefined) return;
  ownerById.delete(callbackId);
  if ("node" in owner) {
    const handle = nodeOf(owner.node);
    const keys = handle && nodeRecords.get(handle as Node);
    const records = keys?.get(owner.key);
    if (records === undefined) return;
    for (const [listener, record] of records) {
      if (record.id === callbackId) records.delete(listener);
    }
    if (records.size === 0) keys?.delete(owner.key);
    return;
  }
  const ids = otherRecords.get(owner.group);
  ids?.delete(owner.listener);
  if (ids?.size === 0) otherRecords.delete(owner.group);
}

/**
 * Drops the JS half of every registration in `callbackIds`. The native half is already gone by
 * the time this runs: the sweep takes both, and a signal abort or collection reports its ids.
 * @param callbackIds - ids the host reported as released
 * @internal
 */
export function releaseCallbacks(callbackIds: readonly CallbackId[]): void {
  for (const callbackId of callbackIds) releaseCallback(callbackId);
}

/**
 * The capture flag is part of the identity: the same target, event and
 * function can listen in both phases side by side.
 * @param target - the event target (a node id, the window target or a signal object)
 * @param event - the event name
 * @param capture - the capture flag of the registration
 * @returns the target, event and capture flag as one string
 */
export const groupOf = (
  target: EventTargetId,
  event: string,
  capture: boolean | undefined,
): string => `${targetKey(target)}:${event}:${capture === true}`;

/** A node id or the window target as it is, and a signal as `signal:` and its id. */
const targetKey = (target: EventTargetId): string | number =>
  typeof target === "object" ? `signal:${native().signalId(target)}` : target;

/**
 * @param handles - handles whose groups count as well
 * @returns how many `(target, event, capture)` groups of the window and the signals, and of
 * `handles`, exist
 * @internal
 */
export function registeredGroupCount(...handles: readonly Node[]): number {
  let count = otherRecords.size;
  for (const handle of handles) count += nodeRecords.get(handle)?.size ?? 0;
  return count;
}

/**
 * The host calls this at the start of a frame, after it freed nodes that had no parent. It also
 * calls it when a signal aborts or is collected, with an empty `nodeIds`. Core defines it read-only
 * on each load, so the latest copy of core answers.
 */
const released: typeof globalThis.__inca_released__ = (nodeIds, callbackIds) => {
  releaseCallbacks(callbackIds);
  markFreed(nodeIds);
};

if (native() !== undefined) {
  Object.defineProperty(globalThis, "__inca_released__", { value: released, configurable: true });
  Object.defineProperty(globalThis, "__inca_left__", { value: leftSubtrees, configurable: true });
}
