// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import type { RendererOptions } from "@vue/runtime-core";

import type { RendererCore, Element, Node } from "../rendererCore.mts";

/** {@link createNodeOps}'s return shape. */
export type NodeOps = Omit<RendererOptions<Node, Element>, "patchProp">;

/**
 * `@vue/runtime-core`'s {@link RendererOptions}`<Node, Element>`,
 * minus `patchProp`. This is the host-node lifecycle half of `incajs/vue`'s custom
 * renderer.
 * @param core - the incajs bindings to drive the native tree through
 */
export function createNodeOps(core: RendererCore): NodeOps {
  return {
    // Vue's other `createElement` parameters (namespace, `is`, initial props) are ignored.
    createElement: core.createElementNode,
    createText: core.createTextNode,
    createComment: core.createCommentNode,
    setText: core.setText,
    setElementText: core.setElementText,
    insert: core.insert,
    insertStaticContent: core.insertStaticContent,
    remove: core.remove,
    parentNode: core.parentNode,
    nextSibling: core.nextSibling,

    /**
     * Marks `el` with the empty attribute `id`. A scoped style rule selects the
     * elements of its component through it.
     * @param el - the element of a component with scoped styles
     * @param id - the attribute name Vue generated for the component
     */
    setScopeId: (el: Element, id: string): void => core.native().setAttribute(el.__node_id, id, ""),

    /**
     * Finds the target of a `Teleport` whose `to` is a selector.
     * @param selector - the selector of the target
     * @returns the first element in the document that matches, or `null`
     */
    querySelector: (selector: string): Element | null =>
      core.documentHandle().querySelector(selector),
  };
}

type Creators = Pick<NodeOps, "createElement" | "createText">;

/**
 * The creators of `ops` that hold the node they create and release the hold
 * once the returned handle is collected.
 * @param core - the incajs bindings the holds go through
 * @param ops - the creators to wrap
 * @returns held versions of `createElement` and `createText`
 */
export function createHeldNodeOps(core: RendererCore, ops: Creators): Creators {
  const hold = <N extends Node>(node: N): N => {
    core.native().holdNode(node.__node_id);
    core.releaseWhenCollected(node);
    return node;
  };
  // Read now: the caller may assign the result over `ops`.
  const { createElement, createText } = ops;
  return {
    createElement: (tag) => hold(createElement(tag)),
    createText: (text) => hold(createText(text)),
  };
}
