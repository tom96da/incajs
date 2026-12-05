// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import { addCallback, callbackIdFor, groupOf } from "../../src/callbacks.mts";
import {
  createCommentNode,
  createElementNode,
  createTextNode,
  documentHandle,
} from "../../src/element/handle.mts";
import {
  isRemoved,
  markFreed,
  nodeOf,
  releaseWhenCollected,
} from "../../src/element/lifecycle.mts";
import * as tree from "../../src/element/treeOps.mts";
import { adoptFragment } from "../adopt.mts";
import { installFakeHost } from "../fakeHost.mts";
import { collectGarbage, collectSentinel } from "../gc.mts";
import type { Node } from "../../src/element/nodeTypes.mts";
import type { Element, Text } from "../../src/element/types.mts";
import type { FakeHost } from "../fakeHost.mts";

let host: FakeHost;

beforeEach(() => {
  vi.clearAllMocks();
  host = installFakeHost();
});

/** The children of `node` as the host lists them. */
const kids = (node: Node): Node[] => Array.from(node.childNodes);
const div = () => createElementNode("div");

describe("insert", () => {
  it("appends when no anchor is given", () => {
    const parent = div();
    const child = div();

    tree.insert(child, parent);

    expect(host.spies.insertBefore).toHaveBeenCalledWith(parent.__node_id, child.__node_id, null);
    expect(kids(parent).map((node) => node.__node_id)).toEqual(
      [child].map((node) => node.__node_id),
    );
  });

  it("passes the id of the anchor to the host", () => {
    const parent = div();
    const first = div();
    const anchor = div();
    tree.insert(first, parent);
    tree.insert(anchor, parent);

    const inserted = div();
    tree.insert(inserted, parent, anchor);

    expect(host.spies.insertBefore).toHaveBeenLastCalledWith(
      parent.__node_id,
      inserted.__node_id,
      anchor.__node_id,
    );
    expect(kids(parent).map((node) => node.__node_id)).toEqual(
      [first, inserted, anchor].map((node) => node.__node_id),
    );
  });

  it("leaves a child alone when it is its own anchor", () => {
    const parent = div();
    const first = div();
    const second = div();
    tree.insert(first, parent);
    tree.insert(second, parent);

    tree.insert(first, parent, first);

    expect(kids(parent).map((node) => node.__node_id)).toEqual(
      [first, second].map((node) => node.__node_id),
    );
  });

  it("throws NotFoundError for an anchor that is no child", () => {
    const parent = div();

    expect(() => tree.insert(div(), parent, div())).toThrow(
      expect.objectContaining({ name: "NotFoundError" }),
    );
  });

  it("throws NotFoundError for a freed anchor without a host call", () => {
    const parent = div();
    const anchor = div();
    tree.insert(anchor, parent);
    host.nodes.delete(anchor.__node_id);
    markFreed([anchor.__node_id]);
    host.spies.insertBefore.mockClear();

    expect(() => tree.insert(div(), parent, anchor)).toThrow(
      expect.objectContaining({ name: "NotFoundError" }),
    );
    expect(host.spies.insertBefore).not.toHaveBeenCalled();
  });

  it("moves a child already attached elsewhere", () => {
    const oldParent = div();
    const newParent = div();
    const child = div();
    tree.insert(child, oldParent);

    tree.insert(child, newParent);

    expect(kids(oldParent)).toEqual([]);
    expect(kids(newParent).map((node) => node.__node_id)).toEqual([child.__node_id]);
  });

  it("lets the handle of an inserted fragment be collected", async () => {
    const parent = div();
    const group = (() => {
      const made = adoptFragment(host.create("#fragment"));
      tree.insert(made, parent);
      return new WeakRef(made);
    })();

    await collectGarbage(() => group.deref() === undefined);

    expect(group.deref()).toBeUndefined();
  });
});

