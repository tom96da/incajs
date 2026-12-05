// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// Drives the real `inca-host` binary and a real Vite dev server: `type` into a field of a Vue app
// with `v-model`.

import { access, mkdir, mkdtemp, realpath, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { Writable } from "node:stream";

import { dedent } from "ts-dedent";
import { afterAll, beforeAll, expect, it, onTestFailed, vi } from "vitest";

import { defaultBundler } from "../../packages/cli/src/defaultPlugins.mts";
import { snapshot, type, waitIdle } from "../../packages/cli/src/dev-client/automation.mts";
import { HostClient } from "../../packages/cli/src/dev-client/client.mts";
import { resolveTestHostBin } from "../support/hostBin.mts";
import { find } from "../support/snapshot.mts";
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

  const text = ref("");
  </script>

  <template>
    <div>
      <input v-model="text" />
      <p>{{ "value:" + text }}</p>
    </div>
  </template>
`;

const repoRoot = path.resolve(import.meta.dirname, "../..");
const hostBin = resolveTestHostBin();
const scratchRoot = path.join(import.meta.dirname, "tmp", "host-type");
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
  channel = await defaultBundler.hmr!({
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
  hostClient = new HostClient({
    entryFile: channel.entryFile,
    hostBin,
    onStderr: (line) => {
      stderrText += line;
    },
    integrations: { vite: (params) => channel?.dispatch(params) },
  });
  await hostClient.start();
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
  "type reaches the v-model of a field",
  async () => {
    const client = hostClient!;
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    const echo = async () => {
      await waitIdle(client, REQUEST_TIMEOUT_MS);
      const root = await snapshot(client, REQUEST_TIMEOUT_MS);
      return find(root!, (node) => node.tag === "p")?.children[0]?.text;
    };

    let input: SnapshotNode | undefined;
    await vi.waitFor(
      async () => {
        input = find((await snapshot(client, REQUEST_TIMEOUT_MS))!, (node) => node.tag === "input");
        expect(input).toBeDefined();
      },
      { timeout: WAIT_TIMEOUT_MS },
    );

    await type(client, [{ kind: "text", text: "Hi!" }], input!.id, REQUEST_TIMEOUT_MS);
    expect(await echo()).toBe("value:Hi!");

    await type(
      client,
      [
        { kind: "mark", text: "か" },
        { kind: "commit", text: "化" },
      ],
      undefined,
      REQUEST_TIMEOUT_MS,
    );
    expect(await echo()).toBe("value:Hi!化");
  },
  WAIT_TIMEOUT_MS + 10_000,
);
