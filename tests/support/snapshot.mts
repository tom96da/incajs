// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import type { SnapshotNode } from "../../packages/cli/src/dev-client/automation.mts";

/** The first node under `node` (itself included, depth first) that `predicate` accepts. */
export function find(
  node: SnapshotNode,
  predicate: (candidate: SnapshotNode) => boolean,
): SnapshotNode | undefined {
  if (predicate(node)) return node;
  for (const child of node.children) {
    const hit = find(child, predicate);
    if (hit) return hit;
  }
  return undefined;
}
