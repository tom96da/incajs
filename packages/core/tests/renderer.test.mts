// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { h, nextTick, reactive, ref } from "@vue/runtime-core";
import { beforeEach, describe, expect, it } from "vitest";
import type { Ref } from "@vue/runtime-core";

import { document } from "../src/document.mts";
import { htmlCollectionOver, namedNodeMapOf, nodeListOf } from "../src/element/collections.mts";
import { native } from "../src/ffi/native.mts";
import { createIncaApp } from "../src/vue/index.mts";
import { vModelText, withDirectives } from "../src/vue/runtime.mts";
import { adoptElement } from "./adopt.mts";
import { installFakeHost } from "./fakeHost.mts";
import { inputValues } from "./setup.mts";
import type { NodeMutationMembers } from "../src/element/nodeMutation.mts";
import type { NodeRelationMembers } from "../src/element/nodeRelations.mts";
import type { ChildNode, ParentNodeMutationMembers } from "../src/element/nodeTypes.mts";
import type { ARIAMixin, DOMTokenList, EventHandlers } from "../src/element/types.mts";
import type { Element, NodeId } from "../src/index.mts";
import type { FakeHost } from "./fakeHost.mts";

/** The handler properties, absent: nothing here reads them. */
const noHandlers = {} as EventHandlers;

/** The mutation members, absent: nothing here calls them. */
const noMutation = {} as Pick<
  Element,
  | keyof NodeMutationMembers
  | keyof NodeRelationMembers
  | keyof ParentNodeMutationMembers
  | keyof ChildNode
>;

/** The ARIA members, absent: nothing here reads them. */
const noAria = {} as ARIAMixin;

let host: FakeHost;

/** The ids of the callbacks registered on `id` for `event`. */
function registered(id: NodeId, event: string): number[] {
  return host.nodes
    .get(id)!
    .listeners.filter((callbackId) => host.registrations.get(callbackId)!.event === event);
}

/**
 * Runs the listeners of `event` along `chain` (root first, target last): the
 * capture ones going down, then the bubble ones going up. Returns the phase
 * the host holds for each callback it ran, in order.
 */
function walk(chain: NodeId[], event: string): { capture: boolean; passive: boolean }[] {
  const ran: { capture: boolean; passive: boolean }[] = [];
  const run = (id: NodeId, capture: boolean): void => {
    for (const callbackId of registered(id, event)) {
      const { capture: held, passive } = host.registrations.get(callbackId)!;
      if (held !== capture) continue;
      ran.push({ capture: held, passive });
      host.callbacks.get(callbackId)!();
    }
  };
  for (const id of chain) run(id, true);
  for (const id of chain.toReversed()) run(id, false);
  return ran;
}

function dispatch(id: NodeId, event: string, payload?: unknown): void {
  const callbackIds = registered(id, event);
  if (callbackIds.length === 0) throw new Error(`no ${event} listener registered`);
  for (const callbackId of callbackIds) {
    const callback = host.callbacks.get(callbackId);
    if (callback === undefined) throw new Error(`no callback registered as ${callbackId}`);
    callback(payload);
  }
}

