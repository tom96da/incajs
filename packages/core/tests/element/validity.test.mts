// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import { createElementNode } from "../../src/element/handle.mts";
import { markFreed, prototypes } from "../../src/element/lifecycle.mts";
import { installFakeHost } from "../fakeHost.mts";
import type { ValidityState } from "../../src/element/types.mts";

const validityState = vi.fn<(nodeId: number) => ValidityState>(() => ({}) as ValidityState);

beforeEach(() => {
  validityState.mockClear();
  installFakeHost({ validityState });
});

const make = (tag: "input" | "textarea") =>
  createElementNode(tag) as unknown as {
    __node_id: number;
    value: string;
    validity: ValidityState;
  };

/** The descriptor of `validity` on the prototype of `name`. */
const descriptorOf = (name: "HTMLInputElement" | "HTMLTextAreaElement") =>
  Object.getOwnPropertyDescriptor(prototypes()[name], "validity")!;

describe.each(["input", "textarea"] as const)("validity of the %s", (tag) => {
  it("is the same object on every read and asks the host once", () => {
    const control = make(tag);

    const first = control.validity;
    control.value = "changed";

    expect(control.validity).toBe(first);
    expect(validityState.mock.calls).toEqual([[control.__node_id]]);
  });

  it("is an object for a freed control", () => {
    const control = make(tag);
    markFreed([control.__node_id]);

    expect(control.validity).toBe(validityState.mock.results[0]!.value);
  });
});

describe("the validity accessor", () => {
  it.each(["HTMLInputElement", "HTMLTextAreaElement"] as const)(
    "of %s has the descriptor of a readonly attribute",
    (name) => {
      expect(descriptorOf(name)).toEqual({
        get: expect.any(Function),
        set: undefined,
        enumerable: true,
        configurable: true,
      });
    },
  );

  it("is a function of its own on each interface", () => {
    const getterOf = (name: Parameters<typeof descriptorOf>[0]): unknown =>
      Reflect.get(descriptorOf(name), "get");

    expect(getterOf("HTMLInputElement")).not.toBe(getterOf("HTMLTextAreaElement"));
  });

  it.each([
    ["HTMLInputElement", "textarea", "an input"],
    ["HTMLInputElement", "div", "an input"],
    ["HTMLTextAreaElement", "input", "a textarea"],
  ] as const)("of %s throws for a %s", (name, tag, wanted) => {
    const other = createElementNode(tag);

    expect(() => Reflect.get(prototypes()[name], "validity", other)).toThrow(
      new TypeError(
        `node ${other.__node_id} is not ${wanted}. call the member on ${wanted} element`,
      ),
    );
  });
});