describe("remove", () => {
  it("takes the node out of its parent", () => {
    const parent = div();
    const child = div();
    tree.insert(child, parent);

    tree.remove(child);

    expect(kids(parent).map((node) => node.__node_id)).toEqual([]);
  });

  it("keeps the removed node in the host", () => {
    const child = div();
    tree.insert(child, div());

    tree.remove(child);

    expect(host.nodes.has(child.__node_id)).toBe(true);
  });

  it("makes one removeNode call with the id of the node", () => {
    const parent = div();
    const child = div();
    tree.insert(child, parent);

    tree.remove(child);

    expect(host.spies.removeNode.mock.calls).toEqual([[child.__node_id]]);
  });

  it("makes no holdNode call for a node that is not held", () => {
    const child = div();

    tree.remove(child);

    expect(host.spies.holdNode).not.toHaveBeenCalled();
  });

  it("forgets the callback ids the host reports", () => {
    const [releasedListener, keptListener] = [vi.fn<() => void>(), vi.fn<() => void>()];
    const child = div();
    addCallback(groupOf(child.__node_id, "click", false), releasedListener, 501);
    addCallback(groupOf(host.BODY, "click", false), keptListener, 502);
    host.spies.removeNode.mockReturnValueOnce([[501], [child.__node_id]]);

    tree.remove(child);

    expect(
      callbackIdFor(groupOf(child.__node_id, "click", false), releasedListener),
    ).toBeUndefined();
    expect(callbackIdFor(groupOf(host.BODY, "click", false), keptListener)).toBe(502);
  });

  it("marks a descendant removed through the node ids the host returns", () => {
    const root = div();
    const leaf = div();
    tree.insert(leaf, root);

    tree.remove(root);

    expect(isRemoved(leaf)).toBe(true);
  });

  it("marks the content of a template removed", () => {
    const owner = createElementNode("template") as unknown as Element & {
      content: Node;
    };

    tree.remove(owner);

    expect(isRemoved(owner.content)).toBe(true);
  });

  it("changes nothing for a freed node", () => {
    const child = div();
    markFreed([child.__node_id]);

    tree.remove(child);

    expect(host.spies.removeNode).not.toHaveBeenCalled();
  });

  it("releases a removed node that is held already once when its handle is collected", async () => {
    const id = (() => {
      const child = div();
      releaseWhenCollected(child);
      tree.remove(child);
      return child.__node_id;
    })();

    await collectGarbage(() => host.spies.releaseNode.mock.calls.some(([n]) => n === id));
    await collectSentinel();

    expect(host.spies.releaseNode.mock.calls.filter(([n]) => n === id)).toHaveLength(1);
  });

  it("skips an id of the removed subtree that has no handle", () => {
    const root = div();
    tree.insert(div(), root);
    host.natives.appendChild!(root.__node_id, host.create("span"));

    tree.remove(root);

    expect(isRemoved(root)).toBe(true);
  });

  it.each([
    ["an element", () => div()],
    ["a text leaf", () => createTextNode("t")],
    ["a comment", () => createCommentNode()],
  ])("removes %s with no parent", (_name, create) => {
    const node = create();

    tree.remove(node);

    expect(isRemoved(node)).toBe(true);
  });

  it("makes the removed subtree ignore listener calls", () => {
    const add = vi.fn<() => number>(() => 0);
    const remove = vi.fn<() => boolean>(() => true);
    host = installFakeHost({ addEventListener: add, removeEventListener: remove });
    const root = div();
    const mid = div();
    const leaf = createElementNode("button");
    tree.insert(createTextNode("t"), mid);
    tree.insert(leaf, mid);
    tree.insert(mid, root);

    tree.remove(root);

    for (const el of [root, leaf]) {
      el.addEventListener("click", vi.fn<() => void>());
      el.removeEventListener("click", vi.fn<() => void>());
    }
    expect(add).not.toHaveBeenCalled();
    expect(remove).not.toHaveBeenCalled();
  });

  it("keeps the attributes of a descendant readable", () => {
    host = installFakeHost({ getAttribute: vi.fn<() => string>(() => "7") as never });
    const root = div();
    const leaf = createElementNode("button");
    tree.insert(leaf, root);

    tree.remove(root);

    expect([root.id, leaf.id]).toEqual(["7", "7"]);
  });
});

