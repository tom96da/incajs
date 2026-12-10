// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import { createElementNode } from "../../src/element/handle.mts";
import { defineMembers } from "../../src/element/interfaces.mts";
import { markFreed, prototypes, stateOf } from "../../src/element/lifecycle.mts";
import { textAreaMembers } from "../../src/element/textArea.mts";
import { insert } from "../../src/element/treeOps.mts";
import { installFakeHost } from "../fakeHost.mts";
import { collectGarbage } from "../gc.mts";
import { nativeStub } from "../setup.mts";
import type { HTMLTextAreaElement } from "../../src/element/types.mts";
import type { FakeHost } from "../fakeHost.mts";

let fake: FakeHost;

beforeEach(() => {
  fake = installFakeHost();
  vi.stubGlobal("__inca_native__", nativeStub({ ...fake.natives } as never));
  defineMembers(prototypes().HTMLTextAreaElement, textAreaMembers());
});

/** The data of the children of `node` in the host. */
const childData = (node: HTMLTextAreaElement): (string | null)[] =>
  fake.nodes.get(node.__node_id)!.children.map((id) => fake.nodes.get(id)!.data);

const make = () => createElementNode("textarea") as unknown as HTMLTextAreaElement;

describe("the defaultValue setter", () => {
  it("replaces every child with one text node", () => {
    const area = make();
    insert(createElementNode("div"), area);

    area.defaultValue = "abc";

    expect(childData(area)).toEqual(["abc"]);
    expect(area.defaultValue).toBe("abc");
  });

  it("leaves no child for an empty string", () => {
    const area = make();
    insert(createElementNode("div"), area);

    area.defaultValue = "";

    expect(childData(area)).toEqual([]);
  });

  it("ignores an assignment to a freed textarea", () => {
    const area = make();
    insert(createElementNode("div"), area);
    markFreed([area.__node_id]);

    area.defaultValue = "x";

    expect(childData(area)).toEqual([null]);
  });

  it("gives the textarea the state of an HTML element", () => {
    expect(stateOf(make())?.kind).toBe("element");
  });

  it("gives the input the state of an HTML element", () => {
    expect(stateOf(createElementNode("input"))?.kind).toBe("element");
  });

  it("throws a TypeError on a receiver that is no textarea", () => {
    const proto = prototypes().HTMLTextAreaElement;

    expect(() => Reflect.set(proto, "defaultValue", "x", createElementNode("div"))).toThrow(
      TypeError,
    );
  });

  it("releases the handle of a removed child", async () => {
    const area = make();
    const inner = (() => {
      const child = createElementNode("div");
      insert(child, area);
      return new WeakRef(child);
    })();

    area.defaultValue = "x";
    await collectGarbage(() => inner.deref() === undefined);

    expect(inner.deref()).toBeUndefined();
  });
});
