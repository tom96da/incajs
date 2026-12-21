// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { document } from "../src/document.mts";
import { HANDLER_EVENTS } from "../src/element/eventHandlers.mts";
import { createElementNode } from "../src/element/handle.mts";
import { isHeld, markFreed, registerNode } from "../src/element/lifecycle.mts";
import { HTML_NAMESPACE } from "../src/ffi/types.mts";
import { keep } from "./keep.mts";
import { declareNode, nativeStub, standInNodeHandle } from "./setup.mts";
import "../src/targets.mts";
import type { Element } from "../src/element/types.mts";
import type { HostCallback, NodeHandleResult, NodeLink, Placed } from "../src/ffi/types.mts";

const SVG_NAMESPACE = "http://www.w3.org/2000/svg";

/** The id `nativeStub` gives the document. */
const DOCUMENT = 1;
/** The ids of `html`, `head` and `body`, undeclared and so `div` handles in the stand-in. */
const [HTML, HEAD, BODY] = [2, 3, 4];

let nextCallbackId = 0;
let nextId = 100;
/** The `head`, `body` and active element the host reports for each document. */
let heads = new Map<number, number>();
let bodies = new Map<number, number>();
let actives = new Map<number, number>();
/** The data of each text node or comment. */
let data: Record<number, string> = {};
/** The parent each node reaches through `linkedNode`. */
let parents = new Map<number, number>();
let found: number | null = null;
let foundAll: number[] = [];
/** The first element child the host reports for each node. */
let firstElements = new Map<number, number>();
/** The last element child the host reports for each node. */
let lastElements = new Map<number, number>();
/** The first child of any kind the host reports for each node. */
let firstChildren = new Map<number, number>();
/** The children the host lists for each node. */
let childrenOf = new Map<number, number[]>();

const native = {
  headElement: vi.fn<(documentId: number) => number | null>((id) => heads.get(id) ?? null),
  bodyElement: vi.fn<(documentId: number) => number | null>((id) => bodies.get(id) ?? null),
  activeElement: vi.fn<(documentId: number) => number | null>((id) => actives.get(id) ?? null),
  addEventListener: vi.fn<
    (
      target: number | string,
      event: string,
      callback: HostCallback,
      capture?: boolean,
      passive?: boolean,
    ) => number
  >(() => nextCallbackId++),
  removeEventListener: vi.fn<
    (target: number | string, event: string, callbackId: number) => boolean
  >(() => true),
  dispatchEvent: vi.fn<(target: number | string, event: unknown) => boolean>(() => true),
  createNode: vi.fn<(tag: string, text?: string) => number>((_tag, text) => {
    const id = nextId++;
    if (text !== undefined) data[id] = text;
    return id;
  }),
  createElement: vi.fn<(localName: string) => [number, string]>((localName) => [
    nextId++,
    localName.toLowerCase(),
  ]),
  createElementNS: vi.fn<
    (
      namespace: string | null,
      qualifiedName: string,
    ) => [number, string, string | null, string | null, string]
  >((namespace, qualifiedName) => [nextId++, qualifiedName, namespace, null, qualifiedName]),
  nodeHandle: vi.fn<(nodeId: number) => NodeHandleResult | null>((id) => standInNodeHandle(id)),
  setAttribute: vi.fn<(nodeId: number, key: string, value: unknown) => void>(),
  getAttribute: vi.fn<(nodeId: number, key: string) => unknown>(() => null),
  setCharacterData: vi.fn<(nodeId: number, text: string) => void>((nodeId, text) => {
    data[nodeId] = text;
  }),
  setStyle: vi.fn<() => void>(),
  appendChild: vi.fn<(parentId: number, childId: number) => Placed>(() => [null, []]),
  removeChild: vi.fn<(parentId: number, childId: number) => number[][]>(() => []),
  replaceWithText: vi.fn<(nodeId: number, text: string) => [number | null, number[][]]>(() => [
    nextId++,
    [],
  ]),
  holdNode: vi.fn<(nodeId: number) => void>(),
  releaseNode: vi.fn<(nodeId: number) => void>(),
  textContent: vi.fn<(nodeId: number) => string>((nodeId) => data[nodeId] ?? "joined"),
  isConnected: vi.fn<(nodeId: number) => boolean>(() => false),
  layoutOf: vi.fn<() => null>(() => null),
  cloneNode: vi.fn<(nodeId: number, deep: boolean) => NodeHandleResult>(),
  /** Every parent the test sets is a fragment or the document, so none is an element. */
  linkedNode: vi.fn<(nodeId: number, link: NodeLink, elementOnly?: boolean) => number | null>(
    (nodeId, link, elementOnly) => {
      if (link === "first")
        return (elementOnly ? firstElements : firstChildren).get(nodeId) ?? null;
      if (link === "last" && elementOnly) return lastElements.get(nodeId) ?? null;
      return link === "parent" && !elementOnly ? (parents.get(nodeId) ?? null) : null;
    },
  ),
  childNodeIds: vi.fn<(nodeId: number) => number[]>((nodeId) => childrenOf.get(nodeId) ?? []),
  childCount: vi.fn<(nodeId: number) => number>((nodeId) => childrenOf.get(nodeId)?.length ?? 0),
  childAt: vi.fn<(nodeId: number, index: number) => number | null>(
    (nodeId, index) => childrenOf.get(nodeId)?.[index] ?? null,
  ),
  attributeNames: vi.fn<(nodeId: number) => string[]>(() => []),
  querySelector: vi.fn<(nodeId: number, selector: string) => number | null>(() => found),
  querySelectorAll: vi.fn<(nodeId: number, selector: string) => number[]>(() => foundAll),
};