describe("parentNode and nextSibling", () => {
  it("read the links the host holds", () => {
    const parent = div();
    const first = div();
    const second = div();
    tree.insert(first, parent);
    tree.insert(second, parent);

    expect(tree.parentNode(first)).toBe(parent);
    expect(tree.nextSibling(first)).toBe(second);
    expect(tree.nextSibling(second)).toBeNull();
  });

  it.each([
    ["a node with no parent", () => div()],
    [
      "a node in a fragment",
      () => {
        const group = adoptFragment(host.create("#fragment"));
        const child = div();
        group.appendChild(child);
        return child;
      },
    ],
  ])("parentNode gives null for %s", (_name, create) => {
    expect(tree.parentNode(create())).toBeNull();
  });

  it("parentNode gives null for a child of the document", () => {
    const comment = createCommentNode();
    host.natives.insertBefore!(host.DOCUMENT, comment.__node_id, host.HTML);

    expect(tree.parentNode(comment)).toBeNull();
  });

  it("nextSibling gives a text or comment sibling", () => {
    const parent = div();
    const first = div();
    const text = createTextNode("t");
    const comment = createCommentNode();
    for (const child of [first, text, comment]) tree.insert(child, parent);

    expect(tree.nextSibling(first)).toBe(text);
    expect(tree.nextSibling(text)).toBe(comment);
  });

  it("nextSibling gives null for a node with no parent", () => {
    expect(tree.nextSibling(div())).toBeNull();
  });

  it("answer null for a freed node", () => {
    const parent = div();
    const child = div();
    tree.insert(child, parent);
    markFreed([child.__node_id]);

    expect([tree.parentNode(child), tree.nextSibling(child)]).toEqual([null, null]);
  });

  it("make no host call for a freed node", () => {
    const parent = div();
    const child = div();
    tree.insert(child, parent);
    markFreed([child.__node_id]);
    host.spies.linkedNode.mockClear();

    tree.parentNode(child);
    tree.nextSibling(child);

    expect(host.spies.linkedNode).not.toHaveBeenCalled();
  });

  it("nextSibling builds the handle of a sibling that has none, after one link read", () => {
    const parent = div();
    const first = div();
    tree.insert(first, parent);
    host.natives.appendChild!(parent.__node_id, host.create("span"));
    host.spies.linkedNode.mockClear();

    expect(tree.nextSibling(first)).toBeTruthy();
    expect(host.spies.linkedNode).toHaveBeenCalledTimes(1);
  });
});

