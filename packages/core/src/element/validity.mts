// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// `validity` of a form control, the one member JS keeps because it is the same object on every read.

import { native } from "../ffi/native.mts";
import { HTML_ELEMENT_RULE, prototypes, receiverOf } from "./lifecycle.mts";
import type { HandleNode } from "./handleNode.mts";
import type { ValidityState } from "./types.mts";

/** The element name each interface with `validity` belongs to, with its article. */
const ELEMENT_NAMES = {
  HTMLInputElement: "an input",
  HTMLTextAreaElement: "a textarea",
  HTMLSelectElement: "a select",
} as const;

/**
 * Builds `validity` of a form control. The object is made on the first read and is the same
 * afterwards, for a freed node too.
 * @param interfaceName - the interface whose receivers the getter accepts
 * @returns an object that holds the member
 */
export function validityMembers(interfaceName: keyof typeof ELEMENT_NAMES): {
  readonly validity: ValidityState;
} {
  const name = ELEMENT_NAMES[interfaceName];
  return {
    get validity(): ValidityState {
      const state = receiverOf(this, HTML_ELEMENT_RULE);
      const node = this as unknown as HandleNode;
      if (Object.getPrototypeOf(node) !== prototypes()[interfaceName]) {
        throw new TypeError(
          `node ${node.__node_id} is not ${name}. call the member on ${name} element`,
        );
      }
      return (state.validity ??= native().validityState(node.__node_id));
    },
  };
}
