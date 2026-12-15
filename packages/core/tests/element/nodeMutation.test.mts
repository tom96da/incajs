// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import { createElementNode } from "../../src/element/handle.mts";
import { isDestroyed, isHeld, markFreed, nodeOf } from "../../src/element/lifecycle.mts";
import { remove } from "../../src/element/treeOps.mts";
import { adoptElement, adoptFragment } from "../adopt.mts";
import { installFakeHost } from "../fakeHost.mts";
import { collectGarbage, collectSentinel } from "../gc.mts";
import { keep } from "../keep.mts";
import { declareNode, standInNodeHandle } from "../setup.mts";
import type { Node } from "../../src/element/nodeTypes.mts";
import type { DocumentFragment, HTMLTemplateElement } from "../../src/element/types.mts";
import type { FakeHost } from "../fakeHost.mts";

let host: FakeHost;

beforeEach(() => {
  vi.clearAllMocks();
  host = installFakeHost();
});

const div = () => createElementNode("div");
const fragment = (): DocumentFragment => adoptFragment(host.create("#fragment"));
/** The children of `node` as the host lists them. */
const kids = (node: Node): Node[] => Array.from(node.childNodes);
/** A parent holding `count` fresh elements. */
const family = (count: number) => {
  const parent = div();
  const children = Array.from({ length: count }, div);
  for (const child of children) parent.appendChild(child);
  return { parent, children };
};
/** Expects that no member reached the host. */
const expectNoHostCall = (): void => {
  const { appendChild, insertBefore, removeChild, replaceChild } = host.spies;
  for (const spy of [appendChild, insertBefore, removeChild, replaceChild]) {
    expect(spy).not.toHaveBeenCalled();
  }
};

describe("appendChild", () => {
  it("returns the node", () => {
    const { parent } = family(0);
    const child = div();

    expect(parent.appendChild(child)).toBe(child);
  });

  it("sends the host the receiver and the node", () => {
    const { parent } = family(0);
    const child = div();

    parent.appendChild(child);

    expect(host.spies.appendChild).toHaveBeenCalledExactlyOnceWith(
      parent.__node_id,
      child.__node_id,
    );
  });
});

describe("insertBefore", () => {
  it("sends the host the receiver, the node and the reference", () => {
    const { parent, children } = family(2);
    const child = div();

    parent.insertBefore(child, children[1]!);

    expect(host.spies.insertBefore).toHaveBeenLastCalledWith(
      parent.__node_id,
      child.__node_id,
      children[1]!.__node_id,
    );
  });

  it.each([null, undefined])("sends null to the host for the reference %s", (reference) => {
    const { parent } = family(0);
    const child = div();

    parent.insertBefore(child, reference);

    expect(host.spies.insertBefore).toHaveBeenLastCalledWith(
      parent.__node_id,
      child.__node_id,
      null,
    );
  });

  it("returns the node", () => {
    const { parent } = family(0);
    const child = div();

    expect(parent.insertBefore(child, null)).toBe(child);
  });
});

describe("replaceChild", () => {
  it("sends the host the receiver, the node and the child", () => {
    const { parent, children } = family(1);
    const child = div();

    parent.replaceChild(child, children[0]!);

    expect(host.spies.replaceChild).toHaveBeenCalledExactlyOnceWith(
      parent.__node_id,
      child.__node_id,
      children[0]!.__node_id,
    );
  });

  it("returns the replaced child", () => {
    const { parent, children } = family(1);

    expect(parent.replaceChild(div(), children[0]!)).toBe(children[0]);
  });

  it("holds the replaced child", () => {
    const { parent, children } = family(1);

    parent.replaceChild(div(), children[0]!);

    expect(host.spies.holdNode).toHaveBeenCalledWith(children[0]!.__node_id);
    expect(isHeld(children[0]!)).toBe(true);
  });

  it("keeps the listeners of the replaced child", () => {
    const { parent, children } = family(1);

    parent.replaceChild(div(), children[0]!);

    expect(host.spies.removeNode).not.toHaveBeenCalled();
    expect(isDestroyed(children[0]!)).toBe(false);
  });

  it.each([
    ["a node below the replaced child", false],
    ["the replaced child itself", true],
  ])("lists no node of a connected subtree that stays connected, as %s", (_name, itself) => {
    const outer = host.create("div");
    const inner = host.create("p");
    host.natives.appendChild!(host.BODY, outer);
    host.natives.appendChild!(outer, inner);

    const [entered] = host.natives.replaceChild!(host.BODY, itself ? outer : inner, outer);

    expect(entered).toEqual([null, []]);
  });

  it("holds nothing when the host reports no removed node", () => {
    const { parent, children } = family(1);
    host.spies.replaceChild.mockReturnValueOnce([[null, []], []]);

    parent.replaceChild(div(), children[0]!);

    expect(host.spies.holdNode).not.toHaveBeenCalled();
  });
});

