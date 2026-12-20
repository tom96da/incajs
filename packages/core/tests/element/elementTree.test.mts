// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  createCommentNode,
  createElementNode,
  createTextNode,
  documentHandle,
} from "../../src/element/handle.mts";
import { markFreed } from "../../src/element/lifecycle.mts";
import { insert, remove } from "../../src/element/treeOps.mts";
import { installFakeHost } from "../fakeHost.mts";
import { nativeStub } from "../setup.mts";
import type { Element } from "../../src/element/types.mts";
import type { FakeHost } from "../fakeHost.mts";

let host: FakeHost;

beforeEach(() => {
  host = installFakeHost();
});

/** A `div` holding a text leaf, a comment and two elements. */
function mixed() {
  const parent = createElementNode("div");
  const text = createTextNode("t");
  const comment = createCommentNode();
  const first = createElementNode("span");
  const second = createElementNode("button");
  for (const child of [text, comment, first, second]) insert(child, parent);
  return { parent, text, comment, first, second };
}

describe("parentElement", () => {
  it("is the parent", () => {
    const parent = createElementNode("div");
    const child = createElementNode("div");
    insert(child, parent);

    expect(child.parentElement).toBe(parent);
  });

  it("is null for a detached node", () => {
    expect(createElementNode("div").parentElement).toBeNull();
  });

  it("is body for an element under body", () => {
    const body = documentHandle().body!;
    const top = createElementNode("div");
    insert(top, body);

    expect(top.parentElement).toBe(body);
  });

  it("is null for html", () => {
    expect(documentHandle().documentElement!.parentElement).toBeNull();
  });
});

describe("element siblings", () => {
  it("nextElementSibling skips a text leaf and a comment", () => {
    const { parent, first, second } = mixed();
    const lead = createElementNode("div");
    insert(lead, parent, parent.firstChild);

    expect(lead.nextElementSibling).toBe(first);
    expect(first.nextElementSibling).toBe(second);
    expect(second.nextElementSibling).toBeNull();
  });

  it("previousElementSibling is null for the first element", () => {
    const { first, second } = mixed();

    expect(first.previousElementSibling).toBeNull();
    expect(second.previousElementSibling).toBe(first);
  });

  it("are null for a detached node", () => {
    const lone = createElementNode("div");

    expect([lone.previousElementSibling, lone.nextElementSibling]).toEqual([null, null]);
  });
});

describe("children", () => {
  it("lists the elements in tree order", () => {
    const { parent, first, second } = mixed();

    expect(Array.from(parent.children).map((node) => node.__node_id)).toEqual(
      [first, second].map((node) => node.__node_id),
    );
  });

  it("skips a text leaf and a comment", () => {
    const { parent } = mixed();

    expect(parent.children.length).toBe(2);
  });

  it("returns the same object on every read", () => {
    const { parent } = mixed();

    expect(parent.children).toBe(parent.children);
  });

  it("follows an append", () => {
    const { parent, first, second } = mixed();
    const earlier = parent.children;
    const added = createElementNode("div");

    insert(added, parent);

    expect(Array.from(earlier).map((node) => node.__node_id)).toEqual(
      [first, second, added].map((node) => node.__node_id),
    );
  });

  it("follows a removal", () => {
    const { parent, first, second } = mixed();
    const earlier = parent.children;

    remove(first);

    expect(Array.from(earlier).map((node) => node.__node_id)).toEqual(
      [second].map((node) => node.__node_id),
    );
  });

  it("keeps listing the element children of a removed element", () => {
    const { parent, first, second } = mixed();
    const holder = createElementNode("div");
    insert(parent, holder);

    remove(parent);

    expect(Array.from(parent.children).map((node) => node.__node_id)).toEqual(
      [first, second].map((node) => node.__node_id),
    );
  });
});

describe("element children", () => {
  it("skip text leaves and comments", () => {
    const { parent, first, second } = mixed();

    expect(parent.firstElementChild).toBe(first);
    expect(parent.lastElementChild).toBe(second);
    expect(parent.childElementCount).toBe(2);
  });

  it("are null and zero without an element child", () => {
    const parent = createElementNode("div");
    insert(createTextNode("t"), parent);

    expect([parent.firstElementChild, parent.lastElementChild, parent.childElementCount]).toEqual([
      null,
      null,
      0,
    ]);
  });
});

describe("the tree members", () => {
  it("follow an insert", () => {
    const { parent } = mixed();
    const added = createElementNode("div");

    insert(added, parent);

    expect(parent.lastElementChild).toBe(added);
    expect(parent.childElementCount).toBe(3);
  });

  it("follow a remove", () => {
    const { parent, first, second } = mixed();

    remove(first);

    expect(parent.firstElementChild).toBe(second);
    expect(parent.childElementCount).toBe(1);
    expect(first.parentElement).toBeNull();
  });
});

