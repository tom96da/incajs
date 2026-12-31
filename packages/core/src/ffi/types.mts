// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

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

/** How the `linkedNode` native names the node to reach from a node. */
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

/** The context the `insertMarkup` native parses markup in, besides HTML. */
export type MarkupNamespace = "svg" | "mathml";

/** The first and the last node that the `insertMarkup` or `insertCopies` native inserted. */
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

/** Where an edit of the options of a `select` left its nodes and what left the tree. */
export type OptionsEdit = [placed: Placed | null, removed: RemovedSubtrees];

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
  HTMLFormElement: object;
  HTMLInputElement: object;
  HTMLTextAreaElement: object;
  HTMLSelectElement: object;
  HTMLOptionElement: object;
  HTMLOptGroupElement: object;
  ForeignElement: object;
  DocumentFragment: object;
  Document: object;
  HTMLDocument: object;
}

/** What the host calls: it passes the event object as the first argument. */
export type HostCallback = (...args: unknown[]) => void;
