// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import { createElementNode } from "../../src/element/handle.mts";
import { isHeld, markFreed, nodeOf, prototypes } from "../../src/element/lifecycle.mts";
import { insert } from "../../src/element/treeOps.mts";
import { installFakeHost } from "../fakeHost.mts";
import { collectSentinel } from "../gc.mts";
import { nativeStub } from "../setup.mts";
import type { Element, HTMLOptionElement, HTMLSelectElement } from "../../src/element/types.mts";
import type { OptionsEdit } from "../../src/ffi/types.mts";
import type { FakeHost } from "../fakeHost.mts";

let fake: FakeHost;

/** The edit that moves nothing. */
const UNMOVED: OptionsEdit = [null, []];

/** The writes the collection and the select send to the host. */
const writes = {
  setOptionsLength: vi.fn<() => OptionsEdit>(() => UNMOVED),
  setOptionAt: vi.fn<() => OptionsEdit>(() => UNMOVED),
  addOption: vi.fn<() => OptionsEdit>(() => UNMOVED),
  removeOptionAt: vi.fn<() => OptionsEdit>(() => UNMOVED),
};

const insertNodes = vi.fn<() => null>(() => null);

/** The ids of the children of `id` in the host that are `option` elements. */
const optionIds = (id: number): number[] =>
  fake.nodes.get(id)?.children.filter((child) => fake.nodes.get(child)!.tag === "option") ?? [];

beforeEach(() => {
  vi.clearAllMocks();
  fake = installFakeHost();
  vi.stubGlobal(
    "__inca_native__",
    nativeStub({
      ...fake.natives,
      ...writes,
      insertNodes,
      selectOptions: (id: number) => optionIds(id),
      selectedOptions: (id: number) => optionIds(id).slice(1),
      selectedOptionCount: (id: number) => optionIds(id).slice(1).length,
      selectedOptionAt: (id: number, index: number) => optionIds(id).slice(1)[index] ?? null,
      optionAt: (id: number, index: number) => optionIds(id)[index] ?? null,
      namedOption: (id: number, name: string) =>
        optionIds(id).find((option) => fake.nodes.get(option)!.attrs.get("id") === name) ?? null,
      selectForm: () => null,
      selectLabels: (id: number) => [...fake.nodes.keys()].filter((key) => key === id),
      optionForm: () => null,
    } as never),
  );
});

/** A `select` with the options `a` and `b`. */
function make(): [HTMLSelectElement, HTMLOptionElement, HTMLOptionElement] {
  const select = createElementNode("select") as HTMLSelectElement;
  const [a, b] = ["a", "b"].map((id) => {
    const option = createElementNode("option") as HTMLOptionElement;
    option.setAttribute("id", id);
    insert(option, select);
    return option;
  }) as [HTMLOptionElement, HTMLOptionElement];
  return [select, a, b];
}

describe("the options of a select", () => {
  it("are one live collection", () => {
    const [select, a, b] = make();
    const { options } = select;

    insert(createElementNode("option"), select);

    expect(select.options).toBe(options);
    expect([options.length, options[0], options.item(1), options.namedItem("b")]).toEqual([
      3,
      a,
      b,
      b,
    ]);
    expect(Object.prototype.toString.call(options)).toBe("[object HTMLOptionsCollection]");
  });

  it("send each write to the host", () => {
    const [select, a] = make();
    const { options } = select;
    const id = select.__node_id;

    options.length = 5;
    options[1] = a;
    Reflect.set(options, "0", null);
    options.add(a, 1);
    options.remove(1);

    expect(writes.setOptionsLength).toHaveBeenCalledWith(id, 5);
    expect(writes.setOptionAt.mock.calls).toEqual([
      [id, 1, a.__node_id],
      [id, 0, null],
    ]);
    expect(writes.addOption).toHaveBeenCalledWith(id, a.__node_id, 1);
    expect(writes.removeOptionAt).toHaveBeenCalledWith(id, 1);
  });

  it("fetch one id for a read by index", () => {
    const [select, , b] = make();
    const { options } = select;
    Reflect.set(globalThis.__inca_native__, "selectOptions", () => {
      throw new Error("the whole list was fetched");
    });

    expect([options[1], options.item(1)]).toEqual([b, b]);
  });

  it("run the indexed setter for a data define of an index", () => {
    const [select, a] = make();

    Object.defineProperty(select.options, "1", { value: a });

    expect(writes.setOptionAt).toHaveBeenCalledWith(select.__node_id, 1, a.__node_id);
  });

  it("refuse an accessor define of an index", () => {
    const [select, a] = make();

    expect(() => Object.defineProperty(select.options, "1", { get: () => a })).toThrow(TypeError);
    expect(writes.setOptionAt).not.toHaveBeenCalled();
  });

  it("pass selectedIndex through to the select", () => {
    const [select] = make();
    Object.defineProperty(select, "selectedIndex", { value: 1, writable: true });
    const read = select.options.selectedIndex;

    select.options.selectedIndex = 0;

    expect([read, select.selectedIndex]).toEqual([1, 0]);
  });

  it("find the first selected option whose id or name matches", () => {
    const [select, , b] = make();
    b.setAttribute("name", "c");
    const c = createElementNode("option") as HTMLOptionElement;
    c.setAttribute("id", "c");
    insert(c, select);

    expect(select.selectedOptions.namedItem("c")).toBe(b);
  });

  it("list the ids and names of the selected options as own keys", () => {
    const [select, , b] = make();
    b.setAttribute("name", "n");

    expect(Object.getOwnPropertyNames(select.selectedOptions)).toEqual(["0", "b", "n"]);
  });

  it("refuse a value that is no node with a TypeError", () => {
    const [select] = make();

    expect(() => Reflect.set(select.options, "0", {})).toThrow(TypeError);
    expect(() => select.add("x" as never)).toThrow(TypeError);
  });

  it("list the selected options in one live collection", () => {
    const [select, , b] = make();

    expect([...select.selectedOptions]).toEqual([b]);
    expect(select.selectedOptions).toBe(select.selectedOptions);
  });
});