describe("the sibling members of a text node and a comment", () => {
  it.each([
    ["a text node", () => mixed().text],
    ["a comment", () => mixed().comment],
  ] as const)("read the next element after %s", (_kind, pick) => {
    const node = pick();

    expect(node.nextElementSibling?.nodeName).toBe("SPAN");
  });

  it.each([
    ["a text node", () => mixed().text],
    ["a comment", () => mixed().comment],
  ] as const)("read null as the previous element of the first child, %s", (_kind, pick) => {
    expect(pick().previousElementSibling).toBeNull();
  });

  it("read the previous element before a comment that follows an element", () => {
    const { parent, second } = mixed();
    const late = createCommentNode();
    insert(late, parent);

    expect(late.previousElementSibling).toBe(second);
  });
});

describe("the element flag", () => {
  it.each([
    ["previousElementSibling", "previous", () => null],
    ["nextElementSibling", "next", ({ second }: ReturnType<typeof mixed>) => second],
  ] as const)("%s asks the host for the nearest element", (member, link, sibling) => {
    const nodes = mixed();
    const { first } = nodes;

    expect(first[member]).toBe(sibling(nodes));

    expect(host.spies.linkedNode).toHaveBeenCalledWith(first.__node_id, link, true);
  });
});

describe("a freed element", () => {
  it("reads no element link", () => {
    const { first } = mixed();
    markFreed([first.__node_id]);

    expect([
      first.parentElement,
      first.previousElementSibling,
      first.nextElementSibling,
      first.firstElementChild,
      first.lastElementChild,
    ]).toEqual([null, null, null, null, null]);
  });

  it("lists no child", () => {
    const { parent } = mixed();
    markFreed([parent.__node_id]);
    host.nodes.delete(parent.__node_id);

    expect([parent.children.length, parent.childElementCount]).toEqual([0, 0]);
  });
});

describe("a read of children", () => {
  /** Installs a fake host that counts the calls of `nodeHandle`, and returns the count. */
  function countedHost() {
    const real = nativeStub();
    const nodeHandle = vi.fn<ReturnType<typeof nativeStub>["nodeHandle"]>((id) =>
      real.nodeHandle(id),
    );
    host = installFakeHost({ nodeHandle });
    return nodeHandle;
  }

  it("makes one call of the host for the length", () => {
    const { parent } = mixed();
    host.spies.childNodeIds.mockClear();
    host.spies.childCount.mockClear();

    expect(parent.children.length).toBe(2);

    expect([
      host.spies.childCount.mock.calls.length,
      host.spies.childNodeIds.mock.calls.length,
    ]).toEqual([1, 0]);
  });

  it("makes one call of the host for an item with a live handle", () => {
    const nodeHandle = countedHost();
    const { parent, first } = mixed();
    host.spies.childAt.mockClear();
    nodeHandle.mockClear();

    expect(parent.children[0]).toBe(first);
    expect([host.spies.childAt.mock.calls.length, nodeHandle.mock.calls.length]).toEqual([1, 0]);
  });

  it("makes a second call of the host for an item with no handle", () => {
    const nodeHandle = countedHost();
    const parent = createElementNode("div");
    host.natives.appendChild!(parent.__node_id, host.create("span"));
    nodeHandle.mockClear();

    expect(parent.children[0]?.nodeName).toBe("SPAN");

    expect([host.spies.childAt.mock.calls.length, nodeHandle.mock.calls.length]).toEqual([1, 1]);
  });

  it("gives namedItem the handle of the id the host finds", () => {
    let found: number | null = null;
    host = installFakeHost({ namedChild: () => found });
    const { parent, first } = mixed();
    found = first.__node_id;

    expect([parent.children.namedItem("x"), parent.children.namedItem("y")]).toEqual([
      first,
      first,
    ]);
  });

  it("gives namedItem null when the host finds none", () => {
    host = installFakeHost({ namedChild: () => null });
    const { parent } = mixed();

    expect(parent.children.namedItem("x")).toBeNull();
  });

  it("lists the names the host gives after the indices", () => {
    host = installFakeHost({ childNames: () => ["x"] });
    const { parent } = mixed();

    expect(Object.getOwnPropertyNames(parent.children)).toEqual(["0", "1", "x"]);
  });
});

describe("a child with no handle", () => {
  /** A `div` whose host child came from a raw native call, beside a child with a handle. */
  function withRawChild(): Element {
    const parent = createElementNode("div");
    host.natives.appendChild!(parent.__node_id, host.create("span"));
    insert(createElementNode("button"), parent);
    return parent;
  }

  it.each([
    ["children", (parent: Element) => parent.children.length],
    ["childNodes", (parent: Element) => parent.childNodes.length],
    ["childElementCount", (parent: Element) => parent.childElementCount],
  ] as const)("is counted by %s", (_member, count) => {
    expect(count(withRawChild())).toBe(2);
  });
});
