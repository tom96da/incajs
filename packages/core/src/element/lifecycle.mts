// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { holdNode, interfacePrototypes, releaseNode } from "../ffi/index.mts";
import { createIdTable } from "../idTable.mts";
import type { InterfacePrototypes, NodeHandleResult, Placed } from "../ffi/index.mts";
import type { Document, NodeId } from "../types.mts";
import type { HandleNode } from "./handleNode.mts";
import type { Node } from "./nodeTypes.mts";
import type {
  CSSStyleDeclaration,
  DOMStringMap,
  DOMTokenList,
  HTMLCollectionOf,
  Element,
  DocumentFragment,
  NodeListOf,
} from "./types.mts";

/** The lookups every handle uses. */
export interface HandleBuilders {
  /** The handle of the document. */
  document: () => Document;
  /**
   * The handle of a node by id: the live handle, or a new one when none is live. It gives
   * `undefined` for an id the host no longer has.
   * @param id - the native node's id
   */
  node: (id: NodeId) => HandleNode | undefined;
  /**
   * The handle a native built for a node that has no live handle, kept as {@link node} keeps a
   * built one.
   * @param built - what the native gave for the node
   */
  place: (built: NodeHandleResult) => HandleNode;
}

/** The prototypes of the host, read at the first call. */
let stored: InterfacePrototypes | undefined;

/**
 * The prototypes of the interfaces. Core reads them here and never from the globals, so a
 * script that overwrites a global leaves the handles intact.
 * @returns the prototypes by interface name
 */
export function prototypes(): InterfacePrototypes {
  return (stored ??= interfacePrototypes());
}

/** The kind of a handle record: a node kind, or `"window"` for the window. */
export type RecordKind = "element" | "comment" | "text" | "fragment" | "document" | "window";

/** The bit of each record kind, so a receiver rule tests its kinds with one mask. */
const KIND_BITS: Record<RecordKind, number> = {
  element: 1,
  text: 2,
  comment: 4,
  fragment: 8,
  document: 16,
  window: 32,
};

/** The namespace class of an HTML element. */
const NS_HTML = 1;
/** The namespace class of an SVG or MathML element. */
const NS_FOREIGN = 2;
/** The namespace class of an element in any other namespace or in none. */
const NS_OTHER = 4;
/** Every namespace class: the value of a record that is no element. */
const NS_ALL = 7;

/**
 * The state of one handle. The cached members are filled at the first read and kept. The record is
 * reachable only through the brand map entry of its handle.
 */
export interface NodeState {
  kind: RecordKind;
  /** The bit of `kind`. */
  bit: number;
  /** The bit of the namespace class of an element, and all bits for any other record. */
  ns: number;
  classList?: DOMTokenList;
  style?: CSSStyleDeclaration;
  dataset?: DOMStringMap;
  /** The attribute store of an element, owned by `attributes.mts`. */
  attributes?: unknown;
  childNodes?: NodeListOf<Node>;
  children?: HTMLCollectionOf<Element>;
  /** The handler slots by event name, owned by `eventHandlers.mts`. */
  handlers?: Map<string, unknown>;
  /** The last array of each element list member, with the node ids it holds. */
  aria?: Map<string, { ids: readonly number[]; array: readonly Element[] }>;
}

/** The brand map: every handle and event target, with its state record. */
const brand = new WeakMap<object, NodeState>();

/**
 * Records the state of a handle the host built. The kind and the namespace class come from its
 * prototype.
 * @param handle - the new handle
 * @returns the state record of `handle`
 */
export function withState(handle: object): NodeState {
  const all = prototypes();
  const proto = Object.getPrototypeOf(handle);
  let kind: RecordKind = "document";
  let ns = NS_ALL;
  if (proto === all.HTMLElement || Object.getPrototypeOf(proto) === all.HTMLElement) {
    kind = "element";
    ns = NS_HTML;
  } else if (proto === all.Text) kind = "text";
  else if (proto === all.ForeignElement) {
    kind = "element";
    ns = NS_FOREIGN;
  } else if (proto === all.Comment) kind = "comment";
  else if (proto === all.DocumentFragment) kind = "fragment";
  else if (proto === all.Element) {
    kind = "element";
    ns = NS_OTHER;
  } else if (proto === all.Window) kind = "window";
  const state: NodeState = { kind, bit: KIND_BITS[kind], ns };
  brand.set(handle, state);
  return state;
}

