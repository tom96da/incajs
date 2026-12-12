// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { native } from "./native.mts";
import type { CallbackId, NodeId, TagName } from "../types.mts";
import type {
  InsertionPlace,
  InterfacePrototypes,
  MarkupNamespace,
  NodeHandleResult,
  NodeLink,
  NodeRange,
  Placed,
  RemovedSubtrees,
} from "./native.mts";

/**
 * Returns the id of the document node. The host allocates it with the tree and it names the same
 * node for the engine's lifetime.
 * @returns the document node's id
 */
export function documentNodeId(): NodeId {
  return native().documentNodeId();
}

/**
 * Returns the id of the `head` element of a document.
 * @param documentId - the id of a document node, the live one or a copy
 * @returns the id, or `null` for a node that is no document or a document without one
 * @throws TypeError when `documentId` names no node
 */
export function headElement(documentId: NodeId): NodeId | null {
  return native().headElement(documentId);
}

/**
 * Returns the id of the body element of a document: its first `body` or `frameset` under `html`.
 * @param documentId - the id of a document node, the live one or a copy
 * @returns the id, or `null` for a node that is no document or a document without one
 * @throws TypeError when `documentId` names no node
 */
export function bodyElement(documentId: NodeId): NodeId | null {
  return native().bodyElement(documentId);
}

/**
 * Returns the prototypes of the interfaces that the host defines.
 * @returns a new object at each call, with no prototype, that holds each prototype under the
 *   name of its interface
 */
export function interfacePrototypes(): InterfacePrototypes {
  return native().interfacePrototypes();
}

/**
 * Allocates a new element in the native tree, as {@link createNode} does for a tag, after the
 * host checks that `localName` is a valid element name and lowers its ASCII upper case.
 * @param localName - the element name
 * @returns the handle of the new element, as {@link nodeHandle} gives it
 * @throws {DOMException} `InvalidCharacterError` when `localName` is not a valid element name
 */
export function createElement(localName: string): NodeHandleResult {
  return native().createElement(localName);
}

/**
 * Allocates a new element in the native tree with a namespace, as {@link createElement} does for
 * the HTML namespace. The host validates and splits `qualifiedName`; JS converts the arguments.
 * @param namespace - the namespace, or `null` for none
 * @param qualifiedName - the element name, with an optional prefix
 * @returns the handle of the new element, as {@link nodeHandle} gives it
 * @throws {DOMException} `InvalidCharacterError` when a part of the name is not valid, and
 *   `NamespaceError` when the prefix and the namespace do not fit
 */
export function createElementNS(namespace: string | null, qualifiedName: string): NodeHandleResult {
  return native().createElementNS(namespace, qualifiedName);
}

/**
 * Makes the handle of a node: a new instance of the host class on the prototype of the node's
 * interface, with the own property `__node_id`. The call records nothing in the host.
 * @param nodeId - the node to build the handle of
 * @returns the handle, the top of the node's tree (`null` for a connected node), and `"template"`
 *   for an HTML `template`, `null` for any other node; or `null` when `nodeId` names no node
 */
export function nodeHandle(nodeId: NodeId): NodeHandleResult | null {
  return native().nodeHandle(nodeId);
}

/**
 * Makes the handle of the window: a new instance of the host class on the prototype of `Window`,
 * with no own property. The call records nothing in the host.
 * @returns the handle
 */
export function windowHandle(): object {
  return native().windowHandle();
}

/**
 * Allocates a new node of kind `tag` in the native tree. The node starts out
 * detached. Attach it with {@link appendChild}/{@link insertBefore}. The host
 * frees the node at the start of the next frame unless it is inserted or held
 * with {@link holdNode} by then.
 * @param tag - the node's element kind
 * @param data - the data of a `#text` or `#comment` node
 * @returns the handle of the new node, as {@link nodeHandle} gives it
 * @throws {TypeError} when `data` is given for any other tag
 */
export function createNode(tag: TagName, data?: string): NodeHandleResult {
  return native().createNode(tag, data);
}

/**
 * Attaches `nodeId` as the last child of `parentId`. A thin wrapper over
 * {@link insertBefore} with no anchor.
 * @param parentId - the container to attach to
 * @param nodeId - the node being attached, or a fragment whose children are attached
 * @returns where the nodes entered, as {@link insertBefore} gives it
 * @throws {DOMException} `HierarchyRequestError` as {@link insertBefore} does
 */
