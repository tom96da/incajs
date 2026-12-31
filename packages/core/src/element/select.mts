// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// The members of `HTMLSelectElement`, `HTMLOptionElement` and `HTMLOptGroupElement` that JS keeps
// because they give or move handles. The host runs their algorithms.

import { native } from "../ffi/native.mts";
import { attributeText, requireArguments } from "./arguments.mts";
import { htmlCollectionOver, nodeListOf, optionsCollectionOver } from "./collections.mts";
import { childNodeMutationMembers } from "./insertionMembers.mts";
import {
  HTML_ELEMENT_RULE,
  isDestroyed,
  isNode,
  leftSubtrees,
  placed,
  prototypes,
  receiverNode,
} from "./lifecycle.mts";
import { replaceWithText } from "./nodeTree.mts";
import type { OptionsEdit } from "../ffi/types.mts";
import type { NodeId } from "../types.mts";
import type { ItemSource } from "./collections.mts";
import type { HandleBuilders } from "./lifecycle.mts";
import type {
  Element,
  HTMLCollectionOf,
  HTMLElement,
  HTMLFormElement,
  HTMLOptionElement,
  HTMLOptionsCollection,
  HTMLSelectElement,
  NodeListOf,
} from "./types.mts";

type InterfaceName = "HTMLSelectElement" | "HTMLOptionElement";

/** The receiver of a member of `name`, which is a handle of that interface. */
function receiver<T extends Element>(value: unknown, name: InterfaceName): T {
  const node = receiverNode(value, HTML_ELEMENT_RULE);
  if (Object.getPrototypeOf(node) !== prototypes()[name]) {
    throw new TypeError(`the receiver is not an ${name}. call the member on an instance`);
  }
  return node as T;
}

/** Keeps the node table in step with an edit of the options. */
function apply([moved, removed]: OptionsEdit): void {
  if (moved !== null) placed(moved);
  leftSubtrees(removed);
}

/** The id of `value`, which is a node handle. */
function idOf(value: unknown): NodeId {
  if (!isNode(value)) throw new TypeError("the value is not an element. pass an option");
  return value.__node_id;
}

/** `select.options[index] = value`: an `option` takes the place, `null` removes the option. */
function setOption(select: NodeId, index: number, value: unknown): void {
  const option = value === null || value === undefined ? null : idOf(value);
  apply(native().setOptionAt(select, index, option));
}

/** `add()` of a `select` and of its options. */
function addOption(select: NodeId, element: unknown, before: unknown): void {
  apply(native().addOption(select, idOf(element), before));
}

/** The reads of a collection over the ids `list` returns. `named` finds by `id` or `name`. */
function itemsOver(builders: HandleBuilders, list: () => NodeId[]): ItemSource<Element> {
  const at = (id: NodeId): Element => builders.node(id) as Element;
  const all = (): Element[] => list().map(at);
  return {
    length: () => list().length,
    at: (index) => {
      const id = list()[index];
      return id === undefined ? null : at(id);
    },
    named: (name) => {
      if (name === "") return null;
      const found = all().find(
        (item) => item.getAttribute("id") === name || item.getAttribute("name") === name,
      );
      return found ?? null;
    },
    names: () => [
      ...new Set(
        all()
          .flatMap((item) => [item.getAttribute("id"), item.getAttribute("name")])
          .filter((name): name is string => !!name),
      ),
    ],
  };
}

/**
 * Builds the members of `HTMLSelectElement` and defines `__inca_set_option__`, which the host calls
 * for a write of an index of a `select`.
 * @param builders - the lookup of a handle by node id
 * @returns the members, `length` as a setter whose getter the host defines
 */