describe("the handles of the table", () => {
  /** Builds the objects `build` returns and drops every reference to them. */
  const weakly = <T extends object>(build: () => T): WeakRef<T> => new WeakRef(build());

  it("keeps the handle of an inserted node while it is attached", async () => {
    const parent = div();
    const [handle, id] = (() => {
      const child = div();
      tree.insert(child, parent);
      return [new WeakRef(child), child.__node_id];
    })();

    await collectSentinel();

    expect(handle.deref()).toBeDefined();
    expect(nodeOf(id)).toBe(handle.deref());
  });

  it("lets the handle of a removed node be collected", async () => {
    const handle = weakly(() => {
      const child = div();
      tree.insert(child, div());
      tree.remove(child);
      return child;
    });

    await collectGarbage(() => handle.deref() === undefined);

    expect(handle.deref()).toBeUndefined();
  });

  it("releases the hold of a removed node once its handle is collected", async () => {
    const id = (() => {
      const child = div();
      tree.remove(child);
      return child.__node_id;
    })();

    await collectGarbage(() => host.spies.releaseNode.mock.calls.some(([n]) => n === id));

    expect(host.spies.releaseNode).toHaveBeenCalledWith(id);
  });

  it("keeps the handle of a descendant of a removed node", async () => {
    const root = div();
    const leaf = weakly(() => {
      const child = div();
      tree.insert(child, root);
      return child;
    });
    tree.remove(root);

    await collectSentinel();

    expect(root.firstChild).toBe(leaf.deref());
    expect(leaf.deref()).toBeDefined();
  });

  it("lets a descendant's handle be collected with the removed node before a frame", async () => {
    const leaf = weakly(() => {
      const root = div();
      const child = div();
      tree.insert(child, root);
      tree.remove(root);
      return child;
    });

    await collectGarbage(() => leaf.deref() === undefined);

    expect(leaf.deref()).toBeUndefined();
  });

  it("keeps the handle of a descendant through a second removal of the node", async () => {
    const root = div();
    const leaf = weakly(() => {
      const child = div();
      tree.insert(child, root);
      return child;
    });
    tree.remove(root);
    tree.insert(root, div());
    tree.remove(root);

    await collectSentinel();

    expect(root.firstChild).toBe(leaf.deref());
    expect(leaf.deref()).toBeDefined();
  });

  it("keeps the descendants of a reinserted branch while its root is attached", async () => {
    const root = div();
    const parent = div();
    const leaf = weakly(() => {
      const child = div();
      const grandchild = div();
      tree.insert(child, root);
      tree.insert(grandchild, child);
      (grandchild as unknown as { mark: string }).mark = "kept";
      return grandchild;
    });
    tree.remove(root);
    tree.insert(root, parent);

    await collectSentinel();

    expect(leaf.deref()).toBeDefined();
    const grandchild = root.firstChild?.firstChild as unknown as { mark?: string } | null;
    expect(grandchild?.mark).toBe("kept");
  });

  it("keeps the handle of a descendant of a node removed out of a removed subtree", async () => {
    const mid = div();
    const [top, leaf] = (() => {
      const root = div();
      const child = div();
      tree.insert(child, mid);
      tree.insert(mid, root);
      tree.remove(root);
      tree.remove(mid);
      return [new WeakRef(root), new WeakRef(child)];
    })();

    await collectGarbage(() => top.deref() === undefined);

    expect(top.deref()).toBeUndefined();
    expect(mid.firstChild).toBe(leaf.deref());
    expect(leaf.deref()).toBeDefined();
  });
});

describe("html", () => {
  it("is the next sibling of a node the script put before it in the document", () => {
    const comment = createCommentNode();
    const html = documentHandle().documentElement!;

    documentHandle().insertBefore(comment, html);

    expect(tree.nextSibling(comment)).toBe(html);
  });
});

