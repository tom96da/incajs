// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { vi } from "vitest";

import { KINDS, declareNode, nativeStub, standInNodeHandle } from "./setup.mts";
import type { HostCallback, Placed } from "../src/ffi/types.mts";
import type { StubNatives } from "./setup.mts";

/** The host object core calls. */
type Native = typeof globalThis.__inca_native__;

/** One node of the fake tree. */
interface FakeNode {
  tag: string;
  parent: number | null;
  children: number[];
  listeners: number[];
  /** The content fragment of a template. */
  content: number | null;
  /** The data of a text node or a comment. */
  data: string | null;
  /** The attributes by name. */
  attrs: Map<string, unknown>;
  /** The inline style props by key. */
  style: Record<string, unknown>;
}

/** What the host keeps for a registration beyond its node. */
export interface Registration {
  event: string;
  capture: boolean;
  passive: boolean;
}

/** The fake host and what a test reads from it. */
export interface FakeHost {
  readonly DOCUMENT: number;
  readonly HTML: number;
  readonly HEAD: number;
  readonly BODY: number;
  /** The nodes by id. */
  readonly nodes: Map<number, FakeNode>;
  /** The nodes `holdNode` keeps. */
  readonly held: Set<number>;
  /** The function the host keeps for each registration. */
  readonly callbacks: Map<number, HostCallback>;
  /** The event and phase of each registration, by the id of its callback. */
  readonly registrations: Map<number, Registration>;
  /** The node `activeElement` reports, or null for the default one. */
  focused: number | null;
  /** The natives, which a test spreads into `nativeStub` after its own mocks. */
  readonly natives: StubNatives;
  /** Spies over the natives a test counts calls of. */
  readonly spies: {
    readonly linkedNode: ReturnType<typeof vi.fn<Native["linkedNode"]>>;
    readonly childNodeIds: ReturnType<typeof vi.fn<Native["childNodeIds"]>>;
    readonly childCount: ReturnType<typeof vi.fn<Native["childCount"]>>;
    readonly childAt: ReturnType<typeof vi.fn<Native["childAt"]>>;
    readonly appendChild: ReturnType<typeof vi.fn<Native["appendChild"]>>;
    readonly replaceChild: ReturnType<typeof vi.fn<Native["replaceChild"]>>;
    readonly removeNode: ReturnType<typeof vi.fn<Native["removeNode"]>>;
    readonly holdNode: ReturnType<typeof vi.fn<Native["holdNode"]>>;
    readonly releaseNode: ReturnType<typeof vi.fn<Native["releaseNode"]>>;
    readonly insertBefore: ReturnType<typeof vi.fn<Native["insertBefore"]>>;
    readonly removeChild: ReturnType<typeof vi.fn<Native["removeChild"]>>;
    readonly cloneNode: ReturnType<typeof vi.fn<Native["cloneNode"]>>;
  };
  /** Creates a node of the fake tree, as the native `createNode` does. */
  create(tag: string): number;
  /** The ids of the nodes with the tag. */
  idsOf(tag: string): number[];
  /** The nodes the next frame frees: no parent, not held and not the document. */
  orphans(): number[];
  /** Frees the orphans with their subtrees, as the host does at a frame. */
  frame(): void;
}

/** The ids of the document, `html`, `head` and `body`, the same in every fake host. */
const DOCUMENT_ID = 1;
const HTML_ID = 2;
const HEAD_ID = 3;
const BODY_ID = 4;

/** Ids stay unique across fake hosts, so a handle collected late frees no node of a later test. */
let nextId = 10;

/**
 * Builds a fake of the host tree with its orphan model: a created node has no parent, `removeNode`
 * holds the node it takes out, and `frame()` frees every parentless node nothing holds with its
 * subtree and reports the freed ids to `__inca_released__`. The tree starts as
 * `#document > html > (head, body)`.
 * @param extra - natives a test replaces
 * @returns the fake, installed as `__inca_native__`
 */
