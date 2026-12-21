// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// The classic mutation members of every handle. The host validates and performs each change, and
// the members keep the node table in step with it.

import { native } from "../ffi/native.mts";
import { nodeArgument, requireArguments } from "./arguments.mts";
import { cloneNode } from "./clone.mts";
import { isDestroyed, leftSubtrees, NODE_RULE, placed, receiverNode } from "./lifecycle.mts";
import type { HandleNode } from "./handleNode.mts";
import type { HandleBuilders } from "./lifecycle.mts";
import type { Node } from "./nodeTypes.mts";

/** The members {@link nodeMutationMembers} builds. */
export type NodeMutationMembers = Pick<
  Node,
  "appendChild" | "insertBefore" | "removeChild" | "replaceChild" | "cloneNode"
>;

/**
 * Builds the error for a child the host freed.
 * @returns a `NotFoundError`
 */
export function notFound(): Error {
  return new DOMException(
    "the node was freed. pass a child of the node you call it on",
    "NotFoundError",
  );
}

/**
 * Builds the mutation members of `Node`.
 * @param builders - the functions that build the handles of a clone
 * @returns the members
 */
export function nodeMutationMembers(builders: HandleBuilders): NodeMutationMembers {
  return {
    appendChild(node: HandleNode) {
      const self = receiverNode(this, NODE_RULE);
      requireArguments(arguments, 1, "appendChild");
      const child = nodeArgument(node, 1);
      placed(native().appendChild(self.__node_id, child.__node_id));
      return child;
    },
    insertBefore(node: HandleNode, child: HandleNode | null | undefined) {
      const self = receiverNode(this, NODE_RULE);
      requireArguments(arguments, 2, "insertBefore");
      const inserted = nodeArgument(node, 1);
      const reference = child === null || child === undefined ? null : nodeArgument(child, 2);
      if (reference && isDestroyed(reference)) throw notFound();
      placed(
        native().insertBefore(self.__node_id, inserted.__node_id, reference?.__node_id ?? null),
      );
      return inserted;
    },
    removeChild(child: HandleNode) {
      const self = receiverNode(this, NODE_RULE);
      requireArguments(arguments, 1, "removeChild");
      const removed = nodeArgument(child, 1);
      if (isDestroyed(removed)) throw notFound();
      leftSubtrees(native().removeChild(self.__node_id, removed.__node_id));
      return removed;
    },
    replaceChild(node: HandleNode, child: HandleNode) {
      const self = receiverNode(this, NODE_RULE);
      requireArguments(arguments, 2, "replaceChild");
      const inserted = nodeArgument(node, 1);
      const old = nodeArgument(child, 2);
      if (isDestroyed(old)) throw notFound();
      const [entered, removed] = native().replaceChild(
        self.__node_id,
        inserted.__node_id,
        old.__node_id,
      );
      placed(entered);
      leftSubtrees(removed);
      return old;
    },
    cloneNode(...rest: [deep?: boolean]) {
      return cloneNode(receiverNode(this, NODE_RULE), Boolean(rest[0]), builders);
    },
  } as NodeMutationMembers;
}
