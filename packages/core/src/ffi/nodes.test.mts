// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  appendChild,
  childAt,
  childCount,
  childNames,
  childNodeIds,
  cloneNode,
  compareNodePosition,
  createElementNS,
  insertAdjacentHtml,
  insertBefore,
  insertNodes,
  interfacePrototypes,
  isEqualNode,
  linkedNode,
  namedChild,
  nodeHandle,
  queryNode,
  queryNodes,
  removeChild,
  removeNode,
  replaceChild,
  replaceWithText,
  rootOf,
  setCharacterData,
  setInnerHtml,
  setOuterHtml,
  splitText,
  templateContent,
  textContent,
  windowHandle,
} from "./nodes.mts";
import type {
  InsertionPlace,
  InterfacePrototypes,
  NodeHandleResult,
  NodeLink,
  Placed,
} from "./native.mts";

type Native = typeof globalThis.__inca_native__;

const native: Pick<
  Native,
  | "interfacePrototypes"
  | "windowHandle"
  | "createElementNS"
  | "appendChild"
  | "insertBefore"
  | "removeChild"
  | "replaceChild"
  | "replaceWithText"
  | "insertNodes"
  | "cloneNode"
  | "nodeHandle"
  | "rootOf"
  | "compareNodePosition"
  | "isEqualNode"
  | "removeNode"
  | "templateContent"
  | "setInnerHtml"
  | "setOuterHtml"
  | "insertAdjacentHtml"
  | "querySelector"
  | "querySelectorAll"
  | "linkedNode"
  | "childNodeIds"
  | "childCount"
  | "childAt"
  | "namedChild"
  | "childNames"
  | "textContent"
  | "setCharacterData"
  | "splitText"
> = {
  interfacePrototypes: vi.fn<() => InterfacePrototypes>(),
  windowHandle: vi.fn<() => object>(),
  createElementNS: vi.fn<(namespace: string | null, qualifiedName: string) => NodeHandleResult>(
    () => [{}, 1, null],
  ),
  appendChild: vi.fn<(parentId: number, childId: number) => Placed>(() => [null, []]),
  insertBefore: vi.fn<(parentId: number, childId: number, refId: number | null) => Placed>(() => [
    null,
    [],
  ]),
  removeChild: vi.fn<(parentId: number, childId: number) => number[][]>(() => []),
  replaceChild: vi.fn<(parentId: number, nodeId: number, childId: number) => [Placed, number[][]]>(
    () => [[null, []], []],
  ),
  replaceWithText: vi.fn<(nodeId: number, text: string) => [number | null, number[][]]>(() => [
    null,
    [],
  ]),
  insertNodes: vi.fn<
    (
      nodeId: number,
      place: InsertionPlace,
      nodes: (number | string)[],
    ) => [number[], number[][], Placed] | null
  >(() => null),
  cloneNode: vi.fn<(nodeId: number, deep: boolean) => NodeHandleResult>(() => [{}, 1, null]),
  nodeHandle: vi.fn<(nodeId: number) => ReturnType<typeof nodeHandle>>(() => null),
  rootOf: vi.fn<(nodeId: number) => number>((nodeId) => nodeId),
  compareNodePosition: vi.fn<(nodeId: number, otherId: number) => number>(() => 0),
  isEqualNode: vi.fn<(nodeId: number, otherId: number) => boolean>(() => false),
  removeNode: vi.fn<(nodeId: number) => [number[], number[]]>(() => [[], []]),
  templateContent: vi.fn<(nodeId: number) => number | null>(() => null),
  setInnerHtml: vi.fn<(nodeId: number, html: string) => number[][]>(() => []),
  setOuterHtml: vi.fn<(nodeId: number, html: string) => number[][]>(() => []),
  insertAdjacentHtml: vi.fn<(nodeId: number, position: string, html: string) => void>(),
  querySelector: vi.fn<(nodeId: number, selector: string) => number | null>(() => null),
  querySelectorAll: vi.fn<(nodeId: number, selector: string) => number[]>(() => []),
  linkedNode: vi.fn<(nodeId: number, link: NodeLink, elementOnly?: boolean) => number | null>(
    () => null,
  ),
  childNodeIds: vi.fn<(nodeId: number, elementOnly?: boolean) => number[]>(() => []),
  childCount: vi.fn<(nodeId: number, elementOnly: boolean) => number>(() => 0),
  childAt: vi.fn<(nodeId: number, index: number, elementOnly: boolean) => number | null>(
    () => null,
  ),
  namedChild: vi.fn<(nodeId: number, name: string) => number | null>(() => null),
  childNames: vi.fn<(nodeId: number) => string[]>(() => []),
  textContent: vi.fn<(nodeId: number) => string>(() => ""),
  setCharacterData: vi.fn<(nodeId: number, data: string) => void>(),
  splitText: vi.fn<(nodeId: number, offset: number) => NodeHandleResult>(() => [{}, 1, null]),
};

