// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// The members of `HTMLTextAreaElement` that JS keeps because they move handles.

import { attributeText } from "./arguments.mts";
import { HTML_ELEMENT_RULE, isDestroyed, prototypes, receiverNode } from "./lifecycle.mts";
import { replaceWithText } from "./nodeTree.mts";
import type { HTMLTextAreaElement } from "./types.mts";

/**
 * Builds the setter of `defaultValue`. The host defines the getter.
 * @returns the members, as a setter
 */
export function textAreaMembers(): Pick<HTMLTextAreaElement, "defaultValue"> {
  return {
    set defaultValue(value: string) {
      const node = receiverNode<HTMLTextAreaElement>(this, HTML_ELEMENT_RULE);
      if (Object.getPrototypeOf(node) !== prototypes().HTMLTextAreaElement) {
        throw new TypeError(
          "the receiver is not an HTMLTextAreaElement. set the property on an instance",
        );
      }
      const text = attributeText(value);
      if (!isDestroyed(node)) replaceWithText(node, text);
    },
  } as Pick<HTMLTextAreaElement, "defaultValue">;
}
