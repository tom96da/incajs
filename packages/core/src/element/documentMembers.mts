// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// The members of `Document`: the tree accessors, the focused element, the scrolling element and the
// creation methods.

import {
  activeElement as activeElementId,
  bodyElement,
  createElement as createHostElement,
  createElementNS as createHostElementNS,
  createNode,
  headElement,
  linkedNode,
  setCharacterData,
} from "../ffi/index.mts";
import { attributeText, requireArguments } from "./arguments.mts";
import { hold, receiverOf, DOCUMENT_RULE } from "./lifecycle.mts";
import type { Document } from "../types.mts";
import type { HandleNode } from "./handleNode.mts";
import type { HandleBuilders } from "./lifecycle.mts";
import type { Element } from "./types.mts";

/** The members {@link documentMembers} builds. */
export type DocumentMembers = Pick<
  Document,
  | "documentElement"
  | "head"
  | "body"
  | "activeElement"
  | "scrollingElement"
  | "createDocumentFragment"
  | "createElement"
  | "createElementNS"
  | "createTextNode"
  | "createComment"
>;

/**
 * Holds a node the script created until its handle is collected.
 * @param handle - the new, parentless handle
 * @returns `handle`
 */
function held<T extends HandleNode>(handle: HandleNode | undefined): T {
  hold(handle!);
  return handle as T;
}

/**
 * The element handle of the node `id`.
 * @param id - a node id from the host, or `null`
 * @param builders - the functions that build and find handles
 * @returns the handle, or `null` for `null` or a node that is no element
 */
function elementFrom(id: number | null, builders: HandleBuilders): Element | null {
  const node = id === null ? undefined : builders.node(id);
  return node?.kind === "element" ? node : null;
}

/**
 * The document element of a document: its first element child.
 * @param node - the handle of a document, the live one or a copy
 * @param builders - the functions that build and find handles
 * @returns the element handle, or `null` when the document has no element child
 */
function documentElementOf(node: HandleNode, builders: HandleBuilders): Element | null {
  return elementFrom(linkedNode(node.__node_id, "first", true), builders);
}

/**
 * Builds the members of `Document`. The creation methods make a host node and build its handle
 * through `builders`.
 * @param builders - the functions that build and find handles
 * @returns the members
 */
export function documentMembers(builders: HandleBuilders): DocumentMembers {
  return {
    get documentElement() {
      receiverOf(this, DOCUMENT_RULE);
      return documentElementOf(this as unknown as HandleNode, builders);
    },
    get head() {
      receiverOf(this, DOCUMENT_RULE);
      const node = this as unknown as HandleNode;
      return elementFrom(headElement(node.__node_id), builders);
    },
    get body() {
      receiverOf(this, DOCUMENT_RULE);
      const node = this as unknown as HandleNode;
      return elementFrom(bodyElement(node.__node_id), builders);
    },
    get activeElement() {
      receiverOf(this, DOCUMENT_RULE);
      const node = this as unknown as HandleNode;
      return elementFrom(activeElementId(node.__node_id), builders);
    },
    get scrollingElement() {
      receiverOf(this, DOCUMENT_RULE);
      return documentElementOf(this as unknown as HandleNode, builders);
    },
    createDocumentFragment() {
      receiverOf(this, DOCUMENT_RULE);
      return held(builders.adopt(createNode("#fragment")));
    },
    createElement(localName: string) {
      receiverOf(this, DOCUMENT_RULE);
      requireArguments(arguments, 1, "createElement");
      const entry = createHostElement(attributeText(localName));
      return held(builders.adopt(entry[0]));
    },
    createElementNS(namespace: string | null, qualifiedName: string) {
      receiverOf(this, DOCUMENT_RULE);
      requireArguments(arguments, 2, "createElementNS");
      const space = namespace === null || namespace === undefined ? null : attributeText(namespace);
      const entry = createHostElementNS(space || null, attributeText(qualifiedName));
      return held(builders.adopt(entry[0]));
    },
    createTextNode(data: string) {
      receiverOf(this, DOCUMENT_RULE);
      requireArguments(arguments, 1, "createTextNode");
      const id = createNode("#text");
      const text = attributeText(data);
      setCharacterData(id, text);
      return held(builders.adopt(id));
    },
    createComment(data: string) {
      receiverOf(this, DOCUMENT_RULE);
      requireArguments(arguments, 1, "createComment");
      const id = createNode("#comment");
      setCharacterData(id, attributeText(data));
      return held(builders.adopt(id));
    },
  };
}
