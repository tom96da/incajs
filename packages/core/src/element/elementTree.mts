// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { childAt, childCount, childNames, namedChild } from "../ffi/index.mts";
import { htmlCollectionOver } from "./collections.mts";
import { receiverOf, NON_DOCUMENT_CHILD_RULE, PARENT_NODE_RULE } from "./lifecycle.mts";
import { linkedHandle } from "./nodeTree.mts";
import type { NodeLink } from "../ffi/index.mts";
import type { ItemSource } from "./collections.mts";
import type { HandleNode } from "./handleNode.mts";
import type { HandleBuilders } from "./lifecycle.mts";
import type {
  Node,
  NonDocumentTypeChildNode,
  ParentNode,
  ParentNodeMutationMembers,
} from "./nodeTypes.mts";
import type { Element } from "./types.mts";

/**
 * The ParentNode members the tree gives, the queries and `childElementCount` excepted. The host
 * defines `childElementCount`. Comments count as no element.
 */
export type ElementTreeMembers = Omit<
  ParentNode,
  | keyof Node
  | keyof ParentNodeMutationMembers
  | "querySelector"
  | "querySelectorAll"
  | "childElementCount"
>;

/**
 * Builds the ParentNode members of the tree, for the interfaces that hold children. Each read asks
 * the host tree again. A freed node has no links.
 * @param builders - the lookup of a handle by node id
 * @returns the members, as getters
 */
export function parentNodeMembers(builders: HandleBuilders): ElementTreeMembers {
  const reach = (self: unknown, link: NodeLink): Element | null =>
    linkedHandle(builders, self, PARENT_NODE_RULE, link, true) as Element | null;
  const elementOrNull = (id: number | null): Element | null =>
    id === null ? null : (builders.node(id) as Element);
  const childItems = (node: HandleNode): ItemSource<Element> => ({
    length: () => childCount(node.__node_id, true),
    at: (index) => elementOrNull(childAt(node.__node_id, index, true)),
    named: (name) => elementOrNull(namedChild(node.__node_id, name)),
    names: () => childNames(node.__node_id),
  });
  return {
    get children() {
      const state = receiverOf(this, PARENT_NODE_RULE);
      return (state.children ??= htmlCollectionOver(childItems(this as unknown as HandleNode)));
    },
    get firstElementChild() {
      return reach(this, "first");
    },
    get lastElementChild() {
      return reach(this, "last");
    },
  };
}

/**
 * Builds the sibling members of the nodes that have a parent and are no document type.
 * @param builders - the lookup of a handle by node id
 * @returns the members, as getters
 */
export function nonDocumentTypeChildNodeMembers(
  builders: HandleBuilders,
): Omit<NonDocumentTypeChildNode, keyof Node> {
  const reach = (self: unknown, link: NodeLink): Element | null =>
    linkedHandle(builders, self, NON_DOCUMENT_CHILD_RULE, link, true) as Element | null;
  return {
    get previousElementSibling() {
      return reach(this, "previous");
    },
    get nextElementSibling() {
      return reach(this, "next");
    },
  };
}
