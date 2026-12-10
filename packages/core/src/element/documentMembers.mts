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
} from "../ffi/index.mts";
import { attributeText, requireArguments } from "./arguments.mts";
import { receiverOf, DOCUMENT_RULE } from "./lifecycle.mts";
import type { Document, HTMLElementTagNameMap } from "../types.mts";
import type { HandleNode } from "./handleNode.mts";
import type { HandleBuilders } from "./lifecycle.mts";
import type { Comment, DocumentFragment, Element, Text } from "./types.mts";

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
 * Builds the members of `Document`. The creation methods make a host node, which gives its handle,
 * and keep the handle through `builders`.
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
      return builders.place(createNode("#fragment")) as DocumentFragment;
    },
    createElement<K extends keyof HTMLElementTagNameMap>(localName: K) {
      receiverOf(this, DOCUMENT_RULE);
      requireArguments(arguments, 1, "createElement");
      return builders.place(
        createHostElement(attributeText(localName)),
      ) as HTMLElementTagNameMap[K];
    },
    createElementNS(namespace: string | null, qualifiedName: string) {
      receiverOf(this, DOCUMENT_RULE);
      requireArguments(arguments, 2, "createElementNS");
      const space = namespace === null || namespace === undefined ? null : attributeText(namespace);
      return builders.place(
        createHostElementNS(space || null, attributeText(qualifiedName)),
      ) as Element;
    },
    createTextNode(data: string) {
      receiverOf(this, DOCUMENT_RULE);
      requireArguments(arguments, 1, "createTextNode");
      return builders.place(createNode("#text", attributeText(data))) as Text;
    },
    createComment(data: string) {
      receiverOf(this, DOCUMENT_RULE);
      requireArguments(arguments, 1, "createComment");
      return builders.place(createNode("#comment", attributeText(data))) as Comment;
    },
  };
}