describe("removeChild", () => {
  it("returns the child", () => {
    const { parent, children } = family(2);

    expect(parent.removeChild(children[0]!)).toBe(children[0]);
  });

  it("sends the host the receiver and the child", () => {
    const { parent, children } = family(1);

    parent.removeChild(children[0]!);

    expect(host.spies.removeChild).toHaveBeenCalledExactlyOnceWith(
      parent.__node_id,
      children[0]!.__node_id,
    );
  });

  it("holds the child", () => {
    const { parent, children } = family(1);

    parent.removeChild(children[0]!);

    expect(host.spies.holdNode).toHaveBeenCalledWith(children[0]!.__node_id);
    expect(isHeld(children[0]!)).toBe(true);
  });

  it("keeps the listeners of the child", () => {
    const { parent, children } = family(1);

    parent.removeChild(children[0]!);

    expect(host.spies.removeNode).not.toHaveBeenCalled();
    expect(isDestroyed(children[0]!)).toBe(false);
  });

  it("lets remove() ask the host to remove the node", () => {
    const group = fragment();
    const child = div();
    group.appendChild(child);

    remove(child);

    expect(host.spies.removeNode).toHaveBeenCalledWith(child.__node_id);
  });
});

describe("arguments", () => {
  it.each(["appendChild", "insertBefore", "removeChild", "replaceChild"] as const)(
    "%s throws a TypeError without arguments",
    (method) => {
      const parent = div();

      expect(() => (parent[method] as () => void)()).toThrow(TypeError);
      expectNoHostCall();
    },
  );

  it.each(["appendChild", "insertBefore", "removeChild", "replaceChild"] as const)(
    "%s throws a TypeError for a receiver that is not a node",
    (method) => {
      const member = div()[method] as (...args: unknown[]) => void;

      expect(() => Reflect.apply(member, {}, [div(), div()])).toThrow(TypeError);
      expectNoHostCall();
    },
  );

  it("insertBefore throws a TypeError without a reference argument", () => {
    const parent = div();

    expect(() => (parent.insertBefore as (node: Node) => void)(div())).toThrow(TypeError);
    expectNoHostCall();
  });

  it("replaceChild throws a TypeError without a child argument", () => {
    const parent = div();

    expect(() => (parent.replaceChild as (node: Node) => void)(div())).toThrow(TypeError);
    expectNoHostCall();
  });

  it.each([
    ["appendChild", (p: Node) => p.appendChild({} as Node)],
    ["insertBefore node", (p: Node) => p.insertBefore({} as Node, null)],
    ["insertBefore reference", (p: Node) => p.insertBefore(div(), {} as Node)],
    ["removeChild", (p: Node) => p.removeChild({} as Node)],
    ["replaceChild node", (p: Node) => p.replaceChild({} as Node, div())],
    ["replaceChild child", (p: Node) => p.replaceChild(div(), {} as Node)],
  ])("%s throws a TypeError for an argument that is not a node", (_, call) => {
    expect(() => call(div())).toThrow(TypeError);
    expectNoHostCall();
  });

  it("throws NotFoundError from removeChild for a freed child", () => {
    const { parent, children } = family(1);
    markFreed([children[0]!.__node_id]);
    host.spies.appendChild.mockClear();

    expect(() => parent.removeChild(children[0]!)).toThrow(
      expect.objectContaining({ name: "NotFoundError" }),
    );
    expectNoHostCall();
  });

  it("throws NotFoundError from insertBefore for a freed reference", () => {
    const { parent, children } = family(1);
    markFreed([children[0]!.__node_id]);
    host.spies.appendChild.mockClear();

    expect(() => parent.insertBefore(div(), children[0]!)).toThrow(
      expect.objectContaining({ name: "NotFoundError" }),
    );
    expectNoHostCall();
  });

  it("throws NotFoundError from replaceChild for a freed child", () => {
    const { parent, children } = family(1);
    markFreed([children[0]!.__node_id]);
    host.spies.appendChild.mockClear();

    expect(() => parent.replaceChild(div(), children[0]!)).toThrow(
      expect.objectContaining({ name: "NotFoundError" }),
    );
    expectNoHostCall();
  });

  it("passes on the error the host throws", () => {
    const { parent, children } = family(1);
    host.spies.removeChild.mockImplementationOnce(() => {
      throw new DOMException("not a child", "NotFoundError");
    });

    expect(() => parent.removeChild(children[0]!)).toThrow(
      expect.objectContaining({ name: "NotFoundError" }),
    );
    expect(host.spies.holdNode).not.toHaveBeenCalled();
  });
});