/**
 * Reads the state record of a handle.
 * @param value - any value
 * @returns the record, or `undefined` for a value that is no handle
 */
export function stateOf(value: unknown): NodeState | undefined {
  return typeof value === "object" && value !== null ? brand.get(value) : undefined;
}

/** What a member needs of its receiver: the record kinds, the namespace classes and the name. */
export interface Receiver {
  readonly kinds: number;
  readonly ns: number;
  readonly name: string;
}

/** The kinds of the records that are nodes. */
const NODE_KINDS =
  KIND_BITS.element | KIND_BITS.text | KIND_BITS.comment | KIND_BITS.fragment | KIND_BITS.document;

/** The receiver of a `Node` member: any node. */
export const NODE_RULE: Receiver = { kinds: NODE_KINDS, ns: NS_ALL, name: "a Node" };
/** The receiver of a `Text` member: a text node. */
export const TEXT_RULE: Receiver = { kinds: KIND_BITS.text, ns: NS_ALL, name: "a Text" };
/** The receiver of an `Element` member: an element of any namespace. */
export const ELEMENT_RULE: Receiver = { kinds: KIND_BITS.element, ns: NS_ALL, name: "an Element" };
/** The receiver of an `HTMLElement` member: an element of the HTML namespace. */
export const HTML_ELEMENT_RULE: Receiver = {
  kinds: KIND_BITS.element,
  ns: NS_HTML,
  name: "an HTMLElement",
};
/** The receiver of a shared element member: an HTML, SVG or MathML element. */
export const HTML_OR_SVG_RULE: Receiver = {
  kinds: KIND_BITS.element,
  ns: NS_HTML | NS_FOREIGN,
  name: "an HTML, SVG or MathML element",
};
/** The receiver of a `ParentNode` member: an element, a fragment or the document. */
export const PARENT_NODE_RULE: Receiver = {
  kinds: KIND_BITS.element | KIND_BITS.fragment | KIND_BITS.document,
  ns: NS_ALL,
  name: "an Element, Document or DocumentFragment",
};
/** The receiver of a sibling member: an element, a text node or a comment. */
export const NON_DOCUMENT_CHILD_RULE: Receiver = {
  kinds: KIND_BITS.element | KIND_BITS.text | KIND_BITS.comment,
  ns: NS_ALL,
  name: "an Element or CharacterData",
};
/** The receiver of a `Document` member: the document. */
export const DOCUMENT_RULE: Receiver = {
  kinds: KIND_BITS.document,
  ns: NS_ALL,
  name: "a Document",
};
/** The receiver of a listener method: any node or the window. */
export const EVENT_TARGET_RULE: Receiver = {
  kinds: NODE_KINDS | KIND_BITS.window,
  ns: NS_ALL,
  name: "an EventTarget",
};
/** The receiver of the handler properties of `Window.prototype`: the window. */
export const WINDOW_RULE: Receiver = {
  kinds: KIND_BITS.window,
  ns: NS_ALL,
  name: "a Window",
};

/**
 * Builds the error of a wrong receiver.
 * @param name - the interface the receiver is not, with its article, such as `an AbortSignal`
 * @returns the `TypeError`
 */
export function receiverError(name: string): TypeError {
  return new TypeError(`the receiver is not ${name}. call the method on an instance`);
}

/**
 * Checks the receiver of a member.
 * @param value - the receiver, `this` of the member
 * @param rule - the rule of the interface the member belongs to
 * @returns the state record of `value`
 * @throws {TypeError} when `value` is no handle of the interface
 */
export function receiverOf(value: unknown, rule: Receiver): NodeState {
  const state = typeof value === "object" && value !== null ? brand.get(value) : undefined;
  if (state === undefined || (rule.kinds & state.bit) === 0 || (rule.ns & state.ns) === 0) {
    throw receiverError(rule.name);
  }
  return state;
}

/**
 * Checks the receiver of a member like {@link receiverOf} and gives the receiver itself.
 * @param value - the receiver, `this` of the member
 * @param rule - the rule of the interface the member belongs to
 * @returns `value`, as the handle type `T`
 * @throws {TypeError} when `value` is no handle of the interface
 */