export function appendChild(parentId: NodeId, nodeId: NodeId): Placed {
  return native().appendChild(parentId, nodeId);
}

/**
 * Attaches `nodeId` as a child of `parentId`, positioned before `refId`
 * (or at the end, if `refId` is `null`). A fragment attaches its children in order.
 * @param parentId - the container to attach to
 * @param nodeId - the node being attached, or a fragment whose children are attached
 * @param refId - the sibling to insert before, or `null` to append at the end
 * @returns where the nodes entered: `top` is `null` when `parentId` is connected and otherwise the
 *   top of its tree, and `ids` lists every node of each attached subtree whose keeper changes
 * @throws {DOMException} `HierarchyRequestError` when `parentId` is a text node or a comment,
 *   `nodeId` is `parentId` or an ancestor of it, `nodeId` is the document, or `parentId` is the
 *   document and the insertion gives it text or a second element;
 *   `NotFoundError` when `refId` is not a child of `parentId`
 * @throws {TypeError} when an id names no node
 */
export function insertBefore(parentId: NodeId, nodeId: NodeId, refId: NodeId | null): Placed {
  return native().insertBefore(parentId, nodeId, refId);
}

/**
 * Detaches `childId` from `parentId`. The detached node keeps its own children and its listeners,
 * and is freed at the start of the next frame unless it is inserted or held
 * with {@link holdNode} by then. An unknown `childId` does nothing.
 * @param parentId - the current container
 * @param childId - the node being detached
 * @returns the subtree of `childId`, or none for an unknown `childId`
 * @throws {DOMException} `NotFoundError` when `childId` is a node that is not a child of `parentId`
 * @throws {TypeError} when `parentId` names no node
 */
export function removeChild(parentId: NodeId, childId: NodeId): RemovedSubtrees {
  return native().removeChild(parentId, childId);
}

/**
 * Puts `nodeId` where `childId` is a child of `parentId`. `childId` leaves the tree with its
 * subtree, keeps its listeners and is freed at the start of the next frame unless it is held with
 * {@link holdNode}. A fragment puts its children there in order.
 * @param parentId - the container that holds `childId`
 * @param nodeId - the node being attached, or a fragment whose children are attached
 * @param childId - the child being replaced
 * @returns where the nodes entered, as {@link insertBefore} gives it, and the subtree of `childId`,
 *   or none when `nodeId` is `childId`
 * @throws {DOMException} `HierarchyRequestError` and `NotFoundError` as {@link insertBefore} does,
 *   with `childId` as the node that has to be a child
 * @throws {TypeError} when an id names no node
 */
export function replaceChild(
  parentId: NodeId,
  nodeId: NodeId,
  childId: NodeId,
): [placed: Placed, removed: RemovedSubtrees] {
  return native().replaceChild(parentId, nodeId, childId);
}

/**
 * Inserts `nodes` at `place` of `nodeId`: `"append"` and `"prepend"` into the node, `"before"`,
 * `"after"` and `"replaceWith"` next to it, and `"replaceChildren"` as its only children. A number
 * names a node, and a string makes a new text node with the string as its data. A node that has a
 * parent moves, and a fragment puts its children there in order. The nodes that leave the tree
 * keep their listeners and are freed at the start of the next frame unless they are inserted or
 * held with {@link holdNode}.
 * @param nodeId - the node that names the place
 * @param place - where the nodes go
 * @param nodes - the node ids and the strings, in order
 * @returns the ids of the new text nodes in order, the subtree of each node the call removed from
 *   the tree and where the nodes entered as {@link insertBefore} gives it, and `null` when `place`
 *   is next to a node that has no parent
 * @throws {DOMException} `HierarchyRequestError` when the insertion would give a text node or a
 *   comment a child, put a node inside itself, or give the document text or a second element;
 *   `NotFoundError` when the node after `"after"` left its parent in the same call
 * @throws {TypeError} when an id names no node or a string holds a lone surrogate
 * @throws {RangeError} when the ids run out
 */