/** Makes the next `write` report that it moved `moved` below `top` and removed `removed`. */
function edits(
  write: keyof typeof writes,
  top: number,
  moved: number[],
  removed: number[] = [],
): void {
  writes[write].mockReturnValueOnce([[top, moved], removed.map((id) => [id])]);
}

describe("an edit of the options", () => {
  it("lets the select keep the handle of an option it moved", async () => {
    const select = createElementNode("select") as HTMLSelectElement;
    const id = (() => {
      const option = createElementNode("option") as HTMLOptionElement;
      edits("addOption", select.__node_id, [option.__node_id]);
      select.add(option);
      return option.__node_id;
    })();

    await collectSentinel();

    expect(nodeOf(id)?.__node_id).toBe(id);
  });

  it("holds an option it removed", () => {
    const [select, a] = make();
    edits("removeOptionAt", select.__node_id, [], [a.__node_id]);

    select.remove(0);

    expect(isHeld(a)).toBe(true);
  });
});

describe("a collection of a select", () => {
  it.each(["options", "selectedOptions", "labels"] as const)(
    "%s keeps the select",
    async (name) => {
      const [collection, id] = (() => {
        const select = createElementNode("select") as HTMLSelectElement;
        return [select[name], select.__node_id];
      })();

      await collectSentinel();

      expect(collection).toBeDefined();
      expect(nodeOf(id)?.__node_id).toBe(id);
    },
  );
});

describe("the members of a select", () => {
  it("iterate the options", () => {
    const select = createElementNode("select") as HTMLSelectElement;
    const option = createElementNode("option") as HTMLOptionElement;
    insert(option, select);
    Object.defineProperty(select, "0", { value: option });

    expect([...select]).toEqual([option]);
  });

  it("read an option by item() and name", () => {
    const [select, a, b] = make();

    expect([select.item(1), select.item(9), select.namedItem("a")]).toEqual([b, null, a]);
  });

  it("send each write to the host", () => {
    const [select, a] = make();
    const id = select.__node_id;

    select.length = 0;
    globalThis.__inca_set_option__(id, 2, a);
    globalThis.__inca_set_option__(id, 1, null);
    select.add(a);
    select.remove(0);

    expect(writes.setOptionsLength).toHaveBeenCalledWith(id, 0);
    expect(writes.setOptionAt.mock.calls).toEqual([
      [id, 2, a.__node_id],
      [id, 1, null],
    ]);
    expect(writes.addOption).toHaveBeenCalledWith(id, a.__node_id, undefined);
    expect(writes.removeOptionAt).toHaveBeenCalledWith(id, 0);
  });

  it("remove the select itself on remove() with no argument", () => {
    const [select] = make();

    select.remove();

    expect(insertNodes).toHaveBeenCalledWith(select.__node_id, "replaceWith", []);
    expect(writes.removeOptionAt).not.toHaveBeenCalled();
  });

  it("give one live list of labels", () => {
    const [select] = make();

    expect(select.labels).toBe(select.labels);
    expect([...select.labels]).toEqual([select]);
  });

  it.each([
    ["a select", "selectForm", (select: HTMLSelectElement) => select.form],
    ["an option", "optionForm", (_: HTMLSelectElement, option: HTMLOptionElement) => option.form],
  ])("give the handle of the form of %s", (_name, lookup, read) => {
    const [select, a] = make();
    const form = createElementNode("form");
    Reflect.set(globalThis.__inca_native__, lookup, () => form.__node_id);

    expect(read(select, a)).toBe(form);
  });

  it("throw a TypeError on a receiver of another tag", () => {
    const proto = prototypes().HTMLSelectElement;

    expect(() => Reflect.get(proto, "options", createElementNode("div"))).toThrow(TypeError);
  });
});

describe("the text setter of an option", () => {
  it("replaces every child with one text node", () => {
    const [, a] = make();
    insert(createElementNode("div"), a);

    a.text = "a<b";

    const children = fake.nodes.get(a.__node_id)!.children;
    expect(children.map((id) => fake.nodes.get(id)!.data)).toEqual(["a<b"]);
  });

  it("ignores an assignment to a freed option", () => {
    const [, a] = make();
    insert(createElementNode("div") as Element, a);
    markFreed([a.__node_id]);

    a.text = "x";

    expect(fake.nodes.get(a.__node_id)!.children).toHaveLength(1);
  });
});
