// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { h, nextTick, ref } from "@vue/runtime-core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Ref } from "@vue/runtime-core";

import { document } from "../../src/document.mts";
import { prototypes } from "../../src/element/lifecycle.mts";
import { native } from "../../src/ffi/native.mts";
import { createIncaApp } from "../../src/vue/index.mts";
import { vModelSelect, withDirectives } from "../../src/vue/runtime.mts";
import { adoptElement } from "../adopt.mts";
import { installFakeHost } from "../fakeHost.mts";
import { nativeStub } from "../setup.mts";
import type { Element, HTMLSelectElement } from "../../src/element/types.mts";
import type { NodeId } from "../../src/index.mts";
import type { FakeHost } from "../fakeHost.mts";

let fake: FakeHost;
let root: Element;
/** The ids of the selected options, which stands for the selectedness the host keeps. */
let selected: Set<number>;

const optionIds = (id: number): number[] => fake.nodes.get(id)!.children;

/** Stands for the members of the host that `v-model` reads and writes. */
function defineHostMembers(): void {
  const define = (proto: object, name: string, descriptor: PropertyDescriptor) =>
    Object.defineProperty(proto, name, { configurable: true, enumerable: true, ...descriptor });
  define(prototypes().HTMLOptionElement, "selected", {
    get(this: { __node_id: number }) {
      return selected.has(this.__node_id);
    },
    set(this: { __node_id: number }, value: boolean) {
      if (value) selected.add(this.__node_id);
      else selected.delete(this.__node_id);
    },
  });
  define(prototypes().HTMLOptionElement, "value", {
    get(this: Element) {
      return this.getAttribute("value") ?? "";
    },
    set(this: Element, value: string) {
      this.setAttribute("value", value);
    },
  });
  define(prototypes().HTMLSelectElement, "multiple", {
    get(this: Element) {
      return this.getAttribute("multiple") !== null;
    },
    set(this: Element, value: boolean) {
      if (value) this.setAttribute("multiple", "");
      else this.removeAttribute("multiple");
    },
  });
  define(prototypes().HTMLSelectElement, "selectedIndex", {
    get(this: { __node_id: number }) {
      return optionIds(this.__node_id).findIndex((id) => selected.has(id));
    },
    set(this: { __node_id: number }, index: number) {
      const ids = optionIds(this.__node_id);
      for (const id of ids) selected.delete(id);
      if (ids[index] !== undefined) selected.add(ids[index]);
    },
  });
}

beforeEach(() => {
  selected = new Set();
  fake = installFakeHost();
  vi.stubGlobal(
    "__inca_native__",
    nativeStub({
      ...fake.natives,
      selectOptions: (id: number) => optionIds(id),
      optionAt: (id: number, index: number) => optionIds(id)[index] ?? null,
    } as never),
  );
  defineHostMembers();
  root = adoptElement((native().createNode("div")[0] as { __node_id: NodeId }).__node_id);
  document.body!.appendChild(root);
});

/** Mounts a `select` of the options `1`, `2` and `3` bound to `model`. */
async function mount(
  model: Ref<unknown>,
  modifiers: Record<string, boolean> = {},
  multiple = false,
) {
  const box = ref<HTMLSelectElement | null>(null);
  const App = {
    setup: () => () =>
      withDirectives(
        h(
          "select",
          {
            ref: box,
            multiple,
            "onUpdate:modelValue": (value: unknown) => (model.value = value),
          },
          ["1", "2", "3"].map((value) => h("option", { value })),
        ),
        [[vModelSelect, model.value, "", modifiers]],
      ),
  };
  createIncaApp(App).mount(root);
  await nextTick();
  return box.value!;
}

/** Which of the options of `select` are selected. */
const states = (select: HTMLSelectElement): boolean[] =>
  optionIds(select.__node_id).map((id) => selected.has(id));

/** Chooses the options at `indices` as the user does, and fires `change`. */
function choose(select: HTMLSelectElement, ...indices: number[]): void {
  const ids = optionIds(select.__node_id);
  selected = new Set(indices.map((index) => ids[index]!));
  for (const id of fake.nodes.get(select.__node_id)!.listeners) {
    if (fake.registrations.get(id)!.event === "change") fake.callbacks.get(id)!({ target: select });
  }
}

describe("v-model on a select", () => {
  it("selects the bound value on mount", async () => {
    const select = await mount(ref("2"));

    expect(states(select)).toEqual([false, true, false]);
  });

  it("writes the choice of the user into the model", async () => {
    const model = ref<unknown>("1");
    const select = await mount(model);

    choose(select, 2);

    expect(model.value).toBe("3");
  });

  it("selects the option of a changed model", async () => {
    const model = ref("1");
    const select = await mount(model);

    model.value = "3";
    await nextTick();

    expect(states(select)).toEqual([false, false, true]);
  });

  it("writes a number with .number", async () => {
    const model = ref<unknown>(1);
    const select = await mount(model, { number: true });

    choose(select, 1);

    expect(model.value).toBe(2);
  });

  it("binds an array on a multiple select", async () => {
    const model = ref<unknown>(["1", "3"]);
    const select = await mount(model, {}, true);

    expect(states(select)).toEqual([true, false, true]);
    choose(select, 1, 2);
    expect(model.value).toEqual(["2", "3"]);
  });
});

describe("a selected binding", () => {
  it("sets the property and the attribute", async () => {
    createIncaApp({ setup: () => () => h("option", { selected: true }) }).mount(root);
    await nextTick();

    const id = optionIds(root.__node_id)[0]!;
    expect(selected.has(id)).toBe(true);
    expect(fake.nodes.get(id)!.attrs.has("selected")).toBe(true);
  });
});