beforeEach(() => {
  vi.clearAllMocks();
  nextCallbackId = 0;
  nextId = 100;
  heads = new Map();
  bodies = new Map();
  actives = new Map();
  data = {};
  parents = new Map();
  found = null;
  foundAll = [];
  firstElements = new Map();
  lastElements = new Map();
  firstChildren = new Map();
  childrenOf = new Map();
  vi.stubGlobal("__inca_native__", nativeStub(native as never));
});

afterEach(() => {
  markFreed([HTML, HEAD, BODY, 5, ...Array.from({ length: nextId - 100 }, (_, i) => 100 + i)]);
});

const elementOfId5 = { __node_id: 5, kind: "element" } as unknown as Element;

describe("document", () => {
  it("is an instance of Document", () => {
    expect(document).toBeInstanceOf(Document);
  });

  it.each<[string, [number, number][], Element | null]>([
    ["the element the host names", [[DOCUMENT, 5]], elementOfId5],
    ["null where the host names none", [], null],
  ])("reads %s as activeElement", (_name, entries, expected) => {
    registerNode(elementOfId5);
    actives = new Map(entries);

    expect(document.activeElement).toBe(expected);
    expect(native.activeElement).toHaveBeenCalledExactlyOnceWith(DOCUMENT);
  });

  it("builds the handle of an active element that had none", () => {
    actives.set(DOCUMENT, 999);

    expect(document.activeElement?.__node_id).toBe(999);
    markFreed([999]);
  });

  it("registers a listener on the document node", () => {
    document.addEventListener("keydown", vi.fn<() => void>());

    expect(native.addEventListener).toHaveBeenCalledExactlyOnceWith(
      DOCUMENT,
      "keydown",
      expect.any(Function),
      false,
      undefined,
      undefined,
    );
  });

  it("removes a listener from the document node", () => {
    const listener = vi.fn<() => void>();
    document.addEventListener("keydown", listener);
    const callbackId = native.addEventListener.mock.results[0]!.value;

    document.removeEventListener("keydown", listener);

    expect(native.removeEventListener).toHaveBeenCalledExactlyOnceWith(
      DOCUMENT,
      "keydown",
      callbackId,
    );
  });

  it("dispatches at the document node", () => {
    const event = new Event("x");

    document.dispatchEvent(event);

    expect(native.dispatchEvent).toHaveBeenCalledExactlyOnceWith(DOCUMENT, event);
  });

  it("carries every HANDLER_EVENTS property", () => {
    const missing = HANDLER_EVENTS.filter((event) => !(`on${event}` in document));

    expect(missing).toEqual([]);
  });

  it("runs an onkeydown handler as a listener of the document", () => {
    const keys: unknown[] = [];

    document.onkeydown = function (this: unknown, event: { key: string }) {
      keys.push(this, event.key);
    };
    native.addEventListener.mock.calls[0]![2]({ key: "a", currentTarget: document });

    expect(native.addEventListener).toHaveBeenCalledExactlyOnceWith(
      DOCUMENT,
      "keydown",
      expect.any(Function),
      false,
      undefined,
      undefined,
    );
    expect(keys[0]).toBe(document);
    expect(keys[1]).toBe("a");
  });
});

