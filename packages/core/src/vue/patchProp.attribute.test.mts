// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import * as rendererCore from "../rendererCore.mts";
import { createPatchProp } from "./patchProp.mts";
import type { RendererCore, Element } from "../rendererCore.mts";

const fakes = {
  setAttribute: vi.fn<(nodeId: number, key: string, value: unknown) => void>(),
  removeAttribute: vi.fn<(nodeId: number, key: string) => void>(),
};
const core: RendererCore = {
  ...rendererCore,
  native: () => fakes as unknown as ReturnType<RendererCore["native"]>,
};

const patchProp = createPatchProp(core);

/** An element holds the id of its node, which is all that patchProp reads. */
const makeEl = (): Element => ({ __node_id: 1 }) as unknown as Element;

let el = makeEl();

beforeEach(() => {
  vi.clearAllMocks();
  el = makeEl();
});

describe("everything else", () => {
  it.each([
    ["label", "hello"],
    ["count", 3],
    ["foo", true],
  ])("forwards %s=%j to setAttribute", (key, value) => {
    patchProp(el, key, null, value, undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledWith(1, key, value);
  });

  it("sets a true boolean attribute as an empty string", () => {
    patchProp(el, "disabled", null, true, undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, "disabled", "");
  });

  it("sets a boolean attribute that holds a non-empty string as an empty string", () => {
    patchProp(el, "hidden", null, "yes", undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, "hidden", "");
  });

  it.each(["until-found", "Until-Found"])("keeps hidden=%s as the string", (value) => {
    patchProp(el, "hidden", null, value, undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, "hidden", value);
  });

  it.each([
    ["an object", { nested: true }, "[object Object]"],
    ["a symbol", Symbol("tag"), "Symbol(tag)"],
  ])("sets %s as its string form", (_name, value, expected) => {
    patchProp(el, "data", null, value, undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, "data", expected);
    expect(fakes.removeAttribute).not.toHaveBeenCalled();
  });

  it("replaces a string with the string form of an object that follows it", () => {
    patchProp(el, "data", null, "old", undefined, null);
    patchProp(el, "data", "old", { nested: true }, undefined, null);

    expect(fakes.setAttribute).toHaveBeenLastCalledWith(1, "data", "[object Object]");
    expect(fakes.removeAttribute).not.toHaveBeenCalled();
  });

  it.each([null, undefined])("removes the attribute when the value turns %s", (value) => {
    patchProp(el, "label", null, "hello", undefined, null);
    patchProp(el, "label", "hello", value, undefined, null);

    expect(fakes.removeAttribute).toHaveBeenCalledExactlyOnceWith(1, "label");
  });

  it.each([
    "checked",
    "selected",
    "required",
    "multiple",
    "disabled",
    "hidden",
    "inert",
    "allowfullscreen",
    "formnovalidate",
    "ismap",
    "itemscope",
    "nomodule",
    "novalidate",
    "readonly",
  ])("removes %s when it turns false", (name) => {
    patchProp(el, name, true, false, undefined, null);

    expect(fakes.removeAttribute).toHaveBeenCalledExactlyOnceWith(1, name);
    expect(fakes.setAttribute).not.toHaveBeenCalled();
  });

  it("removes a boolean attribute that turns 0", () => {
    patchProp(el, "hidden", true, 0, undefined, null);

    expect(fakes.removeAttribute).toHaveBeenCalledExactlyOnceWith(1, "hidden");
    expect(fakes.setAttribute).not.toHaveBeenCalled();
  });

  it("keeps a boolean attribute set to an empty string", () => {
    patchProp(el, "hidden", null, "", undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, "hidden", "");
    expect(fakes.removeAttribute).not.toHaveBeenCalled();
  });

  it("keeps a false boolean on any other name as an attribute", () => {
    patchProp(el, "aria-hidden", true, false, undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledWith(1, "aria-hidden", false);
    expect(fakes.removeAttribute).not.toHaveBeenCalled();
  });
});

describe("value", () => {
  it.each([null, undefined])("writes an empty string and removes the attribute for %s", (value) => {
    const target = { __node_id: 1, value: "old" } as unknown as Element;

    patchProp(target, "value", "old", value, undefined, null);

    expect(Reflect.get(target, "value")).toBe("");
    expect(fakes.removeAttribute).toHaveBeenCalledExactlyOnceWith(1, "value");
  });

  it("writes a string and removes nothing", () => {
    const target = { __node_id: 1, value: "old" } as unknown as Element;

    patchProp(target, "value", "old", "new", undefined, null);

    expect(Reflect.get(target, "value")).toBe("new");
    expect(fakes.removeAttribute).not.toHaveBeenCalled();
  });
});

describe("aria properties", () => {
  /** An element whose `ariaLabel` and `ariaLabelledByElements` are plain properties. */
  const withAria = (label: string | null): Element =>
    ({ __node_id: 1, ariaLabel: label, ariaLabelledByElements: null }) as unknown as Element;

  it("assigns a string to the property", () => {
    const target = withAria(null);

    patchProp(target, "ariaLabel", null, "x", undefined, null);

    expect(target.ariaLabel).toBe("x");
    expect(fakes.setAttribute).not.toHaveBeenCalled();
  });

  it.each([null, undefined])(
    "assigns an empty string for %s to a property that reads text",
    (value) => {
      const target = withAria("x");

      patchProp(target, "ariaLabel", "x", value, undefined, null);

      expect(target.ariaLabel).toBe("");
    },
  );

  it("assigns null for an absent value to a property that reads null", () => {
    const target = withAria(null);

    patchProp(target, "ariaLabel", null, undefined, undefined, null);

    expect(target.ariaLabel).toBeNull();
  });

  it("assigns a list to a list property", () => {
    const target = withAria(null);
    const list = [target];

    patchProp(target, "ariaLabelledByElements", null, list, undefined, null);

    expect(target.ariaLabelledByElements).toBe(list);
  });

  it("assigns the property of a MathML element", () => {
    const target = withAria(null);

    patchProp(target, "ariaLabel", null, "x", "mathml", null);

    expect(target.ariaLabel).toBe("x");
  });

  it("sends the key of an SVG element to the attribute path", () => {
    const target = withAria(null);

    patchProp(target, "ariaLabel", null, "x", "svg", null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, "ariaLabel", "x");
    expect(target.ariaLabel).toBeNull();
  });

  it("sends a key the element lacks to the attribute path", () => {
    patchProp(el, "ariaFoo", null, "x", undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, "ariaFoo", "x");
  });

  it.each(["role", "aria-label"])("keeps %s on the attribute path", (key) => {
    const target = { ...withAria(null), role: null, "aria-label": null } as unknown as Element;

    patchProp(target, key, null, "x", undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, key, "x");
  });
});
