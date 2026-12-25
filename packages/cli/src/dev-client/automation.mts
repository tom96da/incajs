// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// The requests of an automation-feature host, imported by the repository's tests only.

import type { HostClient } from "./client.mts";

/** A box in logical pixels. */
export interface SnapshotBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** The states of an element that are set. A state that is off or absent is left out. */
export interface SnapshotStates {
  disabled?: true;
  checked?: boolean | "mixed";
  pressed?: boolean | "mixed";
  expanded?: boolean;
  selected?: boolean;
  required?: true;
  readOnly?: true;
  invalid?: true | "grammar" | "spelling";
  busy?: true;
  current?: true | "page" | "step" | "location" | "date" | "time";
}

/** A node of the window's tree. */
export interface SnapshotNode {
  /** The node's id, the one `click` takes. */
  id: number;
  /** The tag name, `#text` for a text node. */
  tag: string;
  /** The content of a text node, `null` for every other node. */
  text: string | null;
  /** The role of an element, `null` for an element without one and for a text node. */
  role: string | null;
  /** The accessible name of an element, `""` when it has none, `null` for a text node. */
  name: string | null;
  /** The accessible description of an element, `""` when it has none, `null` for a text node. */
  description: string | null;
  /** The states of an element that are set, `null` for a text node. */
  states: SnapshotStates | null;
  /** The checkedness of a checkbox or radio button, absent for every other node. */
  checked?: boolean;
  /** The node's attributes. */
  attributes: Record<string, string | number | boolean>;
  /**
   * The border box of an element or the box of a text node's text, in window coordinates, from the
   * last drawn frame. `null` for a node that frame did not draw.
   */
  bounds: SnapshotBounds | null;
  /** The child nodes in order. */
  children: SnapshotNode[];
}

/**
 * Clicks the center of a node's box, or of its nearest ancestor with a box.
 *
 * @param host - the client of a host built with the automation feature
 * @param node - the id of the node
 * @param timeoutMs - how long to wait for the answer
 * @returns resolves once the click has run
 */
export async function click(host: HostClient, node: number, timeoutMs?: number): Promise<void> {
  await host.call("click", { node }, timeoutMs);
}

/** One step of {@link type}. */
export type TypeStep =
  /** Presses the keys of `text`, one key per character. */
  | { kind: "text"; text: string }
  /** Sets the composition of the focused text control to `text`. */
  | { kind: "mark"; text: string }
  /** Replaces the composition of the focused text control with `text` and ends it. */
  | { kind: "commit"; text: string }
  /** Ends the composition of the focused text control and keeps its text. */
  | { kind: "unmark" };

/**
 * Types into the focused node, through key presses and the input method.
 *
 * @param host - the client of a host built with the automation feature
 * @param steps - the steps to run in order
 * @param node - the id of a node to focus first
 * @param timeoutMs - how long to wait for the answer
 * @returns resolves once every step has run
 */
export async function type(
  host: HostClient,
  steps: TypeStep[],
  node?: number,
  timeoutMs?: number,
): Promise<void> {
  await host.call("type", { node, steps }, timeoutMs);
}

/**
 * Reads the window's node tree.
 *
 * @param host - the client of a host built with the automation feature
 * @param timeoutMs - how long to wait for the answer
 * @returns the root node, or `null` when the document has no drawn document element
 */
export async function snapshot(host: HostClient, timeoutMs?: number): Promise<SnapshotNode | null> {
  return (await host.call("snapshot", undefined, timeoutMs)) as SnapshotNode | null;
}

/**
 * Runs the queued jobs and frame callbacks, then draws a frame.
 *
 * @param host - the client of a host built with the automation feature
 * @param timeoutMs - how long to wait for the answer
 * @returns resolves once the frame is drawn
 */
export async function waitIdle(host: HostClient, timeoutMs?: number): Promise<void> {
  await host.call("waitIdle", undefined, timeoutMs);
}