describe("the tree accessors of document", () => {
  beforeEach(() => {
    firstElements.set(DOCUMENT, HTML);
    heads.set(DOCUMENT, HEAD);
    bodies.set(DOCUMENT, BODY);
  });

  it.each([
    ["documentElement", HTML],
    ["scrollingElement", HTML],
    ["head", HEAD],
    ["body", BODY],
  ] as const)("reads %s as one handle of the node the host names", (member, id) => {
    const first = document[member];

    expect(first?.__node_id).toBe(id);
    expect(document[member]).toBe(first);
  });

  it.each(["documentElement", "scrollingElement"] as const)(
    "reads null as %s once html is gone",
    (member) => {
      firstElements.delete(DOCUMENT);

      expect(document[member]).toBeNull();
    },
  );

  it.each(["head", "body"] as const)("reads null as %s where the host names none", (member) => {
    heads.clear();
    bodies.clear();

    expect(document[member]).toBeNull();
  });

  it("throws at an assignment to body and keeps body", () => {
    const body = document.body;

    expect(() => {
      (document as { body: unknown }).body = createElementNode("body");
    }).toThrow(TypeError);
    expect(document.body).toBe(body);
  });
});

describe("node members", () => {
  it("reads 9 as nodeType", () => {
    expect(document.nodeType).toBe(9);
  });

  it('reads "#document" as nodeName', () => {
    expect(document.nodeName).toBe("#document");
  });

  it("reads null as ownerDocument", () => {
    expect(document.ownerDocument).toBeNull();
  });

  it("reads null as textContent", () => {
    expect(document.textContent).toBeNull();
  });

  it("ignores an assignment to textContent", () => {
    document.textContent = "x";

    expect(native.setAttribute).not.toHaveBeenCalled();
    expect(native.createNode).not.toHaveBeenCalled();
  });

  it("reads null as nodeValue", () => {
    expect(document.nodeValue).toBeNull();
  });

  it("ignores an assignment to nodeValue", () => {
    document.nodeValue = "x";

    expect(native.setAttribute).not.toHaveBeenCalled();
  });

  it("takes its element out of the host and puts it back", () => {
    firstElements.set(DOCUMENT, HTML);
    const html = document.documentElement!;

    document.removeChild(html);
    document.appendChild(html);

    expect(native.removeChild).toHaveBeenCalledExactlyOnceWith(DOCUMENT, HTML);
    expect(native.appendChild).toHaveBeenCalledExactlyOnceWith(DOCUMENT, HTML);
  });
});

describe("createElement", () => {
  it("passes the name as given to the host", () => {
    document.createElement("DIV");

    expect(native.createElement).toHaveBeenCalledExactlyOnceWith("DIV");
  });

  it("reads the id and the tag the host answers", () => {
    native.createElement.mockImplementationOnce(() => [77, "span"]);

    const el = document.createElement("DIV");

    expect([el.__node_id, el.tagName, el.nodeName]).toEqual([77, "SPAN", "SPAN"]);
  });

  it("converts the name once", () => {
    let conversions = 0;
    const name = {
      toString: () => {
        conversions++;
        return "div";
      },
    };

    document.createElement(name as never);

    expect(conversions).toBe(1);
  });

  it("passes the error of an invalid name through", () => {
    const error = new DOMException("the element name is not valid", "InvalidCharacterError");
    native.createElement.mockImplementationOnce(() => {
      throw error;
    });

    expect(() => document.createElement("1a")).toThrow(error);
  });
});

describe("the name members of createElement", () => {
  it.each([
    ["svg", ["SVG", "svg"]],
    ["DIV", ["DIV", "div"]],
  ] as const)("reads %s as tagName and localName", (name, expected) => {
    const el = document.createElement(name);

    expect([el.tagName, el.localName, el.namespaceURI, el.prefix]).toEqual([
      ...expected,
      HTML_NAMESPACE,
      null,
    ]);
  });
});