export function insertNodes(
  nodeId: NodeId,
  place: InsertionPlace,
  nodes: (NodeId | string)[],
): [textIds: NodeId[], removed: RemovedSubtrees, placed: Placed] | null {
  return native().insertNodes(nodeId, place, nodes);
}

/**
 * Replaces the children of `nodeId` with one text node holding `text`, or with none for an empty
 * `text`. The old children keep their listeners and are freed at the start of the next frame
 * unless held.
 * @param nodeId - the node whose children are replaced
 * @param text - the data of the new text node
 * @returns the id of the new text node, or `null` for an empty `text`, and the subtree of each
 *   removed child
 * @throws {TypeError} when `nodeId` names no node or `text` holds a lone surrogate, and changes
 *   nothing
 */
export function replaceWithText(
  nodeId: NodeId,
  text: string,
): [textId: NodeId | null, removed: RemovedSubtrees] {
  return native().replaceWithText(nodeId, text);
}

/**
 * Copies `nodeId` in the host tree. The copy has no parent and is freed at the start of the next
 * frame unless it is held with {@link holdNode}. It keeps the tag, attributes and style of the
 * original and the typed text of an `input`, and no listeners.
 * @param nodeId - the node to copy
 * @param deep - whether the descendants are copied too
 * @returns the handle of the copy of `nodeId`, as {@link nodeHandle} gives it
 * @throws {TypeError} when `nodeId` names no node
 */
export function cloneNode(nodeId: NodeId, deep: boolean): NodeHandleResult {
  return native().cloneNode(nodeId, deep);
}

/**
 * Parses `html` in the context of a node and replaces its children, or the children of its content
 * for a template. The old children keep their listeners and are freed at the start of the next
 * frame unless held.
 * @param nodeId - the node whose children are replaced
 * @param html - the markup
 * @returns the subtree of each removed child
 * @throws {TypeError} when `nodeId` names no node
 */
export function setInnerHtml(nodeId: NodeId, html: string): RemovedSubtrees {
  return native().setInnerHtml(nodeId, html);
}

/**
 * Parses `html` in the context of the parent of a node and replaces the node with the result.
 * @param nodeId - the node to replace
 * @param html - the markup
 * @returns the subtree of the replaced node, or none and no change for a node without a parent
 * @throws {DOMException} `NoModificationAllowedError` for a node whose parent is the document
 * @throws {TypeError} when `nodeId` names no node
 */
export function setOuterHtml(nodeId: NodeId, html: string): RemovedSubtrees {
  return native().setOuterHtml(nodeId, html);
}

/**
 * Parses `html` and inserts the nodes next to or inside a node.
 * @param nodeId - the node the position is relative to
 * @param position - `beforebegin`, `afterbegin`, `beforeend` or `afterend`, in any ASCII case
 * @param html - the markup
 * @throws {DOMException} `SyntaxError` for another position; `NoModificationAllowedError` for
 *   `beforebegin` or `afterend` on a node without a parent or a node whose parent is the document
 * @throws {TypeError} when `nodeId` names no node
 */
export function insertAdjacentHtml(nodeId: NodeId, position: string, html: string): void {
  native().insertAdjacentHtml(nodeId, position, html);
}

/**
 * Parses `markup` in the context of `namespace` and inserts the nodes into `parentId` before
 * `refId`, or at the end for `null`. Nothing is parsed when the reference is not a child.
 * @param parentId - the node the nodes enter
 * @param refId - the child to insert before, or `null` to append
 * @param markup - the markup
 * @param namespace - `svg` or `mathml` to parse as the content of that element, `null` for HTML
 * @returns the first and the last inserted node, or `null` when the markup holds no node
 * @throws {DOMException} `NotFoundError` when `refId` is no child of `parentId`;
 *   `HierarchyRequestError` when `parentId` cannot have children
 * @throws {TypeError} when `parentId` names no node or `namespace` is another string
 */
export function insertMarkup(
  parentId: NodeId,
  refId: NodeId | null,
  markup: string,
  namespace: MarkupNamespace | null,
): NodeRange | null {
  return native().insertMarkup(parentId, refId, markup, namespace);
}

