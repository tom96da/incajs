// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import type { CSSStyleDeclaration, DOMTokenList, ValidityState } from "../element/types.mts";
import type { EventLike } from "../types.mts";

/**
 * Stable id of a node in the native retained tree. The handle of a node carries it, and every node
 * native takes or gives it.
 */
export type NodeId = number;

/**
 * Id assigned to one registered event listener. Managed internally by
 * `addEventListener`/`removeEventListener`/`removeNode`.
 */
export type CallbackId = number;

/**
 * A value `setAttribute`/`setStyle` can take. Any other value raises a catchable
 * exception.
 */
export type AttributeValue = string | number | boolean;

/** Where `scrollIntoView` aligns a node on one axis. */
export type ScrollLogicalPosition = "start" | "center" | "end" | "nearest";

/** How {@link NativeBindings.linkedNode} names the node to reach from a node. */
export type NodeLink = "parent" | "first" | "last" | "previous" | "next";

/** Where `insertNodes` puts its nodes: into the node or next to it. */
export type InsertionPlace =
  | "append"
  | "prepend"
  | "before"
  | "after"
  | "replaceWith"
  | "replaceChildren";

/**
 * The subtrees a call left without a parent: one array for each such node, with the ids of its
 * subtree in pre-order and the node first.
 */
export type RemovedSubtrees = NodeId[][];

/** The context {@link NativeBindings.insertMarkup} parses markup in, besides HTML. */
export type MarkupNamespace = "svg" | "mathml";

/** The first and the last node that {@link NativeBindings.insertMarkup} or `insertCopies` inserted. */
export type NodeRange = [first: NodeId, last: NodeId];

/** The namespace of the elements `createElement()` makes. */
export const HTML_NAMESPACE = "http://www.w3.org/1999/xhtml";

/**
 * The name of an element. A string is the tag of an HTML element: it is the local name, and its
 * ASCII upper case is the `tagName`. A tuple holds the four name parts of
 * `createElementNS`.
 */
export type ElementName =
  | string
  | [localName: string, namespaceURI: string | null, prefix: string | null, tagName: string];

/**
 * The last drawn box of a node in window logical pixels. `border` is one uniform width. `scrollX`
 * and `scrollY` are the positive scroll offset the parent applied to the box, and `gutterWidth`
 * and `gutterHeight` are the strips the scrollbars reserve inside the border.
 */
export type NodeBox = readonly [
  x: number,
  y: number,
  width: number,
  height: number,
  border: number,
  scrollX: number,
  scrollY: number,
  gutterWidth: number,
  gutterHeight: number,
];

/** The scroll offset of a node and its maximum, as of the last drawn frame. */
export type NodeScroll = readonly [left: number, top: number, maxLeft: number, maxTop: number];

/**
 * What a native `nodeHandle` and the natives that make a node return for a node: the handle, the
 * top of its tree and the special element it is. `top` is `null` for a connected node and
 * otherwise the id of the top of its tree, the node's own id when it has no parent.
 */
export type NodeHandleResult = [handle: object, top: NodeId | null, special: "template" | null];

/**
 * Where an insertion left its nodes. `top` is `null` when the parent is connected and otherwise the
 * top of the parent's tree. `ids` lists the nodes whose handles change keeper, every node of each
 * inserted subtree in pre-order.
 */
export type Placed = [top: NodeId | null, ids: NodeId[]];

/** The target that names `window`, as the host gives it. */
export type WindowTargetId = string & { readonly __windowTarget: unique symbol };

/** An `AbortSignal` object that names itself as a target. */
export type SignalTarget = object & { readonly __signalTarget: unique symbol };

/** What a listener or a dispatch names: a node id, the target of `window`, or a signal. */
export type EventTargetId = NodeId | WindowTargetId | SignalTarget;

/** What `__inca_targets__` takes: the targets that have no signal. */
export type HookTarget = NodeId | WindowTargetId;

/**
 * The prototypes of the interfaces that the host holds, by name. `ForeignElement` is the
 * prototype of an SVG or MathML element and no global names it.
 */
export interface InterfacePrototypes {
  EventTarget: object;
  Window: object;
  Node: object;
  CharacterData: object;
  Text: object;
  Comment: object;
  Element: object;
  HTMLElement: object;
  HTMLInputElement: object;
  HTMLTextAreaElement: object;
  ForeignElement: object;
  DocumentFragment: object;
  Document: object;
  HTMLDocument: object;
}

/**
 * The host-injected object every wrapper in this package forwards to. Not part of the public
 * surface.
 */
