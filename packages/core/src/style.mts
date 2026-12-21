// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// The style elements of the stylesheets that built code applies.

import {
  adoptHandle,
  createElementNode,
  createTextNode,
  documentHandle,
} from "./element/handle.mts";
import { nodeOf, settle } from "./element/lifecycle.mts";
import { insert, remove } from "./element/treeOps.mts";
import { native } from "./ffi/native.mts";
import type { Element } from "./element/types.mts";
import type { NodeId } from "./types.mts";

const KEY_ATTRIBUTE = "data-inca-style";

const elements = new Map<string, Element>();
let scanned = false;

/** Gives a style element an earlier evaluation left a handle, and makes it strong with its text. */
function adopt(id: NodeId): Element {
  const el = adoptHandle(id) as Element;
  settle(el, null);
  for (const child of native().childNodeIds(id)) settle(adoptHandle(child), null);
  return el;
}

/** Finds the elements an earlier evaluation of the app left in the tree. */
function scan(): void {
  if (scanned) return;
  for (const id of native().querySelectorAll(
    native().documentNodeId(),
    `style[${KEY_ATTRIBUTE}]`,
  )) {
    elements.set(String(native().getAttribute(id, KEY_ATTRIBUTE)), adopt(id));
  }
  scanned = true;
}

/** Replaces the children of `el` with one text node holding `css`. */
function writeText(el: Element, css: string): void {
  const old = native().childNodeIds(el.__node_id);
  if (css) insert(createTextNode(css), el);
  for (const child of old) {
    const text = nodeOf(child);
    if (text) remove(text);
  }
}

/**
 * Applies a stylesheet. The first call for `key` appends a `style` element to `document.head`,
 * and later calls replace its text.
 * @param key - the identity of the stylesheet
 * @param css - the text of the stylesheet
 * @throws {TypeError} when `key` is new and the document has no `head`
 * @internal
 */
export function updateStyle(key: string, css: string): void {
  scan();
  const known = elements.get(key);
  if (known !== undefined) {
    writeText(known, css);
    return;
  }

  const head = documentHandle().head;
  if (head === null) {
    throw new TypeError("the document has no head. a stylesheet needs document.head");
  }
  const el = createElementNode("style");
  native().setAttribute(el.__node_id, KEY_ATTRIBUTE, key);
  writeText(el, css);
  insert(el, head);
  elements.set(key, el);
}

/**
 * Removes the `style` element of a stylesheet. An unknown `key` does nothing.
 * @param key - the identity given to {@link updateStyle}
 * @internal
 */
export function removeStyle(key: string): void {
  scan();
  const el = elements.get(key);
  if (el === undefined) return;

  remove(el);
  elements.delete(key);
}