describe("a template", () => {
  const template = () => createElementNode("template") as HTMLTemplateElement;

  it("makes no content for the copy of an SVG template", () => {
    const svgNamespace = "http://www.w3.org/2000/svg";
    const svgTemplate: [string, string, null, string] = [
      "template",
      svgNamespace,
      null,
      "template",
    ];
    const owner = adoptElement(host.create("div"), svgTemplate);
    owner.appendChild(div());
    const [copyId, childId] = [host.create("div"), host.create("div")];
    declareNode(copyId, { kind: "element", name: svgTemplate });
    host.natives.appendChild!(copyId, childId);
    host.spies.cloneNode.mockImplementationOnce(() => standInNodeHandle(copyId));

    const copy = owner.cloneNode(true);

    expect(["content" in copy, kids(copy)[0]!.__node_id]).toEqual([false, childId]);
  });

  it("holds the copy of a cloned template once", () => {
    const owner = template();

    const copy = owner.cloneNode(false);

    const holds = host.spies.holdNode.mock.calls.filter(([id]) => id === copy.__node_id);
    expect(holds).toHaveLength(1);
  });

  it("gives a shallow clone an empty content with the id the host returned", () => {
    const owner = template();
    owner.content.appendChild(div());

    const copy = owner.cloneNode(false) as HTMLTemplateElement;

    expect([copy.content.__node_id, kids(copy.content)]).toEqual([copy.__node_id + 1, []]);
  });

  it("copies the content nodes and the children of a deep clone into new nodes", () => {
    const owner = template();
    const inside = div();
    const own = div();
    owner.content.appendChild(inside);
    owner.appendChild(own);

    const copy = owner.cloneNode(true) as HTMLTemplateElement;

    expect([
      kids(copy.content).length,
      kids(copy).length,
      kids(copy.content)[0] === inside,
      kids(copy)[0] === own,
    ]).toEqual([1, 1, false, false]);
  });
});

describe("the handles after a mutation member", () => {
  it.each([
    ["appendChild", (parent: Node, child: Node) => parent.appendChild(child)],
    ["insertBefore", (parent: Node, child: Node) => parent.insertBefore(child, null)],
  ] as const)(
    "%s keeps the handle of the inserted node after a collection",
    async (_member, call) => {
      const parent = div();
      const id = (() => {
        const child = div();
        call(parent, child);
        return child.__node_id;
      })();

      await collectSentinel();

      expect(nodeOf(id)).toBeDefined();
    },
  );

  it("keeps the handles of the former children of an inserted fragment", async () => {
    const parent = div();
    const id = (() => {
      const group = fragment();
      const child = div();
      group.appendChild(child);
      parent.appendChild(group);
      return child.__node_id;
    })();

    await collectSentinel();

    expect(nodeOf(id)).toBeDefined();
  });

  it("keeps the handle of a node moved to another parent", async () => {
    const [from, to] = [div(), div()];
    const id = (() => {
      const child = div();
      from.appendChild(child);
      to.appendChild(child);
      return child.__node_id;
    })();

    await collectSentinel();

    expect(nodeOf(id)).toBeDefined();
  });

  it("lets the handle of a removed child be collected", async () => {
    const parent = div();
    const child = (() => {
      const made = div();
      parent.appendChild(made);
      parent.removeChild(made);
      return new WeakRef(made);
    })();

    await collectGarbage(() => child.deref() === undefined);

    expect(child.deref()).toBeUndefined();
  });

  it("lets the replaced child be collected", async () => {
    const parent = div();
    const old = (() => {
      const [first, second] = [div(), div()];
      parent.appendChild(second);
      parent.replaceChild(first, second);
      return new WeakRef(second);
    })();

    await collectGarbage(() => old.deref() === undefined);

    expect(old.deref()).toBeUndefined();
  });

  it("keeps the handle of the new node after a collection", async () => {
    const parent = div();
    const added = (() => {
      const [first, second] = [div(), div()];
      parent.appendChild(second);
      parent.replaceChild(first, second);
      return first.__node_id;
    })();

    await collectSentinel();

    expect(nodeOf(added)).toBeDefined();
  });
});

describe("the handles below a removed child", () => {
  /** Builds a child of `parent` with one child of its own and removes it with `run`. */
  const removeWithChild = (
    parent: Node,
    run: (parent: Node, top: Node) => void,
  ): { top: Node; inner: WeakRef<Node> } => {
    const top = div();
    const inner = div();
    parent.appendChild(top);
    top.appendChild(inner);
    const ref = new WeakRef(inner);
    run(parent, top);
    return { top, inner: ref };
  };

  it.each([
    ["removeChild", (parent: Node, top: Node) => parent.removeChild(top)],
    ["replaceChild", (parent: Node, top: Node) => parent.replaceChild(div(), top)],
  ] as const)("%s keeps them while the handle of the child lives", async (_member, run) => {
    const { top, inner } = removeWithChild(div(), run);
    keep(top);

    await collectSentinel();

    expect(inner.deref()).toBeDefined();
  });

  it.each([
    ["removeChild", (parent: Node, top: Node) => parent.removeChild(top)],
    ["replaceChild", (parent: Node, top: Node) => parent.replaceChild(div(), top)],
  ] as const)("%s lets them be collected with the handle of the child", async (_member, run) => {
    const inner = removeWithChild(div(), run).inner;

    await collectGarbage(() => inner.deref() === undefined);

    expect(inner.deref()).toBeUndefined();
  });

  it("keeps a removed child with a handle in the host at the next frame", () => {
    const { parent, children } = family(1);

    host.natives.appendChild!(host.BODY, parent.__node_id);
    parent.removeChild(children[0]!);
    host.frame();

    expect(() => parent.appendChild(children[0]!)).not.toThrow();
  });
});
