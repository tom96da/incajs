// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { documentHandle } from "./element/handle.mts";
import type { Document } from "./types.mts";

/**
 * The top node of the tree. An event at an element passes through it. A `wheel` listener is
 * passive unless its options say `passive: false`. It is an instance of the global `Document`.
 */
export const document: Document = /* @__PURE__ */ documentHandle();