describe("incajs/vue renderer, driven end to end through real core internals", () => {
  let nodes: FakeHost["nodes"];
  let root: Element;

  beforeEach(() => {
    host = installFakeHost();
    nodes = host.nodes;
    const rootId = (native().createNode("root")[0] as { __node_id: NodeId }).__node_id;
    const target = adoptElement(rootId);
    root = {
      ...noHandlers,
      ...noMutation,
      ...noAria,
      innerHTML: "",
      outerHTML: "",
      insertAdjacentHTML: () => {},
      getAttribute: () => null,
      setAttribute: () => {},
      hasAttribute: () => false,
      removeAttribute: () => {},
      getAttributeNames: () => [],
      attributes: namedNodeMapOf(
        () => [],
        () => null,
      ),
      __node_id: rootId,
      id: "",
      className: "",
      classList: {} as DOMTokenList,
      kind: "element",
      tagName: "DIV",
      localName: "div",
      namespaceURI: "http://www.w3.org/1999/xhtml",
      prefix: null,
      closest: () => null,
      querySelector: () => null,
      querySelectorAll: () => nodeListOf(() => []),
      parentElement: null,
      nodeType: 1,
      nodeName: "DIV",
      nodeValue: null,
      textContent: "",
      isConnected: false,
      ownerDocument: document,
      parentNode: null,
      firstChild: null,
      lastChild: null,
      previousSibling: null,
      nextSibling: null,
      childNodes: nodeListOf(() => []),
      hasChildNodes: () => false,
      firstElementChild: null,
      lastElementChild: null,
      childElementCount: 0,
      previousElementSibling: null,
      nextElementSibling: null,
      children: htmlCollectionOver({
        length: () => 0,
        at: () => null,
        named: () => null,
        names: () => [],
      }),
      contains: () => false,
      matches: () => false,
      setPointerCapture: () => {},
      releasePointerCapture: () => {},
      hasPointerCapture: () => false,
      addEventListener: target.addEventListener.bind(target),
      removeEventListener: target.removeEventListener.bind(target),
      dispatchEvent: target.dispatchEvent.bind(target),
      getBoundingClientRect: () => new DOMRect(),
      clientWidth: 0,
      clientHeight: 0,
      clientLeft: 0,
      clientTop: 0,
      scrollLeft: 0,
      scrollTop: 0,
      scrollWidth: 0,
      scrollHeight: 0,
      scroll: () => Promise.resolve(),
      scrollTo: () => Promise.resolve(),
      scrollBy: () => Promise.resolve(),
      scrollIntoView: () => Promise.resolve(),
      getRootNode: () => root,
    };
  });

  it("mounts styles, attributes, and text, then reacts to a click", async () => {
    const state = reactive({ count: 0 });
    const App = {
      setup() {
        return () =>
          h(
            "div",
            {
              style: { background: "#000" },
              class: "box",
              onClick: () => state.count++,
            },
            `count: ${state.count}`,
          );
      },
    };

    createIncaApp(App).mount(root);
    await nextTick();

    const rootNode = nodes.get(root.__node_id)!;
    expect(rootNode.children).toHaveLength(1);
    const divId = rootNode.children[0]!;
    const div = nodes.get(divId)!;
    expect(div.style).toEqual({ background: "#000" });
    expect(div.attrs.get("class")).toBe("box");
    expect(div.children).toHaveLength(1);
    const text = nodes.get(div.children[0]!)!;
    expect(text.data).toBe("count: 0");

    dispatch(divId, "click");
    await nextTick();

    expect(nodes.get(div.children[0]!)!.data).toBe("count: 1");
  });

  it("reorders a keyed list via moves, keeping each item's node identity", async () => {
    const state = reactive({ items: [1, 2, 3] });
    const App = {
      setup() {
        return () =>
          h(
            "div",
            null,
            state.items.map((n) => h("div", { key: n, class: `item-${n}` })),
          );
      },
    };

    createIncaApp(App).mount(root);
    await nextTick();

    const containerId = nodes.get(root.__node_id)!.children[0]!;
    const originalOrder = nodes.get(containerId)!.children.slice();
    expect(originalOrder).toHaveLength(3);

    state.items = [3, 1, 2];
    await nextTick();

    const reordered = nodes.get(containerId)!.children;
    expect(reordered).toEqual([originalOrder[2], originalOrder[0], originalOrder[1]]);
  });

  it("keeps the callbacks and the nodes of a removed subtree", async () => {
    const state = reactive({ shown: true });
    const App = {
      setup() {
        return () =>
          h("div", null, [state.shown ? h("div", null, [h("div", { onClick: () => {} })]) : null]);
      },
    };

    createIncaApp(App).mount(root);
    await nextTick();

    const containerId = nodes.get(root.__node_id)!.children[0]!;
    const branchId = nodes.get(containerId)!.children[0]!;
    const leafId = nodes.get(branchId)!.children[0]!;
    expect(host.callbacks.size).toBe(1);

    state.shown = false;
    await nextTick();

    expect(nodes.get(branchId)?.parent).toBeNull();
    expect(
      nodes.has(leafId),
      "Vue removes only the subtree's root, so the descendant leaves with it",
    ).toBe(true);
    expect(host.callbacks.size).toBe(1);
  });

  it("registers .capture and .passive handlers with the host's phase and passivity", async () => {
    const App = {
      setup() {
        return () =>
          h("div", { onClickCapture: () => {} }, [
            h("div", {
              onClick: () => {},
              onClickCapturePassive: () => {},
            }),
          ]);
      },
    };

    createIncaApp(App).mount(root);
    await nextTick();

    const parent = nodes.get(root.__node_id)!.children[0]!;
    const child = nodes.get(parent)!.children[0]!;
    expect(walk([parent, child], "click")).toEqual([
      { capture: true, passive: false }, // parent's onClickCapture
      { capture: true, passive: true }, // child's onClickCapturePassive
      { capture: false, passive: false }, // child's onClick
    ]);
  });

  it("lets a template ref add and remove listeners next to the template's own", async () => {
    const box = ref<Element | null>(null);
    const log: string[] = [];
    const onRef = (): number => log.push("ref");
    const App = {
      setup() {
        return () => h("div", { ref: box, onClick: () => log.push("template") });
      },
    };

    createIncaApp(App).mount(root);
    await nextTick();
    const div = nodes.get(root.__node_id)!.children[0]!;

    box.value!.addEventListener("click", onRef);
    box.value!.addEventListener("click", onRef);
    dispatch(div, "click");
    box.value!.removeEventListener("click", onRef);
    dispatch(div, "click");

    expect(log).toEqual(["template", "ref", "template"]);
    expect(registered(div, "click")).toHaveLength(1);
  });

  it("unbinds a handler that goes away", async () => {
    const state = reactive({ armed: true });
    let clicks = 0;
    const App = {
      setup() {
        return () => h("div", { onClick: state.armed ? () => clicks++ : null });
      },
    };

    createIncaApp(App).mount(root);
    await nextTick();

    const div = nodes.get(root.__node_id)!.children[0]!;
    state.armed = false;
    await nextTick();

    expect(registered(div, "click")).toHaveLength(0);
    expect(host.callbacks.size).toBe(0);
    expect(clicks).toBe(0);
  });
});