describe("createElementNS", () => {
  it("reads the four members and nodeName the host answers", () => {
    native.createElementNS.mockImplementationOnce(() => [77, "item", SVG_NAMESPACE, "x", "x:item"]);

    const el = document.createElementNS(SVG_NAMESPACE, "x:item");

    expect([
      el.__node_id,
      el.tagName,
      el.nodeName,
      el.localName,
      el.namespaceURI,
      el.prefix,
    ]).toEqual([77, "x:item", "x:item", "item", SVG_NAMESPACE, "x"]);
  });

  it.each([
    ["null", null, null],
    ["undefined", undefined, null],
    ["an empty string", "", null],
    ["a number", 1, "1"],
    ["a string", SVG_NAMESPACE, SVG_NAMESPACE],
  ] as const)("passes %s as the namespace %j to the host", (_name, namespace, passed) => {
    document.createElementNS(namespace as never, "a");

    expect(native.createElementNS).toHaveBeenCalledExactlyOnceWith(passed, "a");
  });

  it("converts the name to a string", () => {
    document.createElementNS(null, undefined as never);

    expect(native.createElementNS).toHaveBeenCalledExactlyOnceWith(null, "undefined");
  });

  it("ignores a third argument", () => {
    (document.createElementNS as (...args: unknown[]) => unknown)(null, "a", "extra");

    expect(native.createElementNS).toHaveBeenCalledExactlyOnceWith(null, "a");
  });

  it.each([
    ["no argument", []],
    ["one argument", [SVG_NAMESPACE]],
  ] as const)("throws a TypeError for %s", (_name, args) => {
    expect(() => (document.createElementNS as (...a: unknown[]) => unknown)(...args)).toThrow(
      TypeError,
    );
  });

  it("passes the error of an invalid name through", () => {
    const error = new DOMException("the element name is not valid", "InvalidCharacterError");
    native.createElementNS.mockImplementationOnce(() => {
      throw error;
    });

    expect(() => document.createElementNS(null, "1a")).toThrow(error);
  });

  it("holds the element until its handle is collected", () => {
    const el = document.createElementNS(SVG_NAMESPACE, "svg");

    expect(isHeld(el)).toBe(true);
  });
});

describe("created nodes", () => {
  it.each([
    ["element", () => document.createElement("div")],
    ["text node", () => document.createTextNode("t")],
    ["comment", () => document.createComment("c")],
    ["fragment", () => document.createDocumentFragment()],
  ] as const)("holds the %s until its handle is collected", (_name, create) => {
    const node = create();

    expect(native.holdNode).toHaveBeenCalledWith(node.__node_id);
    expect(isHeld(node)).toBe(true);
  });

  it.each([
    ["createElement", () => document.createElement("div"), native.createElement],
    [
      "createElementNS",
      () => document.createElementNS(SVG_NAMESPACE, "svg"),
      native.createElementNS,
    ],
    ["createDocumentFragment", () => document.createDocumentFragment(), native.createNode],
  ] as const)("%s makes one creating call and no nodeHandle call", (_name, create, creating) => {
    create();

    expect([creating.mock.calls.length, native.nodeHandle.mock.calls.length]).toEqual([1, 0]);
  });

  it.each([
    ["createTextNode", () => document.createTextNode("t"), "#text", "t"],
    ["createComment", () => document.createComment("c"), "#comment", "c"],
  ] as const)(
    "%s passes the data to its one createNode call and makes no other call for the node",
    (_name, create, tag, data) => {
      create();

      expect([
        native.createNode.mock.calls,
        native.setCharacterData.mock.calls.length,
        native.nodeHandle.mock.calls.length,
      ]).toEqual([[[tag, data]], 0, 0]);
    },
  );

  it.each([
    ["createElement", () => document.createElement(...([] as unknown as [string]))],
    ["createTextNode", () => document.createTextNode(...([] as unknown as [string]))],
    ["createComment", () => document.createComment(...([] as unknown as [string]))],
  ] as const)("%s without an argument throws a TypeError", (_name, call) => {
    expect(call).toThrow(TypeError);
  });

  it.each([
    [
      "createTextNode(undefined) reads the data undefined",
      () => document.createTextNode(undefined as never),
      "undefined",
    ],
    [
      "createComment(null) reads the data null",
      () => document.createComment(null as never),
      "null",
    ],
  ] as const)("%s as text", (_name, create, expected) => {
    expect(create().nodeValue).toBe(expected);
  });

  it("creates a parentless text node", () => {
    expect(document.createTextNode("t")).toMatchObject({
      kind: "text",
      parentNode: null,
    });
  });

  it("creates a parentless comment", () => {
    expect(document.createComment("c")).toMatchObject({ kind: "comment", parentNode: null });
  });
});

