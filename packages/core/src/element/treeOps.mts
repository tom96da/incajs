// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// The tree operations a renderer calls. The host holds the tree, and these functions keep the node
// table in step with it.

import { releaseCallbacks } from "../callbacks.mts";
import { insertBefore, insertCopies, insertMarkup, linkedNode, removeNode } from "../ffi/index.mts";
import { createTextNode, handleOf } from "./handle.mts";
import { entered, isDestroyed, leftHeld, markRemoved } from "./lifecycle.mts";
import { notFound } from "./nodeMutation.mts";
import type { HandleNode } from "./handleNode.mts";
import type { Node, ParentNode } from "./nodeTypes.mts";
import type { Element } from "./types.mts";

/**
 * Attaches `child` to `parent`, before `anchor` or at the end when `anchor` is
 * omitted or `null`. If `anchor` is `child` itself and `child` is already in
 * `parent`, nothing changes. A `child` attached elsewhere is detached first,
 * so a move keeps the node alive.
 * @param child - the node being attached
 * @param parent - the new container
 * @param anchor - the sibling to insert before, or omitted/`null` to append at the end
 * @throws {DOMException} `NotFoundError` when `anchor` was freed or is no child of `parent`
 */
export function insert(child: HandleNode, parent: Element, anchor?: Node | null): void {
  if (anchor && isDestroyed(anchor)) throw notFound();
  insertBefore(parent.__node_id, child.__node_id, anchor?.__node_id ?? null);
  if (child.kind !== "fragment") entered(child);
}

/**
 * Inserts static markup before `anchor` in `parent`, or last without one. When `first` is a node
 * that an earlier insertion made, the nodes from `first` to `last` are copied and nothing is
 * parsed. Otherwise, or when that run is not intact, the markup parses as HTML, or as the content
 * of `svg` or `mathml`.
 * @param markup - the markup to parse
 * @param parent - the container the nodes enter
 * @param anchor - the child of `parent` to insert before, or `null` to append
 * @param namespace - the context to parse in, HTML when omitted
 * @param first - the first node of an earlier insertion of the same markup
 * @param last - the last node of that insertion
 * @returns the first and the last inserted node. Markup that parses to no node inserts one empty
 * text node and returns it as both.
 * @throws {DOMException} `NotFoundError` when `anchor` was freed or is no child of `parent`
 */
export function insertStaticContent(
  markup: string,
  parent: ParentNode,
  anchor: Node | null,
  namespace?: "svg" | "mathml",
  first?: Node | null,
  last?: Node | null,
): [Node, Node] {
  if (anchor && isDestroyed(anchor)) throw notFound();
  const parentId = parent.__node_id;
  const anchorId = anchor?.__node_id ?? null;
  const copied =
    first && last && !isDestroyed(first)
      ? insertCopies(parentId, anchorId, first.__node_id, last.__node_id)
      : null;
  const range = copied ?? insertMarkup(parentId, anchorId, markup, namespace ?? null);
  if (range) return [handleOf(range[0])!, handleOf(range[1])!];
  const empty = createTextNode("");
  insertBefore(parentId, empty.__node_id, anchorId);
  entered(empty);
  return [empty, empty];
}

/**
 * Removes `child` for good: the native node leaves its parent and keeps its
 * subtree, and every event listener registered in the subtree is released. The
 * handles stay readable: the node is held until its handle is collected. A freed
 * `child` changes nothing.
 *
 * A caller that removes a subtree calls this on its root alone.
 * @param child - the node being removed
 */
export function remove(child: Node): void {
  if (isDestroyed(child)) return;
  const [callbackIds, nodeIds] = removeNode(child.__node_id);
  releaseCallbacks(callbackIds);
  markRemoved(nodeIds);
  leftHeld(child, nodeIds);
}

/**
 * Looks up the current parent.
 * @param node - the node to query
 * @returns the parent element, or `null` when `node` has no parent, has a fragment or the document
 *   as its parent, or was freed
 */
export function parentNode(node: Node): Element | null {
  if (isDestroyed(node)) return null;
  const id = linkedNode(node.__node_id, "parent", true);
  return id === null ? null : ((handleOf(id) as Element | undefined) ?? null);
}

/**
 * Looks up the next sibling.
 * @param node - the node to query
 * @returns the sibling immediately after `node` in its parent's children, or `null` when there is
 *   none, `node` has no parent or it was freed
 */
export function nextSibling(node: Node): Node | null {
  if (isDestroyed(node)) return null;
  const id = linkedNode(node.__node_id, "next");
  return id === null ? null : (handleOf(id) ?? null);
}