export function installFakeHost(extra: StubNatives = {}): FakeHost {
  const nodes = new Map<number, FakeNode>();
  const held = new Set<number>();
  const freed = new Set<number>();
  const callbacks = new Map<number, HostCallback>();
  const registrations = new Map<number, Registration>();
  const forget = (callbackId: number): void => {
    callbacks.delete(callbackId);
    registrations.delete(callbackId);
  };
  const [DOCUMENT, HTML, HEAD, BODY] = [DOCUMENT_ID, HTML_ID, HEAD_ID, BODY_ID];
  let nextCallbackId = 1;
  let focused: number | null = null;

  const create = (tag: string): number => {
    const id = nextId++;
    nodes.set(id, {
      tag,
      parent: null,
      children: [],
      listeners: [],
      content: null,
      data: null,
      attrs: new Map(),
      style: {},
    });
    declareNode(id, KINDS[tag] ?? { kind: "element", name: tag });
    if (tag === "template") {
      const content = create("#fragment");
      nodes.get(id)!.content = content;
    }
    return id;
  };
  const start = (id: number, tag: string, parent: number | null, children: number[]): void => {
    nodes.set(id, {
      tag,
      parent,
      children,
      listeners: [],
      content: null,
      data: null,
      attrs: new Map(),
      style: {},
    });
    declareNode(id, KINDS[tag] ?? { kind: "element", name: tag });
  };
  start(DOCUMENT, "#document", null, [HTML]);
  start(HTML, "html", DOCUMENT, [HEAD, BODY]);
  start(HEAD, "head", HTML, []);
  start(BODY, "body", HTML, []);

  const nodeOf = (id: number): FakeNode => {
    const node = nodes.get(id);
    if (!node) throw new TypeError(`unknown node id: ${id}`);
    return node;
  };
  const isElement = (id: number): boolean => !nodeOf(id).tag.startsWith("#");
  const siblingsOf = (id: number): number[] => {
    const parent = nodeOf(id).parent;
    return parent === null ? [] : nodeOf(parent).children;
  };
  const nextOf = (id: number): number | null =>
    siblingsOf(id)[siblingsOf(id).indexOf(id) + 1] ?? null;
  const detach = (id: number): void => {
    const node = nodeOf(id);
    if (node.parent === null) return;
    const siblings = nodeOf(node.parent).children;
    siblings.splice(siblings.indexOf(id), 1);
    node.parent = null;
  };
  const connected = (id: number): boolean => {
    for (let at: number | null = id; at !== null; at = nodes.get(at)?.parent ?? null) {
      if (at === DOCUMENT) return true;
    }
    return false;
  };
  /** The top of the tree of `id`: `null` when connected, else the root of its parent chain. */
  const topOf = (id: number): number | null => {
    if (connected(id)) return null;
    let at = id;
    while (nodeOf(at).parent !== null) at = nodeOf(at).parent!;
    return at;
  };
  /** `id` and the nodes below it in pre-order, the content of a template left out. */
  const below = (id: number): number[] => [id, ...nodeOf(id).children.flatMap(below)];
  /** The nodes an insertion of `nodeId` moves, each with whether it is connected now. */
  const connectivity = (nodeId: number): Map<number, boolean> => {
    const node = nodeOf(nodeId);
    const moved = node.tag === "#fragment" ? [...node.children] : [nodeId];
    return new Map(moved.map((id) => [id, node.tag !== "#fragment" && connected(id)]));
  };
  /** Inserts `nodeId`. `wasConnected` is its {@link connectivity} from before the call. */
  const place = (
    parentId: number,
    nodeId: number,
    refId: number | null,
    wasConnected = connectivity(nodeId),
  ): Placed => {
    const parent = nodeOf(parentId);
    if (refId !== null && nodeOf(refId).parent !== parentId) {
      throw new DOMException("not a child", "NotFoundError");
    }
    const ref = refId === nodeId ? nextOf(nodeId) : refId;
    const moved = [...wasConnected.keys()];
    for (const id of moved) detach(id);
    const at = ref === null ? parent.children.length : parent.children.indexOf(ref);
    parent.children.splice(at, 0, ...moved);
    for (const id of moved) nodeOf(id).parent = parentId;
    return [
      topOf(parentId),
      moved.filter((id) => !(wasConnected.get(id) && connected(id))).flatMap(below),
    ];
  };
  const subtree = (id: number): number[] => {
    const node = nodes.get(id);
    if (!node) return [];
    const ids = [id];
    if (node.content !== null) ids.push(...subtree(node.content));
    for (const child of node.children) ids.push(...subtree(child));
    return ids;
  };
  const linked = (id: number, link: string, elementOnly: boolean): number | null => {
    const node = nodeOf(id);
    const wanted = (candidate: number): boolean => !elementOnly || isElement(candidate);
    if (link === "parent") {
      return node.parent !== null && wanted(node.parent) ? node.parent : null;
    }
    if (link === "first") return node.children.find(wanted) ?? null;
    if (link === "last") return [...node.children].reverse().find(wanted) ?? null;
    const siblings = siblingsOf(id);
    const at = siblings.indexOf(id);
    if (link === "next") return siblings.slice(at + 1).find(wanted) ?? null;
    return siblings.slice(0, at).reverse().find(wanted) ?? null;
  };
  /** Whether `id` matches `part`: a tag, `#id` or `tag#id`. */
  const matchesPart = (id: number, part: string): boolean => {
    const [tag, name] = part.split("#");
    const node = nodeOf(id);
    return (
      (tag === "" || node.tag === tag) && (name === undefined || node.attrs.get("id") === name)
    );
  };
  /** Whether `id` matches `selector`, parts joined by ` > `. */
  const matchesSelector = (id: number, selector: string): boolean => {
    let at: number | null = id;
    for (const part of selector.split(" > ").reverse()) {
      if (at === null || !matchesPart(at, part)) return false;
      at = nodeOf(at).parent;
    }
    return true;
  };
  const matching = (id: number, selector: string): number[] =>
    subtree(id).filter((found) => found !== id && matchesSelector(found, selector));

  const copyOf = (original: number, deep: boolean): number => {
    const { tag, content, children, data, attrs } = nodeOf(original);
    const made = create(tag);
    nodeOf(made).data = data;
    nodeOf(made).attrs = new Map(attrs);
    const copyInto = (parent: number, sources: number[]): void => {
      for (const child of sources) place(parent, copyOf(child, deep), null);
    };
    if (content !== null && deep) copyInto(nodeOf(made).content!, nodeOf(content).children);
    if (deep) copyInto(made, children);
    return made;
  };

  const orphans = (): number[] => {
    const contents = new Set([...nodes.values()].map((node) => node.content));
    return [...nodes]
      .filter(
        ([id, node]) =>
          node.parent === null && !held.has(id) && id !== DOCUMENT && !contents.has(id),
      )
      .map(([id]) => id);
  };

  /** The children of a node, a freed node has none. */
  const childrenOf = (id: number, elementOnly: boolean): number[] =>
    (nodes.get(id)?.children ?? []).filter((child) => !elementOnly || isElement(child));
  const spies = {
    appendChild: vi.fn<Native["appendChild"]>((parentId, nodeId) => place(parentId, nodeId, null)),
    replaceChild: vi.fn<Native["replaceChild"]>((parentId, nodeId, childId) => {
      if (nodeOf(childId).parent !== parentId)
        throw new DOMException("not a child", "NotFoundError");
      let ref = nextOf(childId);
      if (ref === nodeId) ref = nextOf(nodeId);
      const wasConnected = connectivity(nodeId);
      detach(childId);
      const placed = place(parentId, nodeId, ref, wasConnected);
      return [placed, nodeOf(childId).parent === null ? [below(childId)] : []];
    }),
    cloneNode: vi.fn<Native["cloneNode"]>((id, deep) => standInNodeHandle(copyOf(id, deep))),
    linkedNode: vi.fn<Native["linkedNode"]>((id, link, elementOnly) =>
      linked(id, link, elementOnly === true),
    ),
    childNodeIds: vi.fn<Native["childNodeIds"]>((id, elementOnly) =>
      nodeOf(id).children.filter((child) => elementOnly !== true || isElement(child)),
    ),
    childCount: vi.fn<Native["childCount"]>(
      (id, elementOnly) => childrenOf(id, elementOnly).length,
    ),
    childAt: vi.fn<Native["childAt"]>(
      (id, index, elementOnly) => childrenOf(id, elementOnly)[index] ?? null,
    ),
    removeNode: vi.fn<Native["removeNode"]>((id) => {
      if (!nodes.has(id)) return [];
      detach(id);
      held.add(id);
      return below(id);
    }),
    holdNode: vi.fn<Native["holdNode"]>((id) => {
      nodeOf(id);
      held.add(id);
    }),
    releaseNode: vi.fn<Native["releaseNode"]>((id) => void held.delete(id)),
    insertBefore: vi.fn<Native["insertBefore"]>((parentId, nodeId, refId) =>
      place(parentId, nodeId, refId),
    ),
    removeChild: vi.fn<Native["removeChild"]>((parentId, childId) => {
      nodeOf(parentId);
      if (!nodes.has(childId)) return [];
      if (nodeOf(childId).parent !== parentId) {
        throw new DOMException("not a child", "NotFoundError");
      }
      detach(childId);
      return [below(childId)];
    }),
  };

  /** The first child of the `html` element of the document `id` whose tag is one of `tags`. */
  const htmlChild = (id: number, tags: string[]): number | null => {
    if (nodeOf(id).tag !== "#document") return null;
    const html = linked(id, "first", true);
    if (html === null || nodeOf(html).tag !== "html") return null;
    return nodeOf(html).children.find((child) => tags.includes(nodeOf(child).tag)) ?? null;
  };

  const natives: StubNatives = {
    documentNodeId: () => DOCUMENT,
    headElement: (id) => htmlChild(id, ["head"]),
    bodyElement: (id) => htmlChild(id, ["body", "frameset"]),
    activeElement: (id) =>
      nodeOf(id).tag === "#document"
        ? (focused ?? htmlChild(id, ["body", "frameset"]) ?? linked(id, "first", true))
        : null,
    createNode(tag, data) {
      const id = create(tag);
      if (data !== undefined) nodeOf(id).data = data;
      return id;
    },
    createElement: (name) => [create(name), name],
    createElementNS: (namespace, name) => [create(name), name, namespace, null, name],
    // An id the test never created gets a handle too, as a test adopts a handle by any id.
    nodeHandle: (id) =>
      freed.has(id) ? null : standInNodeHandle(id, nodes.has(id) ? topOf(id) : id),
    templateContent: (id) => nodeOf(id).content,
    appendChild: spies.appendChild,
    removeChild: spies.removeChild,
    replaceChild: spies.replaceChild,
    replaceWithText(id, text) {
      const old = [...nodeOf(id).children];
      const textId = text === "" ? null : create("#text");
      if (textId !== null) {
        nodeOf(textId).data = text;
        place(id, textId, null);
      }
      for (const child of old) detach(child);
      return [textId, old.map((child) => below(child))];
    },
    rootOf(id) {
      let at = id;
      while (nodeOf(at).parent !== null) at = nodeOf(at).parent!;
      return at;
    },
    closest(id, tag) {
      for (let at: number | null = id; at !== null; at = nodeOf(at).parent) {
        if (nodeOf(at).tag === tag) return at;
      }
      return null;
    },
    querySelector: (id, selector) => matching(id, selector)[0] ?? null,
    querySelectorAll: (id, selector) => matching(id, selector),
    addEventListener(id, event, callback, capture = false, passive = false) {
      const callbackId = nextCallbackId++;
      nodeOf(id as number).listeners.push(callbackId);
      // A node entry is weak, as the host's callback table keeps it.
      const weak = new WeakRef(callback);
      callbacks.set(callbackId, (...args) => weak.deref()?.(...args));
      registrations.set(callbackId, { event, capture, passive });
      return callbackId;
    },
    removeEventListener(id, _event, callbackId) {
      const listeners = nodeOf(id as number).listeners;
      const at = listeners.indexOf(callbackId);
      if (at !== -1) listeners.splice(at, 1);
      forget(callbackId);
      return at !== -1;
    },
    attributeNames: (id) => [...nodeOf(id).attrs.keys()],
    layoutOf: () => null,
    scrollOf: () => null,
    getAttribute: (id, key) => (nodeOf(id).attrs.get(key) ?? null) as never,
    setAttribute: (id, key, value) => void nodeOf(id).attrs.set(key, value),
    textContent: (id) => nodeOf(id).data ?? "",
    setCharacterData(id, data) {
      nodeOf(id).data = data;
    },
    removeAttribute: (id, key) => void nodeOf(id).attrs.delete(key),
    setStyle: (id, key, value) => void (nodeOf(id).style[key] = value),
    removeStyle: (id, key) => {
      delete nodeOf(id).style[key];
    },
    splitText(id) {
      const tail = create("#text");
      const node = nodeOf(id);
      if (node.parent !== null) place(node.parent, tail, nextOf(id));
      return standInNodeHandle(tail, topOf(tail));
    },
    cloneNode: spies.cloneNode,
    linkedNode: spies.linkedNode,
    childNodeIds: spies.childNodeIds,
    childCount: spies.childCount,
    childAt: spies.childAt,
    removeNode: spies.removeNode,
    holdNode: spies.holdNode,
    releaseNode: spies.releaseNode,
    insertBefore: spies.insertBefore,
  };
  vi.stubGlobal("__inca_native__", nativeStub({ ...natives, ...extra }));

  return {
    DOCUMENT,
    HTML,
    HEAD,
    BODY,
    nodes,
    held,
    callbacks,
    registrations,
    get focused() {
      return focused;
    },
    set focused(id: number | null) {
      focused = id;
    },
    natives,
    spies,
    create,
    idsOf: (tag) => [...nodes].filter(([, node]) => node.tag === tag).map(([id]) => id),
    orphans,
    frame() {
      const freedIds: number[] = [];
      const listeners: number[] = [];
      for (const id of orphans()) {
        if (!nodes.has(id)) continue;
        for (const gone of subtree(id)) {
          listeners.push(...nodeOf(gone).listeners);
          for (const callbackId of nodeOf(gone).listeners) forget(callbackId);
          nodes.delete(gone);
          held.delete(gone);
          freed.add(gone);
          freedIds.push(gone);
        }
      }
      if (freedIds.length > 0) globalThis.__inca_released__(freedIds, listeners);
    },
  };
}