export function selectMembers(builders: HandleBuilders): object {
  Object.defineProperty(globalThis, "__inca_set_option__", {
    value: setOption,
    configurable: true,
  });
  const self = (value: unknown): HTMLSelectElement =>
    receiver<HTMLSelectElement>(value, "HTMLSelectElement");
  const handleOrNull = <T,>(id: NodeId | null): T | null =>
    id === null ? null : (builders.node(id) as T);
  const options = new WeakMap<HTMLSelectElement, HTMLOptionsCollection>();
  const selected = new WeakMap<HTMLSelectElement, HTMLCollectionOf<HTMLOptionElement>>();
  const labels = new WeakMap<HTMLSelectElement, NodeListOf<HTMLElement>>();
  const { remove } = childNodeMutationMembers();

  const optionsOf = (select: HTMLSelectElement): HTMLOptionsCollection => {
    let found = options.get(select);
    if (found) return found;
    const id = select.__node_id;
    const own = (value: unknown): void => {
      if (value !== found) {
        throw new TypeError("the receiver is not a collection. call it on one");
      }
    };
    found = optionsCollectionOver<HTMLOptionsCollection>(
      {
        ...itemsOver(builders, () => native().selectOptions(id)),
        // One id per read, since `v-model` reads every option of the list by its index.
        length: () => select.length,
        at: (index) => handleOrNull(native().optionAt(id, index)),
        named: (name) => handleOrNull(native().namedOption(id, name)),
      },
      {
        setLength: (length) => apply(native().setOptionsLength(id, length)),
        setAt: (index, value) => setOption(id, index, value),
        members: {
          add(this: unknown, ...args: [element: unknown, before?: unknown]) {
            own(this);
            requireArguments(args, 1, "add");
            addOption(id, args[0], args[1]);
          },
          remove(this: unknown, ...args: [index: unknown]) {
            own(this);
            requireArguments(args, 1, "remove");
            apply(native().removeOptionAt(id, args[0] as number));
          },
          get selectedIndex(): number {
            own(this);
            return select.selectedIndex;
          },
          set selectedIndex(index: number) {
            own(this);
            select.selectedIndex = index;
          },
        },
      },
    );
    options.set(select, found);
    return found;
  };

  const members = {
    get options(): HTMLOptionsCollection {
      return optionsOf(self(this));
    },
    get selectedOptions(): HTMLCollectionOf<HTMLOptionElement> {
      const select = self(this);
      let found = selected.get(select);
      if (!found) {
        // Reads go through the handle, which keeps the `select` alive, and take one id each.
        found = htmlCollectionOver({
          ...itemsOver(builders, () => native().selectedOptions(select.__node_id)),
          length: () => native().selectedOptionCount(select.__node_id),
          at: (index) => handleOrNull(native().selectedOptionAt(select.__node_id, index)),
        }) as HTMLCollectionOf<HTMLOptionElement>;
        selected.set(select, found);
      }
      return found;
    },
    get labels(): NodeListOf<HTMLElement> {
      const select = self(this);
      let found = labels.get(select);
      if (!found) {
        found = nodeListOf(() =>
          native()
            .selectLabels(select.__node_id)
            .map((label) => builders.node(label) as HTMLElement),
        );
        labels.set(select, found);
      }
      return found;
    },
    get form(): HTMLFormElement | null {
      return handleOrNull(native().selectForm(self(this).__node_id));
    },
    set length(length: number) {
      apply(native().setOptionsLength(self(this).__node_id, length));
    },
    item(...args: [index: unknown]) {
      const select = self(this);
      requireArguments(args, 1, "item");
      return handleOrNull(native().optionAt(select.__node_id, (args[0] as number) >>> 0));
    },
    namedItem(...args: [name: unknown]) {
      const select = self(this);
      requireArguments(args, 1, "namedItem");
      return handleOrNull(native().namedOption(select.__node_id, `${args[0] as string}`));
    },
    add(...args: [element: unknown, before?: unknown]) {
      const select = self(this);
      requireArguments(args, 1, "add");
      addOption(select.__node_id, args[0], args[1]);
    },
    remove(...args: [index?: unknown]) {
      const select = self(this);
      if (args.length === 0) remove.call(select);
      else apply(native().removeOptionAt(select.__node_id, args[0] as number));
    },
    [Symbol.iterator]: Array.prototype.values,
  };
  Object.defineProperty(members, Symbol.iterator, { enumerable: false });
  return members;
}

/**
 * Builds the members of `HTMLOptionElement`: `form`, and the setter of `text`, whose getter the
 * host defines.
 * @param builders - the lookup of a handle by node id
 * @returns the members
 */
export function optionMembers(builders: HandleBuilders): Pick<HTMLOptionElement, "form" | "text"> {
  const self = (value: unknown): HTMLOptionElement =>
    receiver<HTMLOptionElement>(value, "HTMLOptionElement");
  return {
    get form(): HTMLFormElement | null {
      const id = native().optionForm(self(this).__node_id);
      return id === null ? null : (builders.node(id) as HTMLFormElement);
    },
    set text(value: string) {
      const option = self(this);
      const text = attributeText(value);
      if (!isDestroyed(option)) replaceWithText(option, text);
    },
  } as Pick<HTMLOptionElement, "form" | "text">;
}
