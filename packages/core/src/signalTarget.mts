// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { native } from "./ffi/native.mts";
import type { SignalTarget } from "./ffi/types.mts";

/**
 * Gives `value` as a target when it is an `AbortSignal` of the host.
 * @param value - any value
 * @returns the signal as a target, or `undefined` for any other value
 */
export function signalTargetOf(value: unknown): SignalTarget | undefined {
  return native().signalId(value) === null ? undefined : (value as SignalTarget);
}