/**
 * Inserts deep copies of the siblings from `firstId` to `lastId` into `parentId` before `refId`,
 * or at the end for `null`. The originals stay.
 * @param parentId - the node the copies enter
 * @param refId - the child to insert before, or `null` to append
 * @param firstId - the first sibling to copy
 * @param lastId - the last sibling to copy. The walk stops at the last sibling when it does not
 *   reach `lastId`
 * @returns the first and the last copy, or `null` when `firstId` is gone or the run is not intact
 * @throws {DOMException} `NotFoundError` when `refId` is no child of `parentId`;
 *   `HierarchyRequestError` when `parentId` cannot have children
 * @throws {TypeError} when `parentId` names no node
 */
export function insertCopies(
  parentId: NodeId,
  refId: NodeId | null,
  firstId: NodeId,
  lastId: NodeId,
): NodeRange | null {
  return native().insertCopies(parentId, refId, firstId, lastId);
}

/**
 * Finds the top of the tree `nodeId` belongs to.
 * @param nodeId - the node to start from
 * @returns the id of the topmost ancestor, which is the document for a connected node, and
 *   `nodeId` itself without a parent
 * @throws {TypeError} when `nodeId` names no node
 */
export function rootOf(nodeId: NodeId): NodeId {
  return native().rootOf(nodeId);
}

/**
 * Compares the tree positions of two nodes.
 * @param nodeId - the node the mask describes the other from
 * @param otherId - the node to locate
 * @returns the bit mask of `compareDocumentPosition`
 * @throws {TypeError} when an id names no node
 */
export function compareNodePosition(nodeId: NodeId, otherId: NodeId): number {
  return native().compareNodePosition(nodeId, otherId);
}

/**
 * Compares two nodes and their subtrees by tag, attributes, style and children.
 * @param nodeId - the first node
 * @param otherId - the second node
 * @returns whether the two are equal
 * @throws {TypeError} when an id names no node
 */
export function isEqualNode(nodeId: NodeId, otherId: NodeId): boolean {
  return native().isEqualNode(nodeId, otherId);
}

/**
 * Takes `nodeId` out of its parent, holds it, and drops every event listener registered on it and
 * on the nodes below it. The nodes stay in the host. An unknown id does nothing.
 * @param nodeId - the root of the subtree
 * @returns the callback ids of the dropped listeners and the ids of `nodeId` and every node below
 *   it in pre-order, the content of a template and its nodes before the template's children
 */
export function removeNode(nodeId: NodeId): [callbackIds: CallbackId[], nodeIds: NodeId[]] {
  return native().removeNode(nodeId);
}

/**
 * Keeps `nodeId` and its subtree alive while it has no parent. The host frees
 * a parentless node that is neither held nor inserted by the start of the next
 * frame. Holding a held or attached node changes nothing visible.
 * @param nodeId - the node to keep
 * @throws {TypeError} when `nodeId` names no node
 */
export function holdNode(nodeId: NodeId): void {
  native().holdNode(nodeId);
}

/**
 * Ends the hold of {@link holdNode}. A node with no parent is freed at the
 * start of the next frame. An unknown id does nothing.
 * @param nodeId - the node to let go
 */
export function releaseNode(nodeId: NodeId): void {
  native().releaseNode(nodeId);
}

/**
 * Reads the content of a template.
 * @param nodeId - the template
 * @returns the id of the fragment that holds the content, or `null` for a node that is no template
 * @throws {TypeError} when `nodeId` names no node
 */
export function templateContent(nodeId: NodeId): NodeId | null {
  return native().templateContent(nodeId);
}

/**
 * Reads one link of a node in the host tree.
 * @param nodeId - the node to start from
 * @param link - which node to reach
 * @param elementOnly - `true` to reach the nearest element in that direction: the parent when it
 *   is an element, the first or last element child, the nearest element sibling
 * @returns the id of the parent, first child, last child, previous sibling or next sibling, or
 *   `null` when there is none
 * @throws {TypeError} when `nodeId` names no node
 */
export function linkedNode(nodeId: NodeId, link: NodeLink, elementOnly?: boolean): NodeId | null {
  return native().linkedNode(nodeId, link, elementOnly);
}

/**
 * Lists the children of a node in the host tree.
 * @param nodeId - the parent
 * @param elementOnly - `true` to list the element children only
 * @returns the ids of the children in order
 * @throws {TypeError} when `nodeId` names no node
 */