export function receiverNode<T extends HandleNode = HandleNode>(value: unknown, rule: Receiver): T {
  receiverOf(value, rule);
  return value as T;
}

/**
 * Whether `value` is a node handle.
 * @param value - the value to check
 * @returns `true` for an element, a comment, a text handle, a fragment or the document
 */
export function isNode(value: unknown): value is HandleNode {
  const state = stateOf(value);
  return state !== undefined && state.kind !== "window";
}

/** The handle of each connected node. The entry keeps the handle alive. */
const strong = createIdTable<Node>();

/** A weak reference to every live handle, made when the handle is recorded. */
const weak = createIdTable<WeakRef<Node>>();

/**
 * Records `node` under its id, weakly. A handle already recorded under the id is replaced.
 * @param node - the handle to record
 */
export function registerNode(node: Node): void {
  strong.delete(node.__node_id);
  weak.set(node.__node_id, new WeakRef(node));
}

/**
 * The handles each handle keeps alive: the handles of a detached tree below its top. A handle has
 * at most one keeper.
 */
const keeps = new WeakMap<Node, Set<Node>>();

/** The handle that keeps each kept handle. */
const keeperOf = new WeakMap<Node, Node>();

/**
 * Takes `handle` out of the set of its keeper.
 * @param handle - the handle that loses its keeper
 */
function leave(handle: Node): void {
  const keeper = keeperOf.get(handle);
  if (keeper === undefined) return;
  keeps.get(keeper)?.delete(handle);
  keeperOf.delete(handle);
}

/**
 * Lets the handle of the top of a detached tree keep `handle`, which leaves its old keeper.
 * @param top - the handle of the top of the tree
 * @param handle - the handle of a node below it
 */
function keep(top: Node, handle: Node): void {
  leave(handle);
  let set = keeps.get(top);
  if (set === undefined) keeps.set(top, (set = new Set()));
  set.add(handle);
  keeperOf.set(handle, top);
}

/**
 * Makes `handle` strong, which leaves its keeper.
 * @param handle - the handle of a connected node
 */
function connect(handle: Node): void {
  strong.set(handle.__node_id, handle);
  leave(handle);
}

/**
 * Keeps the table in step with an insertion. With a `top` of `null` the nodes are connected and
 * their live handles become strong. Otherwise each live handle loses its strong entry and is kept by
 * the handle of `top`, or by nothing when that handle is gone, so nothing holds the tree and the
 * host frees it at a frame.
 * @param result - where the host left the inserted nodes
 */
export function placed(result: Placed): void {
  const [top, ids] = result;
  for (const id of ids) {
    const handle = nodeOf(id);
    if (handle !== undefined) settle(handle, top);
  }
}

/**
 * Keeps the handle of a node that was built or inserted by where its tree is: strong for a
 * connected node, held for a node with no parent, and otherwise kept by the handle of the top of
 * its tree, or by nothing when that handle is gone.
 * @param handle - the handle of the node
 * @param top - the top of the node's tree, `null` for a connected node
 */
export function settle(handle: Node, top: NodeId | null): void {
  if (top === null) {
    connect(handle);
    return;
  }
  if (top === handle.__node_id) {
    hold(handle);
    return;
  }
  unparent(handle);
  const keeper = nodeOf(top);
  if (keeper === undefined) leave(handle);
  else keep(keeper, handle);
}

/**
 * Makes the handle of a node that has no parent weak, for a node that {@link hold} or the host
 * holds already. It leaves the keeper it had. Every live handle below it loses its strong entry and
 * is kept by `node`'s handle. The release of the node registers on the collection of the handle.
 * @param node - the handle of a node that `removeNode` took out of its parent, or that `hold` holds
 * @param nodeIds - the ids of `node` and every node below it
 */
export function leftHeld(node: Node, nodeIds: readonly NodeId[]): void {
  unparent(node);
  leave(node);
  for (const id of nodeIds) {
    const handle = nodeOf(id);
    if (handle === undefined || handle === node) continue;
    unparent(handle);
    keep(node, handle);
  }
  if (!isHeld(node)) releaseWhenCollected(node);
}

/**
 * Keeps the table in step with the subtrees a host call removed. The handle of the top of a
 * subtree is held until it is collected and keeps the handles below it. When the top has no
 * handle, the handles below become weak and nothing holds the subtree, so the host frees it at
 * the next frame.
 * @param removed - the ids of each removed subtree, the removed node first
 */
