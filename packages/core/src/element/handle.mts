// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import {
  createNode,
  documentNodeId,
  inputValue,
  nodeHandle,
  setInputValue,
  windowHandle as hostWindowHandle,
} from "../ffi/index.mts";
import { installInterfaces } from "./interfaces.mts";
import {
  entered,
  existingContent,
  hold,
  isDestroyed,
  nodeOf,
  registerNode,
  withState,
  HTML_ELEMENT_RULE,
  receiverNode,
} from "./lifecycle.mts";
import { replaceWithText } from "./nodeTree.mts";
import { attachContent } from "./templateContent.mts";
import type { NodeHandleResult } from "../ffi/index.mts";
import type { Document, Window, NodeId, TagName } from "../types.mts";
import type { HandleNode } from "./handleNode.mts";
import type { HandleBuilders } from "./lifecycle.mts";
import type { ParentNode } from "./nodeTypes.mts";
import type { Comment, Element, DocumentFragment, HTMLElement, Text } from "./types.mts";

/** The lookups the members use. */
const builders: HandleBuilders = {
  document: documentHandle,
  node: handleOf,
  place: placeBuilt,
};

installInterfaces(builders);

/** The `content` of an HTML `template`, an own accessor of its handle. */
const CONTENT: PropertyDescriptor = {
  get(this: unknown) {
    return existingContent(receiverNode(this, HTML_ELEMENT_RULE));
  },
  enumerable: true,
  configurable: true,
};

/** The `value` of an HTML `input`, an own accessor of its handle. */
const VALUE: PropertyDescriptor = {
  get(this: unknown) {
    const element = receiverNode(this, HTML_ELEMENT_RULE);
    return isDestroyed(element) ? "" : inputValue(element.__node_id);
  },
  set(this: unknown, value: unknown) {
    const element = receiverNode(this, HTML_ELEMENT_RULE);
    if (isDestroyed(element)) return;
    // oxlint-disable-next-line typescript/no-base-to-string
    setInputValue(element.__node_id, value === null ? "" : String(value));
  },
  enumerable: true,
  configurable: true,
};

/**
 * Completes the handle of a host node: the state, an HTML `input`'s `value`, an HTML
 * `template`'s `content`, and the weak record.
 * @param built - what a native that makes a node or `nodeHandle` gave for the node
 * @returns the handle
 */
function finishHandle(built: NodeHandleResult): HandleNode {
  const handle = built[0] as HandleNode;
  const special = built[2];
  withState(handle);
  if (special === "template") Object.defineProperty(handle, "content", CONTENT);
  if (special === "input") Object.defineProperty(handle, "value", VALUE);
  registerNode(handle);
  if (special === "template")
    attachContent(handle as Element, (content) => adoptHandle(content) as DocumentFragment);
  return handle;
}

/**
 * Builds the handle of a node that exists already and has no live handle, and records it weakly.
 * @param id - the native node's id
 * @returns the new handle
 */
export function adoptHandle(id: NodeId): HandleNode {
  return finishHandle(nodeHandle(id)!);
}

/**
 * Completes a built handle and keeps it: strong when its node has a parent, else weak and held.
 * @param built - what a native that makes a node or `nodeHandle` gave for the node
 * @returns the handle
 */
function placeBuilt(built: NodeHandleResult): HandleNode {
  const handle = finishHandle(built);
  if (built[1]) entered(handle);
  else hold(handle);
  return handle;
}

/**
 * Allocates a new element node for `tag`.
 * @param tag - the node's element kind
 * @returns the new, parentless, childless element
 */
export function createElementNode(tag: TagName): HTMLElement {
  return finishHandle(createNode(tag)) as HTMLElement;
}

/**
 * Creates a comment, such as a placeholder for conditional content.
 * @param text - the data of the comment
 * @returns the new comment
 */
export function createCommentNode(text = ""): Comment {
  return finishHandle(createNode("#comment", text)) as Comment;
}

/**
 * Creates a text leaf.
 * @param text - the initial text content
 * @returns the new text leaf
 */
export function createTextNode(text: string): Text {
  return finishHandle(createNode("#text", text)) as Text;
}

/**
 * Replaces all of `el`'s children with at most a single text child holding
 * `text`. The old children keep their listeners. An empty string leaves `el` childless.
 * @param el - the element or fragment whose children are replaced
 * @param text - the new text content
 */
export function setElementText(el: ParentNode, text: string): void {
  replaceWithText(el, text);
}

/** The handle of the document, built on first use and kept for the life of the realm. */
let theDocument: Document | undefined;

/**
 * Returns the handle of the document.
 * @returns the handle, which names the same object on every call
 */
export function documentHandle(): Document {
  return (theDocument ??= adoptHandle(documentNodeId()) as Document);
}

/** The handle of the window, built on first use and kept for the life of the realm. */
let theWindow: Window | undefined;

/**
 * Returns the handle of the window.
 * @returns the handle, which names the same object on every call
 */
export function windowHandle(): Window {
  return (theWindow ??= adoptWindow());
}

/**
 * Builds the handle of the window in the host and records its state.
 * @returns the new handle
 */
function adoptWindow(): Window {
  const handle = hostWindowHandle();
  withState(handle);
  return handle as Window;
}

/**
 * Looks up the handle of a node by id, the document handle included, and builds it when none is
 * live. A built handle of a node with a parent is strong, and a built handle of a node with none
 * is weak and held.
 * @param id - the native node's id
 * @returns the handle, or `undefined` for an id the host no longer has
 */
export function handleOf(id: NodeId): HandleNode | undefined {
  const live = nodeOf(id);
  if (live) return live;
  if (id === (theDocument?.__node_id ?? documentNodeId())) return documentHandle();
  const built = nodeHandle(id);
  if (built === null) return undefined;
  return placeBuilt(built);
}