interface NativeBindings {
  documentNodeId(): NodeId;
  headElement(documentId: NodeId): NodeId | null;
  bodyElement(documentId: NodeId): NodeId | null;
  interfacePrototypes(): InterfacePrototypes;
  createNode(tag: string, data?: string): NodeHandleResult;
  createElement(localName: string): NodeHandleResult;
  createElementNS(namespace: string | null, qualifiedName: string): NodeHandleResult;
  attributeKey(nodeId: NodeId, name: string): string;
  appendChild(parentId: NodeId, nodeId: NodeId): Placed;
  insertBefore(parentId: NodeId, nodeId: NodeId, refId: NodeId | null): Placed;
  removeChild(parentId: NodeId, childId: NodeId): RemovedSubtrees;
  replaceChild(
    parentId: NodeId,
    nodeId: NodeId,
    childId: NodeId,
  ): [placed: Placed, removed: RemovedSubtrees];
  replaceWithText(nodeId: NodeId, text: string): [textId: NodeId | null, removed: RemovedSubtrees];
  insertNodes(
    nodeId: NodeId,
    place: InsertionPlace,
    nodes: (NodeId | string)[],
  ): [textIds: NodeId[], removed: RemovedSubtrees, placed: Placed] | null;
  cloneNode(nodeId: NodeId, deep: boolean): NodeHandleResult;
  nodeHandle(nodeId: NodeId): NodeHandleResult | null;
  windowHandle(): object;
  templateContent(nodeId: NodeId): NodeId | null;
  setInnerHtml(nodeId: NodeId, html: string): RemovedSubtrees;
  setOuterHtml(nodeId: NodeId, html: string): RemovedSubtrees;
  insertAdjacentHtml(nodeId: NodeId, position: string, html: string): void;
  insertMarkup(
    parentId: NodeId,
    refId: NodeId | null,
    markup: string,
    namespace: MarkupNamespace | null,
  ): NodeRange | null;
  insertCopies(
    parentId: NodeId,
    refId: NodeId | null,
    firstId: NodeId,
    lastId: NodeId,
  ): NodeRange | null;
  rootOf(nodeId: NodeId): NodeId;
  compareNodePosition(nodeId: NodeId, otherId: NodeId): number;
  isEqualNode(nodeId: NodeId, otherId: NodeId): boolean;
  setAttribute(nodeId: NodeId, key: string, value: AttributeValue): void;
  getAttribute(nodeId: NodeId, key: string): AttributeValue | null;
  removeAttribute(nodeId: NodeId, key: string): void;
  attributeNames(nodeId: NodeId): string[];
  classList(nodeId: NodeId): DOMTokenList;
  validityState(nodeId: NodeId): ValidityState;
  datasetGet(nodeId: NodeId, key: string): string | undefined;
  datasetSet(nodeId: NodeId, key: string, value: string): void;
  datasetDelete(nodeId: NodeId, key: string): boolean;
  datasetKeys(nodeId: NodeId): string[];
  datasetTarget(): object;
  ariaElements(nodeId: NodeId, attribute: string): NodeId[] | null;
  setAriaElements(nodeId: NodeId, attribute: string, ids: NodeId[] | null): void;
  linkedNode(nodeId: NodeId, link: NodeLink, elementOnly?: boolean): NodeId | null;
  childNodeIds(nodeId: NodeId, elementOnly?: boolean): NodeId[];
  childCount(nodeId: NodeId, elementOnly: boolean): number;
  childAt(nodeId: NodeId, index: number, elementOnly: boolean): NodeId | null;
  namedChild(nodeId: NodeId, name: string): NodeId | null;
  childNames(nodeId: NodeId): string[];
  textContent(nodeId: NodeId): string;
  setCharacterData(nodeId: NodeId, data: string): void;
  splitText(nodeId: NodeId, offset: number): NodeHandleResult;
  closest(nodeId: NodeId, selector: string): NodeId | null;
  querySelector(nodeId: NodeId, selector: string): NodeId | null;
  querySelectorAll(nodeId: NodeId, selector: string): NodeId[];
  setStyle(nodeId: NodeId, key: string, value: AttributeValue): void;
  removeStyle(nodeId: NodeId, key: string): void;
  styleOf(nodeId: NodeId): CSSStyleDeclaration;
  addEventListener(
    target: EventTargetId,
    event: string,
    callback: HostCallback,
    capture?: boolean,
    passive?: boolean,
    signal?: SignalTarget,
  ): CallbackId | null;
  removeEventListener(target: EventTargetId, event: string, callbackId: CallbackId): boolean;
  removeNode(nodeId: NodeId): NodeId[];
  holdNode(nodeId: NodeId): void;
  releaseNode(nodeId: NodeId): void;
  activeElement(documentId: NodeId): NodeId | null;
  layoutOf(nodeId: NodeId): NodeBox | null;
  scrollOf(nodeId: NodeId): NodeScroll | null;
  scrollNode(nodeId: NodeId, left: number | null, top: number | null): void;
  scrollIntoViewNode(
    nodeId: NodeId,
    block: ScrollLogicalPosition,
    inline: ScrollLogicalPosition,
  ): void;
  dispatchEvent(target: EventTargetId, event: EventLike): boolean;
  windowTargetId(): WindowTargetId;
  signalId(value: unknown): number | null;
  click(nodeId: NodeId): void;
}

/** What the host calls: it passes the event object as the first argument. */
export type HostCallback = (...args: unknown[]) => void;

declare global {
  // eslint-disable-next-line no-var
  var __inca_native__: NativeBindings;
  // eslint-disable-next-line no-var
  var __inca_released__: (nodeIds: NodeId[], callbackIds: CallbackId[]) => void;
  // eslint-disable-next-line no-var
  var __inca_targets__: (targets: HookTarget[]) => unknown[];
}

export function native(): NativeBindings {
  return globalThis.__inca_native__;
}