describe("v-model on an input", () => {
  let nodes: FakeHost["nodes"];
  let mountRoot: Element;

  beforeEach(() => {
    host = installFakeHost();
    nodes = host.nodes;
    mountRoot = adoptElement((native().createNode("div")[0] as { __node_id: NodeId }).__node_id);
    document.body!.appendChild(mountRoot);
  });

  /** Mounts an `input` bound to `model` with `modifiers`, and returns its node id and handle. */
  async function mountInput(model: Ref<string>, modifiers: Record<string, boolean> = {}) {
    const box = ref<Element | null>(null);
    const App = {
      setup() {
        return () =>
          withDirectives(
            h("input", {
              ref: box,
              "onUpdate:modelValue": (value: string) => (model.value = value),
            }),
            [[vModelText, model.value, "", modifiers]],
          );
      },
    };
    createIncaApp(App).mount(mountRoot);
    await nextTick();
    return { id: nodes.get(mountRoot.__node_id)!.children[0]!, element: box.value! };
  }

  it("writes the model into the input on mount", async () => {
    const { id } = await mountInput(ref("hello"));

    expect(inputValues().get(id)).toBe("hello");
  });

  it("assigns the input's value to the model on input", async () => {
    const model = ref("");
    const { id, element } = await mountInput(model);
    inputValues().set(id, "typed");

    dispatch(id, "input", { target: element });

    expect(model.value).toBe("typed");
  });

  it("keeps the focused input's text when the trimmed model matches it", async () => {
    const model = ref("a ");
    const { id } = await mountInput(model, { trim: true });
    host.focused = id;

    model.value = "a";
    await nextTick();

    expect(inputValues().get(id)).toBe("a ");
  });
});