export function leftSubtrees(removed: readonly (readonly NodeId[])[]): void {
  for (const ids of removed) {
    const top = nodeOf(ids[0]!);
    if (top === undefined) {
      for (const id of ids) {
        const handle = nodeOf(id);
        if (handle === undefined) continue;
        unparent(handle);
        leave(handle);
      }
      continue;
    }
    hold(top);
    leftHeld(top, ids);
  }
}

/**
 * Drops the strong entry of `node`, which leaves the weak entry it keeps for its life.
 * @param node - the handle of a node that has no parent, or sits below the top of a detached tree
 */
function unparent(node: Node): void {
  strong.delete(node.__node_id);
}

/**
 * Holds `node` until its handle is collected, so the host does not free it at the next frame. A
 * node held already changes nothing.
 * @param node - the handle of a node that has no parent
 */
export function hold(node: Node): void {
  if (isHeld(node)) return;
  holdNode(node.__node_id);
  releaseWhenCollected(node);
}

/**
 * Looks up the live handle of a native node of any kind.
 * @param id - the native node's id
 * @returns the handle, or `undefined` when none is live
 */
export function nodeOf(id: NodeId): HandleNode | undefined {
  return (strong.get(id) ?? weak.get(id)?.deref()) as HandleNode | undefined;
}

/** The content handle of each template handle. */
const contents = new WeakMap<Element, DocumentFragment>();

/**
 * The template handle of each content handle. The entry keeps the template reachable while its
 * content is, so the host holds both nodes as long as either handle is.
 */
const owners = new WeakMap<DocumentFragment, Element>();

/**
 * Reads the content handle of a template that already has one.
 * @param node - any node handle
 * @returns the stored content, or `undefined`
 */
export function existingContent(node: HandleNode): DocumentFragment | undefined {
  return node.kind === "element" ? contents.get(node) : undefined;
}

/**
 * Links a template handle and its content handle both ways.
 * @param template - the template handle
 * @param content - its content handle
 */
export function storeContent(template: Element, content: DocumentFragment): void {
  contents.set(template, content);
  owners.set(content, template);
}

const removed = new WeakSet<Node>();

/**
 * Whether `node` left the tree for good, removed or freed. A removed node stays in the host and
 * its listeners are gone.
 * @param node - the handle to check
 * @returns `true` after {@link markRemoved} reached `node`, or when the host freed it
 */
export function isRemoved(node: Node): boolean {
  return removed.has(node) || isDestroyed(node);
}

/**
 * Records that the nodes of a removed subtree left the tree. An id with no live handle is
 * skipped.
 * @param nodeIds - the ids of the removed node and every node below it
 */
export function markRemoved(nodeIds: readonly NodeId[]): void {
  for (const id of nodeIds) {
    const node = nodeOf(id);
    if (node) removed.add(node);
  }
}

/**
 * Whether the host freed `node` with its subtree.
 * @param node - the handle to check
 * @returns `true` when no table holds `node` under its id
 */
export function isDestroyed(node: Node): boolean {
  return nodeOf(node.__node_id) !== node;
}

/**
 * Drops the table entries of the nodes the host freed. The ids already list every node of a freed
 * subtree.
 * @param nodeIds - ids of nodes the host freed, subtrees included
 * @internal
 */
export function markFreed(nodeIds: readonly NodeId[]): void {
  for (const id of nodeIds) {
    strong.delete(id);
    weak.delete(id);
  }
}

/**
 * Releases the hold of a node whose handle was collected. A node destroyed
 * already is unknown to the host and the call does nothing.
 */
const released = new FinalizationRegistry<NodeId>((id) => releaseNode(id));

const held = new WeakSet<Node>();

/**
 * Whether {@link releaseWhenCollected} already covers `handle`.
 * @param handle - the handle to check
 * @returns `true` after `releaseWhenCollected(handle)`
 * @internal
 */
export function isHeld(handle: Node): boolean {
  return held.has(handle);
}

/**
 * Releases the hold of `handle`'s node once the handle is collected.
 * @param handle - the handle of a node held with `holdNode`
 * @internal
 */
export function releaseWhenCollected(handle: Node): void {
  held.add(handle);
  released.register(handle, handle.__node_id);
}