describe("createDocumentFragment", () => {
  it("allocates a native fragment node", () => {
    document.createDocumentFragment();

    expect(native.createNode).toHaveBeenCalledWith("#fragment", undefined);
  });

  it("returns an empty, parentless fragment", () => {
    const fragment = document.createDocumentFragment();

    expect(fragment).toMatchObject({ kind: "fragment", parentNode: null, firstChild: null });
  });

  it.each([
    ["nodeType", 11],
    ["nodeName", "#document-fragment"],
    ["nodeValue", null],
    ["isConnected", false],
    ["ownerDocument", document],
  ] as const)("reads %s of a fragment", (member, value) => {
    expect(document.createDocumentFragment()[member]).toBe(value);
  });

  it("ignores an assignment to nodeValue", () => {
    const fragment = document.createDocumentFragment();

    fragment.nodeValue = "x";

    expect(fragment.nodeValue).toBeNull();
    expect(native.setAttribute).not.toHaveBeenCalled();
  });

  it("has no getElementById", () => {
    expect("getElementById" in document.createDocumentFragment()).toBe(false);
  });

  it("reads the child elements the host lists as children", () => {
    const fragment = document.createDocumentFragment();
    const child = createElementNode("div");
    childrenOf.set(fragment.__node_id, [child.__node_id]);

    expect([...fragment.children].map((node) => node.__node_id)).toEqual(
      [child].map((node) => node.__node_id),
    );
  });

  it("reads the first element child the host names", () => {
    const fragment = document.createDocumentFragment();
    const child = createElementNode("div");
    firstElements.set(fragment.__node_id, child.__node_id);

    expect(fragment.firstElementChild).toBe(child);
  });

  it("reads the last element child the host names", () => {
    const fragment = document.createDocumentFragment();
    const child = createElementNode("div");
    lastElements.set(fragment.__node_id, child.__node_id);

    expect(fragment.lastElementChild).toBe(child);
  });

  it("counts the child elements the host lists", () => {
    const fragment = document.createDocumentFragment();
    childrenOf.set(fragment.__node_id, [keep(createElementNode("a")).__node_id]);

    expect(fragment.childElementCount).toBe(1);
  });

  it("finds an element with querySelector", () => {
    const fragment = document.createDocumentFragment();
    const el = createElementNode("div");
    found = el.__node_id;

    expect(fragment.querySelector("div")).toBe(el);
  });

  it("lists elements with querySelectorAll", () => {
    const fragment = document.createDocumentFragment();
    const el = createElementNode("div");
    foundAll = [el.__node_id];

    expect([...fragment.querySelectorAll("div")].map((node) => node.__node_id)).toEqual(
      [el].map((node) => node.__node_id),
    );
  });

  it("registers a listener on the node of the fragment", () => {
    const fragment = document.createDocumentFragment();

    fragment.addEventListener("click", () => {});

    expect(native.addEventListener.mock.calls[0]![0]).toBe(fragment.__node_id);
  });

  it("reads textContent from the host", () => {
    expect(document.createDocumentFragment().textContent).toBe("joined");
  });

  it("replaces its children with one text node when textContent is assigned", () => {
    const fragment = document.createDocumentFragment();
    fragment.appendChild(createElementNode("div"));

    fragment.textContent = "x";

    expect(native.replaceWithText).toHaveBeenCalledExactlyOnceWith(fragment.__node_id, "x");
  });

  it("ignores a textContent assignment once the host freed it", () => {
    const fragment = document.createDocumentFragment();
    markFreed([fragment.__node_id]);

    fragment.textContent = "x";

    expect(native.setAttribute).not.toHaveBeenCalled();
  });
});

describe("a node inside a fragment", () => {
  const inside = () => {
    const fragment = document.createDocumentFragment();
    const child = createElementNode("div");
    fragment.appendChild(child);
    parents.set(child.__node_id, fragment.__node_id);
    return { fragment, child };
  };

  it("reads the fragment as parentNode", () => {
    const { fragment, child } = inside();

    expect(child.parentNode).toBe(fragment);
  });

  it("has no offsetParent", () => {
    expect(inside().child.offsetParent).toBeNull();
  });

  it("reads null as parentElement", () => {
    expect(inside().child.parentElement).toBeNull();
  });
});