export function childNodeIds(nodeId: NodeId, elementOnly?: boolean): NodeId[] {
  return native().childNodeIds(nodeId, elementOnly);
}

/**
 * Counts the children of a node in the host tree.
 * @param nodeId - the parent
 * @param elementOnly - `true` to count the element children only
 * @returns the count, `0` for a freed node
 */
export function childCount(nodeId: NodeId, elementOnly: boolean): number {
  return native().childCount(nodeId, elementOnly);
}

/**
 * Reads one child of a node in the host tree.
 * @param nodeId - the parent
 * @param index - the position among the children, or among the element children with `elementOnly`
 * @param elementOnly - `true` to count the element children only
 * @returns the child's id, `null` past the last child and for a freed node
 */
export function childAt(nodeId: NodeId, index: number, elementOnly: boolean): NodeId | null {
  return native().childAt(nodeId, index, elementOnly);
}

/**
 * Finds the element child that `HTMLCollection.namedItem()` returns for `name`.
 * @param nodeId - the parent
 * @param name - the `id` or `name` to look up
 * @returns the child's id, `null` for no match, for `""` and for a freed node
 */
export function namedChild(nodeId: NodeId, name: string): NodeId | null {
  return native().namedChild(nodeId, name);
}

/**
 * Lists the supported property names of the element children of a node.
 * @param nodeId - the parent
 * @returns the names in tree order, each once, `[]` for a freed node
 */
export function childNames(nodeId: NodeId): string[] {
  return native().childNames(nodeId);
}

/**
 * Reads the text of a node in the host tree: the data of a text or comment node, and the data of
 * the text descendants in tree order for an element.
 * @param nodeId - the node to read
 * @returns the text
 * @throws {TypeError} when `nodeId` names no node
 */
export function textContent(nodeId: NodeId): string {
  return native().textContent(nodeId);
}

/**
 * Replaces the data of a text node or a comment in the host tree.
 * @param nodeId - the text node or comment
 * @param data - the new data
 * @throws {TypeError} when `nodeId` names no node or a node that holds no data
 */
export function setCharacterData(nodeId: NodeId, data: string): void {
  native().setCharacterData(nodeId, data);
}

/**
 * Cuts the data of a text node. The new node holds the tail and follows `nodeId` when `nodeId` has
 * a parent. It has no parent otherwise, and the host frees it at the start of the next frame
 * unless it is inserted or held with {@link holdNode} by then.
 * @param nodeId - the text node
 * @param offset - where to cut, converted to an unsigned 32-bit integer
 * @returns the handle of the new node, as {@link nodeHandle} gives it
 * @throws {DOMException} named `IndexSizeError` when `offset` is beyond the data
 * @throws {TypeError} when `nodeId` names no node
 */
export function splitText(nodeId: NodeId, offset: number): NodeHandleResult {
  return native().splitText(nodeId, offset);
}

/**
 * Finds the nearest element at or above `nodeId` that matches `selector`.
 * @param nodeId - the node to start at
 * @param selector - the selector list
 * @returns the id of the match, or `null` when none matches or `nodeId` names no node
 * @throws {DOMException} named `SyntaxError` for an invalid selector
 */
export function closestNode(nodeId: NodeId, selector: string): NodeId | null {
  return native().closest(nodeId, selector);
}

/**
 * Finds the first descendant of `nodeId` that matches `selector`, in document order.
 * @param nodeId - the node to search below
 * @param selector - the selector list
 * @returns the id of the match, or `null` when none matches or `nodeId` names no node
 * @throws {DOMException} named `SyntaxError` for an invalid selector
 */
export function queryNode(nodeId: NodeId, selector: string): NodeId | null {
  return native().querySelector(nodeId, selector);
}

/**
 * Finds every descendant of `nodeId` that matches `selector`, in document order.
 * @param nodeId - the node to search below
 * @param selector - the selector list
 * @returns the ids of the matches, empty when `nodeId` names no node
 * @throws {DOMException} named `SyntaxError` for an invalid selector
 */
export function queryNodes(nodeId: NodeId, selector: string): NodeId[] {
  return native().querySelectorAll(nodeId, selector);
}
