// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// The selector members: `matches()`, `closest()` and the queries of an element and the document.

import { native } from "../ffi/native.mts";
import { attributeText, requireArguments } from "./arguments.mts";
import { nodeListOf } from "./collections.mts";
import { ELEMENT_RULE, PARENT_NODE_RULE, receiverNode } from "./lifecycle.mts";
import type { HandleBuilders } from "./lifecycle.mts";
import type { Element } from "./types.mts";

/** The members `querySelector()` and `querySelectorAll()` of an element and of the document. */
export type QueryMembers = Pick<Element, "querySelector" | "querySelectorAll">;

/** The members {@link selectorMembers} builds. */
export type SelectorMembers = Pick<Element, "closest">;

/**
 * Checks the argument count of a selector method and converts the selector to text.
 * @param args - the arguments the call received
 * @param method - the method name for the message
 * @param selectors - the first argument
 * @returns the selector text
 */
function selectorText(args: ArrayLike<unknown>, method: string, selectors: unknown): string {
  requireArguments(args, 1, method);
  return attributeText(selectors);
}

/**
 * Builds the query members of the interfaces that hold elements below them.
 * @param builders - the lookup of a handle by node id
 * @returns the members
 */
export function queryMembers(builders: HandleBuilders): QueryMembers {
  return {
    querySelector(selectors: string) {
      const node = receiverNode(this, PARENT_NODE_RULE);
      const text = selectorText(arguments, "querySelector", selectors);
      const found = native().querySelector(node.__node_id, text);
      return found === null ? null : (builders.node(found) as Element);
    },
    querySelectorAll(selectors: string) {
      const node = receiverNode(this, PARENT_NODE_RULE);
      const text = selectorText(arguments, "querySelectorAll", selectors);
      const found = native()
        .querySelectorAll(node.__node_id, text)
        .map((id) => builders.node(id) as Element);
      return nodeListOf(() => found);
    },
  };
}

/**
 * Builds `closest()` of `Element`. A node the host freed finds nothing, and a bad selector still
 * throws.
 * @param builders - the lookup of a handle by node id
 * @returns the members
 */
export function selectorMembers(builders: HandleBuilders): SelectorMembers {
  return {
    closest(selectors: string) {
      const element = receiverNode(this, ELEMENT_RULE);
      const text = selectorText(arguments, "closest", selectors);
      const found = native().closest(element.__node_id, text);
      return found === null ? null : (builders.node(found) as Element);
    },
  };
}