describe("insertStaticContent", () => {
  /** A fake host whose natives give the ids of two new nodes as the range. */
  const hostWithRange = (): {
    insertMarkup: ReturnType<typeof vi.fn<(...args: unknown[]) => [number, number] | null>>;
    insertCopies: ReturnType<typeof vi.fn<(...args: unknown[]) => [number, number] | null>>;
    range: [number, number];
  } => {
    const range: [number, number] = [0, 0];
    const insertMarkup = vi.fn<(...args: unknown[]) => [number, number] | null>(() => range);
    const insertCopies = vi.fn<(...args: unknown[]) => [number, number] | null>(() => range);
    host = installFakeHost({ insertMarkup, insertCopies } as never);
    range[0] = host.create("p");
    range[1] = host.create("b");
    return { insertMarkup, insertCopies, range };
  };

  it("returns the handles of the first and last node of the parsed range", () => {
    const { insertMarkup, range } = hostWithRange();
    const parent = div();
    const anchor = div();
    tree.insert(anchor, parent);

    const result = tree.insertStaticContent("<p></p><b></b>", parent, anchor);

    expect(result.map((node) => node.__node_id)).toEqual(range);
    expect(insertMarkup).toHaveBeenCalledWith(
      parent.__node_id,
      anchor.__node_id,
      "<p></p><b></b>",
      null,
    );
  });

  it("inserts one empty text node before the anchor when the markup holds no node", () => {
    const { insertMarkup } = hostWithRange();
    insertMarkup.mockReturnValueOnce(null);
    const parent = div();
    const anchor = div();
    tree.insert(anchor, parent);

    const [first, last] = tree.insertStaticContent('<body lang="en"></body>', parent, anchor);

    expect(first).toBe(last);
    expect(first.nodeType).toBe(3);
    expect((first as Text).data).toBe("");
    expect(kids(parent)).toEqual([first, anchor]);
  });

  it.each([
    { name: "no namespace", namespace: undefined, passed: null },
    { name: "svg", namespace: "svg" as const, passed: "svg" },
    { name: "mathml", namespace: "mathml" as const, passed: "mathml" },
  ])("passes $name to the parse call", ({ namespace, passed }) => {
    const { insertMarkup } = hostWithRange();
    const parent = div();

    tree.insertStaticContent("<i></i>", parent, null, namespace);

    expect(insertMarkup).toHaveBeenCalledWith(parent.__node_id, null, "<i></i>", passed);
  });

  it.each([
    { name: "without a run", run: false },
    { name: "with a run", run: true },
  ])("throws NotFoundError for a freed anchor and calls no native $name", ({ run }) => {
    const { insertMarkup, insertCopies } = hostWithRange();
    const anchor = div();
    const first = div();
    markFreed([anchor.__node_id]);

    expect(() =>
      tree.insertStaticContent("<p></p>", div(), anchor, undefined, run ? first : null, first),
    ).toThrow(expect.objectContaining({ name: "NotFoundError" }));
    expect(insertMarkup).not.toHaveBeenCalled();
    expect(insertCopies).not.toHaveBeenCalled();
  });

  it("copies the run of an earlier insertion without parsing", () => {
    const { insertMarkup, insertCopies, range } = hostWithRange();
    const parent = div();
    const anchor = div();
    const first = div();
    const last = div();

    const result = tree.insertStaticContent("<p></p>", parent, anchor, undefined, first, last);

    expect(result.map((node) => node.__node_id)).toEqual(range);
    expect(insertCopies).toHaveBeenCalledWith(
      parent.__node_id,
      anchor.__node_id,
      first.__node_id,
      last.__node_id,
    );
    expect(insertMarkup).not.toHaveBeenCalled();
  });

  it("parses when the first node of the run was freed", () => {
    const { insertMarkup, insertCopies, range } = hostWithRange();
    const first = div();
    markFreed([first.__node_id]);

    const result = tree.insertStaticContent("<p></p>", div(), null, undefined, first, div());

    expect(result.map((node) => node.__node_id)).toEqual(range);
    expect(insertCopies).not.toHaveBeenCalled();
    expect(insertMarkup).toHaveBeenCalledTimes(1);
  });

  it("parses when the run has a first node and no last node", () => {
    const { insertMarkup, insertCopies, range } = hostWithRange();

    const result = tree.insertStaticContent("<p></p>", div(), null, undefined, div(), null);

    expect(result.map((node) => node.__node_id)).toEqual(range);
    expect(insertCopies).not.toHaveBeenCalled();
    expect(insertMarkup).toHaveBeenCalledTimes(1);
  });

  it("parses with the markup and namespace when the copy call gives null", () => {
    const { insertMarkup, insertCopies, range } = hostWithRange();
    insertCopies.mockReturnValueOnce(null);
    const parent = div();
    const first = div();

    const result = tree.insertStaticContent("<p></p>", parent, null, "svg", first, first);

    expect(result.map((node) => node.__node_id)).toEqual(range);
    expect(insertMarkup).toHaveBeenCalledWith(parent.__node_id, null, "<p></p>", "svg");
  });
});