describe("the child members of document", () => {
  it("reads html as children", () => {
    childrenOf.set(DOCUMENT, [HTML]);

    expect([...document.children].map((node) => node.__node_id)).toEqual([HTML]);
  });

  it("reads the first element child the host names", () => {
    firstElements.set(DOCUMENT, HTML);

    expect(document.firstElementChild).toBe(document.documentElement);
  });

  it("reads the last element child the host names", () => {
    lastElements.set(DOCUMENT, HTML);
    firstElements.set(DOCUMENT, HTML);

    expect(document.lastElementChild).toBe(document.documentElement);
  });

  it("counts the child elements the host lists", () => {
    childrenOf.set(DOCUMENT, [HTML]);

    expect(document.childElementCount).toBe(1);
  });
});

describe("queries", () => {
  it("finds the element the host names with querySelector", () => {
    const el = createElementNode("div");
    found = el.__node_id;

    expect(document.querySelector("div")).toBe(el);
    expect(native.querySelector).toHaveBeenCalledExactlyOnceWith(DOCUMENT, "div");
  });

  it("gives null when the host finds nothing", () => {
    expect(document.querySelector("div")).toBeNull();
  });

  it("lists the elements the host names with querySelectorAll", () => {
    const [first, second] = [createElementNode("div"), createElementNode("div")];
    foundAll = [first.__node_id, second.__node_id];

    expect([...document.querySelectorAll("div")].map((node) => node.__node_id)).toEqual(
      [first, second].map((node) => node.__node_id),
    );
    expect(native.querySelectorAll).toHaveBeenCalledExactlyOnceWith(DOCUMENT, "div");
  });

  it.each(["querySelector", "querySelectorAll"] as const)("%s needs an argument", (method) => {
    expect(() => document[method](...([] as unknown as [string]))).toThrow(TypeError);
  });
});

describe("a copy of the document", () => {
  const COPY = 200;
  const CHILD = 201;

  beforeEach(() => {
    declareNode(COPY, { kind: "document" });
    native.cloneNode.mockImplementation(() => standInNodeHandle(COPY));
  });

  it("reads 9 as nodeType and #document as nodeName", () => {
    const copy = document.cloneNode(true);

    expect([copy.nodeType, copy.nodeName]).toEqual([9, "#document"]);
  });

  it("has the prototype of document and is a new object", () => {
    const copy = document.cloneNode(true);

    expect([
      Object.getPrototypeOf(copy) === Object.getPrototypeOf(document),
      copy === document,
    ]).toEqual([true, false]);
  });

  it("holds the copies of the children of the document", () => {
    childrenOf.set(COPY, [CHILD]);

    const copy = document.cloneNode(true);

    expect(Array.from(copy.childNodes)).toEqual([expect.objectContaining({ __node_id: CHILD })]);
  });

  it("asks the host for no descendants without an argument", () => {
    const copy = document.cloneNode();

    expect([native.cloneNode.mock.lastCall, copy.hasChildNodes()]).toEqual([
      [DOCUMENT, false],
      false,
    ]);
  });

  it("holds the copy until its handle is collected", () => {
    expect(isHeld(document.cloneNode(true))).toBe(true);
  });

  it("reads the element child of the copy as documentElement", () => {
    firstElements.set(COPY, CHILD);
    childrenOf.set(COPY, [CHILD]);
    const copy = document.cloneNode(true);

    expect(copy.documentElement).toBe(copy.childNodes[0]);
  });

  it.each([
    ["head", "headElement"],
    ["body", "bodyElement"],
    ["activeElement", "activeElement"],
  ] as const)("passes the id of the copy to the host for %s", (member, call) => {
    const copy = document.cloneNode(true);

    expect(copy[member]).toBeNull();

    expect(native[call]).toHaveBeenCalledExactlyOnceWith(COPY);
  });

  it("reads document as the ownerDocument of a node of the copy", () => {
    childrenOf.set(COPY, [CHILD]);

    const copy = document.cloneNode(true);

    expect(copy.childNodes[0]!.ownerDocument).toBe(document);
  });
});
