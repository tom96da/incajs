// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { addCallback, callbackIdFor, releaseCallback } from "./callbacks.mts";
import { nodeOf } from "./element/lifecycle.mts";
import { native } from "./ffi/native.mts";
import { signalTargetOf } from "./signalTarget.mts";
import type { EventTargetId, HostCallback, SignalTarget } from "./ffi/types.mts";
import type { EventListenerOrEventListenerObject, AddEventListenerOptions } from "./types.mts";

let latestId = 0;

/**
 * @returns the `eventId` of the newest event any registered listener has
 * received, or 0 before the first. Ids grow with each event, and every
 * listener of one event receives the same id.
 */
export function latestEventId(): number {
  return latestId;
}

/**
 * Registers `listener` for `event` on the target (node or window).
 * Registering the same listener for the same target, event and `capture`
 * again changes nothing, and the first registration keeps its other options.
 * A `null` listener is ignored.
 *
 * Any event name is accepted, and it fires when the host dispatches that name.
 * `GlobalEventHandlersEventMap` gives the event type of each name the host dispatches.
 * @param target - the event target (a node id, the window target or a signal object)
 * @param event - the event name (e.g. `"click"`)
 * @param listener - a function, called with the event's `currentTarget` as
 * `this`, or an object whose `handleEvent` method is called with the object
 * as `this` when the event fires
 * @param options - `capture` listens while the event travels down to the
 * target, `passive` ignores `preventDefault()` calls in `listener`, and
 * `once` removes the listener before it first runs, and `signal` removes it when the signal
 * aborts. A `signal` that is already aborted registers nothing.
 * @throws TypeError when `target` is malformed or is an unknown target tag
 * @throws TypeError when `options.signal` is no `AbortSignal` of the host
 * @throws TypeError when a node target names no node
 * @throws RangeError when the host has issued its last callback id
 */
export function addEventListener(
  target: EventTargetId,
  event: string,
  listener: EventListenerOrEventListenerObject<never, never> | null,
  options: AddEventListenerOptions = {},
): void {
  const signal = options.signal;
  if (signal !== undefined && signalTargetOf(signal) === undefined) {
    throw new TypeError(
      "the signal option is not an AbortSignal. pass the signal of an AbortController",
    );
  }
  if (listener === null || listener === undefined) return;
  // The handle holds the registration, so a node the host freed registers nothing.
  if (typeof target === "number" && nodeOf(target) === undefined) return;
  if (callbackIdFor(target, event, options.capture, listener) !== undefined) return;

  // The id is recorded before the listener runs, so a listener it attaches skips this event.
  const call: HostCallback = (...args) => {
    const received = args[0] as { eventId?: unknown; currentTarget?: unknown } | null | undefined;
    const id = received?.eventId;
    if (typeof id === "number" && id > latestId) latestId = id;
    return typeof listener === "function"
      ? (listener as HostCallback).apply(received?.currentTarget, args)
      : (listener.handleEvent as HostCallback).apply(listener, args);
  };
  const run = options.once ? onceOf(target, event, listener, options.capture, call) : call;
  const callbackId = native().addEventListener(
    target,
    event,
    run,
    options.capture === true,
    options.passive === undefined ? undefined : Boolean(options.passive),
    signal as SignalTarget | undefined,
  );
  if (callbackId === null) return;
  addCallback(target, event, options.capture, listener, callbackId, run);
}

/**
 * The callback of a `once` listener. It removes the registration, then calls `call`. A signal
 * target is read from `currentTarget` when the callback runs, so the callback table holds neither
 * the signal nor the options.
 */
function onceOf(
  target: EventTargetId,
  event: string,
  listener: EventListenerOrEventListenerObject<never, never>,
  capture: boolean | undefined,
  call: HostCallback,
): HostCallback {
  const kept = typeof target === "object" ? undefined : target;
  return (...args) => {
    const self = kept ?? (args[0] as { currentTarget: SignalTarget }).currentTarget;
    removeEventListener(self, event, listener, { capture });
    return call(...args);
  };
}

/**
 * Drops the registration {@link addEventListener} made for `listener` on
 * the target with the same `event` and `capture`. A no-op if there is none.
 * @param target - the event target (a node id, the window target or a signal object)
 * @param event - the event name
 * @param listener - the listener that was registered
 * @param options - `capture` of the registration to drop
 */
export function removeEventListener(
  target: EventTargetId,
  event: string,
  listener: EventListenerOrEventListenerObject<never, never> | null,
  options: Pick<AddEventListenerOptions, "capture"> = {},
): void {
  if (listener === null || listener === undefined) return;
  const callbackId = callbackIdFor(target, event, options.capture, listener);
  if (callbackId === undefined) return;

  native().removeEventListener(target, event, callbackId);
  releaseCallback(callbackId);
}
