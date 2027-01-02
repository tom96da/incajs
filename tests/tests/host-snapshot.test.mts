// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// Drives the real `inca-host` binary and a real Vite dev server: the snapshot of a Vue app carries
// the description and the states of its elements.

import { access, mkdir, mkdtemp, realpath, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { Writable } from "node:stream";

import { dedent } from "ts-dedent";
import { afterAll, beforeAll, expect, it, onTestFailed, vi } from "vitest";

import { click, snapshot, waitIdle } from "../../packages/cli/src/dev-client/automation.mts";
import { HostClient } from "../../packages/cli/src/dev-client/client.mts";
import { resolveTestHostBin } from "../support/hostBin.mts";
import { find } from "../support/snapshot.mts";
import { bundler, frontend } from "../support/stack.mts";
import type { SnapshotNode } from "../../packages/cli/src/dev-client/automation.mts";
import type { HmrChannel } from "../../packages/cli/src/types.mts";

/** How long the host may take to answer a request before the test gives up. */
const REQUEST_TIMEOUT_MS = 10_000;
/** Generous: a real process spawn and a real dev server sit in the loop. */
const WAIT_TIMEOUT_MS = 30_000;

const ENTRY_MTS = dedent`
  import { createIncaApp } from "incajs/vue";
  import App from "./App.vue";

  createIncaApp(App).mount();
`;

const APP_VUE = dedent`
  <script setup>
  import { ref } from "vue";

  const agreed = ref(false);
  const open = ref(false);
  </script>

  <template>
    <div>
      <div role="checkbox" :aria-checked="agreed" @click="agreed = !agreed">Agree</div>
      <button :aria-expanded="open" @click="open = !open">Menu</button>
      <button disabled>Save</button>
      <input aria-label="Email" aria-describedby="hint" />
      <p id="hint">{{ agreed ? "Thanks" : "Required" }}</p>
    </div>
  </template>
`;

const repoRoot = path.resolve(import.meta.dirname, "../..");
const hostBin = resolveTestHostBin();
const scratchRoot = path.join(import.meta.dirname, "tmp", "host-snapshot");
let channel: HmrChannel | undefined;
let hostClient: HostClient | undefined;
let stderrText = "";

beforeAll(async () => {
  const outputs = [
    path.join(repoRoot, "packages/core/dist"),
    path.join(repoRoot, "packages/cli/dist/vite-runtime.js"),
  ];
  for (const p of outputs) {
    await access(p).catch(() => {
      throw new Error(
        `missing build output: ${p}. run \`pnpm --filter incajs --filter @incajs/cli build\` first`,
      );
    });
  }
  await mkdir(scratchRoot, { recursive: true });
  const dir = await realpath(await mkdtemp(path.join(scratchRoot, "app-")));
  const entry = path.join(dir, "entry.mts");
  await writeFile(path.join(dir, "App.vue"), APP_VUE);
  await writeFile(entry, ENTRY_MTS);

  const silent = new Writable({
    write(_chunk, _encoding, callback) {
      callback();
    },
  });
  channel = await bundler.hmr!({
    frontend,
    entry,
    cwd: dir,
    stdout: silent,
    stderr: silent,
    quiet: true,
    notify: (payload) => {
      hostClient?.notify("vite", payload);
    },
    reload: () => undefined,
    onError: () => undefined,
  });
  const started = new HostClient({
    entryFile: channel.entryFile,
    hostBin,
    onStderr: (line) => {
      stderrText += line;
    },
    integrations: { vite: (params) => channel?.dispatch(params) },
  });
  await started.start();
  // A watcher event that comes before the host has started has no child to reach.
  hostClient = started;
}, WAIT_TIMEOUT_MS + 10_000);

afterAll(async () => {
  try {
    await channel?.close();
  } finally {
    await hostClient?.stop();
    await rm(scratchRoot, { recursive: true, force: true });
  }
});

it(
  "the snapshot reflects the attributes that a click changes",
  async () => {
    const client = hostClient!;
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    const read = async (predicate: (node: SnapshotNode) => boolean) => {
      await waitIdle(client, REQUEST_TIMEOUT_MS);
      return find((await snapshot(client, REQUEST_TIMEOUT_MS))!, predicate)!;
    };
    const named = (name: string) => (node: SnapshotNode) => node.name === name;

    await vi.waitFor(async () => expect(await read(named("Agree"))).toBeDefined(), {
      timeout: WAIT_TIMEOUT_MS,
    });
    const agree = await read(named("Agree"));
    const menu = await read(named("Menu"));
    expect((await read(named("Save"))).states).toEqual({ disabled: true });
    expect((await read(named("Email"))).description).toBe("Required");
    expect(agree.states).toEqual({ checked: false });
    expect(menu.states).toEqual({ expanded: false });

    await click(client, agree.id, REQUEST_TIMEOUT_MS);
    await click(client, menu.id, REQUEST_TIMEOUT_MS);

    expect((await read(named("Agree"))).states).toEqual({ checked: true });
    expect((await read(named("Menu"))).states).toEqual({ expanded: true });
    expect((await read(named("Email"))).description).toBe("Thanks");
  },
  WAIT_TIMEOUT_MS + 10_000,
);