beforeEach(() => {
  vi.clearAllMocks();
  vi.stubGlobal("__inca_native__", native as unknown as Native);
});

describe("wrapper functions forward to __inca_native__", () => {
  it("appendChild", () => {
    vi.mocked(native.appendChild).mockReturnValueOnce([4, [2]]);
    expect(appendChild(1, 2)).toEqual([4, [2]]);
    expect(native.appendChild).toHaveBeenCalledWith(1, 2);
  });

  it("insertBefore", () => {
    vi.mocked(native.insertBefore).mockReturnValueOnce([null, [2]]);
    expect(insertBefore(1, 2, 3)).toEqual([null, [2]]);
    expect(native.insertBefore).toHaveBeenCalledWith(1, 2, 3);
  });

  it("replaceChild", () => {
    vi.mocked(native.replaceChild).mockReturnValueOnce([[null, [2]], [[3, 4]]]);
    expect(replaceChild(1, 2, 3)).toEqual([[null, [2]], [[3, 4]]]);
    expect(native.replaceChild).toHaveBeenCalledWith(1, 2, 3);
  });

  it("replaceWithText", () => {
    vi.mocked(native.replaceWithText).mockReturnValueOnce([5, [[2, 3]]]);
    expect(replaceWithText(1, "x")).toEqual([5, [[2, 3]]]);
    expect(native.replaceWithText).toHaveBeenCalledWith(1, "x");
  });

  it("interfacePrototypes", () => {
    const prototypes = { Node: {} };
    vi.mocked(native.interfacePrototypes).mockReturnValueOnce(prototypes as never);
    expect(interfacePrototypes()).toBe(prototypes);
    expect(native.interfacePrototypes).toHaveBeenCalledWith();
  });

  it("windowHandle", () => {
    const handle = {};
    vi.mocked(native.windowHandle).mockReturnValueOnce(handle);
    expect(windowHandle()).toBe(handle);
    expect(native.windowHandle).toHaveBeenCalledWith();
  });

  it("createElementNS", () => {
    const result: NodeHandleResult = [{}, 1, null];
    vi.mocked(native.createElementNS).mockReturnValueOnce(result);
    expect(createElementNS("urn:x", "x:Y")).toBe(result);
    expect(native.createElementNS).toHaveBeenCalledWith("urn:x", "x:Y");
  });

  it("nodeHandle", () => {
    const result: ReturnType<typeof nodeHandle> = [{}, null, "template"];
    vi.mocked(native.nodeHandle).mockReturnValueOnce(result);
    expect(nodeHandle(7)).toBe(result);
    expect(native.nodeHandle).toHaveBeenCalledWith(7);
  });

  it("cloneNode", () => {
    const result: NodeHandleResult = [{}, 1, null];
    vi.mocked(native.cloneNode).mockReturnValueOnce(result);
    expect(cloneNode(1, true)).toBe(result);
    expect(native.cloneNode).toHaveBeenCalledWith(1, true);
  });

  it("setInnerHtml", () => {
    vi.mocked(native.setInnerHtml).mockReturnValueOnce([[3, 4]]);
    expect(setInnerHtml(1, "<b>")).toEqual([[3, 4]]);
    expect(native.setInnerHtml).toHaveBeenCalledWith(1, "<b>");
  });

  it("setOuterHtml", () => {
    vi.mocked(native.setOuterHtml).mockReturnValueOnce([[1, 2]]);
    expect(setOuterHtml(1, "<b>")).toEqual([[1, 2]]);
    expect(native.setOuterHtml).toHaveBeenCalledWith(1, "<b>");
  });

  it("insertAdjacentHtml", () => {
    expect(insertAdjacentHtml(1, "afterend", "<b>")).toBeUndefined();
    expect(native.insertAdjacentHtml).toHaveBeenCalledWith(1, "afterend", "<b>");
  });

  it("rootOf", () => {
    vi.mocked(native.rootOf).mockReturnValueOnce(9);
    expect(rootOf(1)).toBe(9);
    expect(native.rootOf).toHaveBeenCalledWith(1);
  });

  it("compareNodePosition", () => {
    vi.mocked(native.compareNodePosition).mockReturnValueOnce(20);
    expect(compareNodePosition(1, 2)).toBe(20);
    expect(native.compareNodePosition).toHaveBeenCalledWith(1, 2);
  });

  it("isEqualNode", () => {
    vi.mocked(native.isEqualNode).mockReturnValueOnce(true);
    expect(isEqualNode(1, 2)).toBe(true);
    expect(native.isEqualNode).toHaveBeenCalledWith(1, 2);
  });

  it("removeChild", () => {
    vi.mocked(native.removeChild).mockReturnValueOnce([[2, 3]]);
    expect(removeChild(1, 2)).toEqual([[2, 3]]);
    expect(native.removeChild).toHaveBeenCalledWith(1, 2);
  });

  it("linkedNode", () => {
    vi.mocked(native.linkedNode).mockReturnValueOnce(7);
    expect(linkedNode(1, "next")).toBe(7);
    expect(native.linkedNode).toHaveBeenCalledWith(1, "next", undefined);
  });

  it("linkedNode passes the element flag", () => {
    linkedNode(1, "next", true);
    expect(native.linkedNode).toHaveBeenCalledWith(1, "next", true);
  });

  it("childNodeIds", () => {
    vi.mocked(native.childNodeIds).mockReturnValueOnce([2, 3]);
    expect(childNodeIds(1)).toEqual([2, 3]);
    expect(native.childNodeIds).toHaveBeenCalledWith(1, undefined);
  });

  it("childNodeIds passes the element flag", () => {
    childNodeIds(1, true);
    expect(native.childNodeIds).toHaveBeenCalledWith(1, true);
  });

  it("childCount", () => {
    vi.mocked(native.childCount).mockReturnValueOnce(3);
    expect(childCount(1, true)).toBe(3);
    expect(native.childCount).toHaveBeenCalledWith(1, true);
  });

  it("childAt", () => {
    vi.mocked(native.childAt).mockReturnValueOnce(7);
    expect(childAt(1, 2, false)).toBe(7);
    expect(native.childAt).toHaveBeenCalledWith(1, 2, false);
  });

  it("namedChild", () => {
    vi.mocked(native.namedChild).mockReturnValueOnce(7);
    expect(namedChild(1, "x")).toBe(7);
    expect(native.namedChild).toHaveBeenCalledWith(1, "x");
  });

  it("childNames", () => {
    vi.mocked(native.childNames).mockReturnValueOnce(["x"]);
    expect(childNames(1)).toEqual(["x"]);
    expect(native.childNames).toHaveBeenCalledWith(1);
  });

  it.each([["textContent", () => textContent(1), "text", [1]]] as const)(
    "%s",
    (name, call, result, args) => {
      vi.mocked(native[name]).mockReturnValueOnce(result);
      expect(call()).toBe(result);
      expect(native[name]).toHaveBeenCalledWith(...args);
    },
  );

  it("setCharacterData", () => {
    setCharacterData(1, "d");
    expect(native.setCharacterData).toHaveBeenCalledWith(1, "d");
  });

  it("splitText", () => {
    const result: NodeHandleResult = [{}, null, null];
    vi.mocked(native.splitText).mockReturnValueOnce(result);
    expect(splitText(1, 2)).toBe(result);
    expect(native.splitText).toHaveBeenCalledWith(1, 2);
  });

  it("the queryNode wrapper forwards the id and the selector", () => {
    vi.mocked(native.querySelector).mockReturnValueOnce(7);

    expect(queryNode(1, "p")).toBe(7);
    expect(native.querySelector).toHaveBeenCalledWith(1, "p");
  });

  it("the queryNodes wrapper forwards the id and the selector", () => {
    vi.mocked(native.querySelectorAll).mockReturnValueOnce([7, 8]);

    expect(queryNodes(2, "span")).toEqual([7, 8]);
    expect(native.querySelectorAll).toHaveBeenCalledWith(2, "span");
  });

  it("templateContent gives the fragment id the host reports", () => {
    vi.mocked(native.templateContent).mockReturnValueOnce(8);
    expect(templateContent(1)).toBe(8);
    expect(native.templateContent).toHaveBeenCalledWith(1);
  });

  it("insertNodes forwards its arguments and gives the lists the host returns", () => {
    vi.mocked(native.insertNodes).mockReturnValueOnce([[7], [[8, 9]], [1, [2]]]);

    expect(insertNodes(1, "before", [2, "s"])).toEqual([[7], [[8, 9]], [1, [2]]]);
    expect(native.insertNodes).toHaveBeenCalledWith(1, "before", [2, "s"]);
  });

  it("removeNode gives the callback ids and the node ids the host reports", () => {
    vi.mocked(native.removeNode).mockReturnValueOnce([
      [4, 5],
      [1, 2],
    ]);
    expect(removeNode(1)).toEqual([
      [4, 5],
      [1, 2],
    ]);
    expect(native.removeNode).toHaveBeenCalledWith(1);
  });
});
