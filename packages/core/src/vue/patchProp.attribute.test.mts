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

/** An element with the id of its node and no other member. */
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

describe("properties", () => {
  /** An element of the tag `tagName` that has the properties `props`. */
  const withProps = (tagName: string, props: Record<string, unknown>): Element =>
    ({ __node_id: 1, tagName, ...props }) as unknown as Element;

  it("assigns the property of an element that has it", () => {
    const target = withProps("INPUT", { defaultValue: "old" });

    patchProp(target, "defaultValue", "old", "new", undefined, null);

    expect(Reflect.get(target, "defaultValue")).toBe("new");
    expect(fakes.setAttribute).not.toHaveBeenCalled();
  });

  it("goes to the attribute path on an element that lacks the property", () => {
    const target = withProps("INPUT", {});

    patchProp(target, "defaultValue", null, "x", undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, "defaultValue", "x");
  });

  it.each([
    ["a string", "old", null, ""],
    ["a number", 7, undefined, 0],
  ])(
    "gives %s property its empty value when it is cleared and removes the attribute",
    (_, old, cleared, empty) => {
      const target = withProps("DIV", { size: old });

      patchProp(target, "size", old, cleared, undefined, null);

      expect(Reflect.get(target, "size")).toBe(empty);
      expect(fakes.removeAttribute).toHaveBeenCalledExactlyOnceWith(1, "size");
    },
  );

  it.each([
    ["an empty string", "", true],
    ["null", null, false],
  ])("gives a boolean property the value of %s", (_, value, expected) => {
    const target = withProps("DIV", { flag: !expected });

    patchProp(target, "flag", null, value, undefined, null);

    expect(Reflect.get(target, "flag")).toBe(expected);
    expect(fakes.removeAttribute).not.toHaveBeenCalled();
  });

  it("keeps an empty string for a string property and removes nothing", () => {
    const target = withProps("DIV", { title: "old" });

    patchProp(target, "title", "old", "", undefined, null);

    expect(Reflect.get(target, "title")).toBe("");
    expect(fakes.removeAttribute).not.toHaveBeenCalled();
  });

  it.each([
    ["spellcheck", "DIV"],
    ["draggable", "DIV"],
    ["translate", "DIV"],
    ["autocorrect", "DIV"],
    ["form", "INPUT"],
    ["sandbox", "IFRAME"],
    ["list", "INPUT"],
    ["type", "TEXTAREA"],
    ["width", "IMG"],
    ["height", "CANVAS"],
  ])("sets %s of a %s as an attribute although it has the property", (key, tag) => {
    const target = withProps(tag, { [key]: "old" });

    patchProp(target, key, null, "x", undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, key, "x");
    expect(Reflect.get(target, key)).toBe("old");
  });

  it.each([
    ["width", "DIV"],
    ["type", "INPUT"],
    ["list", "TEXTAREA"],
  ])("assigns %s of a %s as a property", (key, tag) => {
    const target = withProps(tag, { [key]: "old" });

    patchProp(target, key, null, "x", undefined, null);

    expect(Reflect.get(target, key)).toBe("x");
    expect(fakes.setAttribute).not.toHaveBeenCalled();
  });

  it("sets a key of an SVG element as an attribute", () => {
    const target = withProps("svg", { fill: "old" });

    patchProp(target, "fill", null, "red", "svg", null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, "fill", "red");
    expect(Reflect.get(target, "fill")).toBe("old");
  });

  it("assigns textContent of an SVG element as a property", () => {
    const target = withProps("svg", { textContent: "old" });

    patchProp(target, "textContent", null, "new", "svg", null);

    expect(Reflect.get(target, "textContent")).toBe("new");
    expect(fakes.setAttribute).not.toHaveBeenCalled();
  });

  it.each([
    ["innerHTML", null],
    ["textContent", undefined],
  ])("leaves %s alone for %s", (key, value) => {
    const target = withProps("DIV", { [key]: "old" });

    patchProp(target, key, "old", value, undefined, null);

    expect(Reflect.get(target, key)).toBe("old");
    expect(fakes.removeAttribute).not.toHaveBeenCalled();
  });

  it("sends a boolean attribute to the attribute path although the element has it", () => {
    const target = withProps("DIV", { hidden: false });

    patchProp(target, "hidden", null, true, undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, "hidden", "");
    expect(Reflect.get(target, "hidden")).toBe(false);
  });

  it("warns once about a value that a property cannot take", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const target = withProps("DIV", {});
    Object.defineProperty(target, "readonlyProp", { get: () => "old" });

    expect(() => patchProp(target, "readonlyProp", null, "x", undefined, null)).not.toThrow();

    expect(warn).toHaveBeenCalledOnce();
    warn.mockRestore();
  });

  it("stays silent when a cleared value meets a property without a setter", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const target = withProps("DIV", {});
    Object.defineProperty(target, "readonlyProp", { get: () => "old" });

    patchProp(target, "readonlyProp", "old", null, undefined, null);

    expect(warn).not.toHaveBeenCalled();
    expect(fakes.removeAttribute).toHaveBeenCalledExactlyOnceWith(1, "readonlyProp");
    warn.mockRestore();
  });

  it("assigns a key with a dot as a property whether or not the element has it", () => {
    const target = withProps("DIV", {});

    patchProp(target, ".custom", null, "x", undefined, null);

    expect(Reflect.get(target, "custom")).toBe("x");
    expect(fakes.setAttribute).not.toHaveBeenCalled();
  });

  it("sets a key with a caret as an attribute although the element has the property", () => {
    const target = withProps("DIV", { title: "old" });

    patchProp(target, "^title", null, "x", undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, "title", "x");
    expect(Reflect.get(target, "title")).toBe("old");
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

  it("assigns role as a property because the element has it", () => {
    const target = { ...withAria(null), role: null } as unknown as Element;

    patchProp(target, "role", null, "x", undefined, null);

    expect(Reflect.get(target, "role")).toBe("x");
    expect(fakes.setAttribute).not.toHaveBeenCalled();
  });

  it("keeps aria-label on the attribute path because no property has that name", () => {
    patchProp(withAria(null), "aria-label", null, "x", undefined, null);

    expect(fakes.setAttribute).toHaveBeenCalledExactlyOnceWith(1, "aria-label", "x");
  });
});
