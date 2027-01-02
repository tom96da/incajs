// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// Drives the real `inca-host` binary with assistive technology on: AT-SPI reads and acts on a Vue
// app, and the automation snapshot shows what reached it.

import { access, mkdir, mkdtemp, realpath, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { Writable } from "node:stream";

import { dedent } from "ts-dedent";
import { afterAll, beforeAll, describe, expect, it, onTestFailed, vi } from "vitest";

import { snapshot, type, waitIdle } from "../../packages/cli/src/dev-client/automation.mts";
import { HostClient } from "../../packages/cli/src/dev-client/client.mts";
import {
  actionCount,
  caretOffset,
  children,
  description,
  doAction,
  findApp,
  focusWindow,
  grabFocus,
  name,
  nextSignal,
  ROLE,
  scrollTo,
  setSelection,
  startAtspi,
  states,
  text,
  walk,
} from "../support/atspi.mts";
import { resolveTestHostBin } from "../support/hostBin.mts";
import { find } from "../support/snapshot.mts";
import { bundler, frontend } from "../support/stack.mts";
import type { SnapshotStates } from "../../packages/cli/src/dev-client/automation.mts";
import type { HmrChannel } from "../../packages/cli/src/types.mts";
import type { Accessible, AccessibleTree, STATE } from "../support/atspi.mts";

/** How long the host may take to answer a request before the test gives up. */
const REQUEST_TIMEOUT_MS = 10_000;
/** Generous: a real process spawn, a real dev server and a software renderer sit in the loop. */
const WAIT_TIMEOUT_MS = 30_000;

const ENTRY_MTS = dedent`
  import { createIncaApp } from "incajs/vue";
  import App from "./App.vue";

  createIncaApp(App).mount();
`;

const APP_VUE = dedent`
  <script setup>
  import { ref } from "vue";

  const count = ref(0);
  const status = ref("idle");
  const focus = ref("none");
  const click = ref("none");
  const selection = ref("none");
  const scroll = ref(0);
  const fruit = ref("apple");
  const changes = ref(0);

  const select = (event) => {
    selection.value = event.target.selectionStart + "," + event.target.selectionEnd;
  };
  </script>

  <template>
    <div>
      <h1>Title</h1>
      <button aria-describedby="hint" @click="count++">{{ "Count " + count }}</button>
      <p id="hint">Adds one</p>
      <div role="checkbox" aria-checked="true" tabindex="0">Agree</div>
      <button disabled>Off</button>
      <input aria-label="Field" value="abcd" @focus="focus = 'input'" @select="select" />
      <button @click="status = 'sent'">Announce</button>
      <div role="status" aria-label="State">{{ status }}</div>
      <div aria-hidden="true"><p>Secret</p></div>
      <ul style="height: 40px; overflow: auto" @scroll="scroll = $event.target.scrollTop">
        <li v-for="n in 10" :key="n" :aria-label="'Item ' + n" style="height: 20px">{{ n }}</li>
      </ul>
      <main aria-label="Main">
        <div role="listbox" aria-label="Colors" aria-owns="late">
          <div role="option">Red</div>
        </div>
        <div
          id="late"
          role="option"
          tabindex="0"
          @focus="focus = 'late'"
          @click="click = 'late'"
        >Late</div>
      </main>
      <nav aria-label="Nav">
        <div id="early" role="option" tabindex="0">Early</div>
      </nav>
      <div role="listbox" aria-label="Sizes" aria-owns="early">
        <div role="option">Small</div>
      </div>
      <div role="listbox" aria-label="Shapes" tabindex="0" aria-activedescendant="square">
        <div role="option">Circle</div>
        <div id="square" role="option">Square</div>
      </div>
      <div role="listbox" aria-label="Tones" tabindex="0" aria-owns="warm" aria-activedescendant="warm"></div>
      <div id="warm" role="option">Warm</div>
      <input role="combobox" aria-label="Pick" aria-controls="fruits" :aria-activedescendant="fruit" />
      <div id="fruits" role="listbox" aria-label="Fruits">
        <div id="apple" role="option">Apple</div>
        <div id="pear" role="option">Pear</div>
      </div>
      <button @click="fruit = 'pear'">Choose pear</button>
      <button @click="fruit = null">Unpick</button>
      <select aria-label="Food" aria-owns="extra" @change="changes++">
        <optgroup label="Citrus">
          <option>Lime</option>
        </optgroup>
        <option>Fig</option>
      </select>
      <div id="extra" role="option">Extra</div>
      <p id="changes">{{ changes }}</p>
      <p id="focus">{{ focus }}</p>
      <p id="click">{{ click }}</p>
      <p id="selection">{{ selection }}</p>
      <p id="scroll">{{ scroll }}</p>
    </div>
  </template>
`;

const repoRoot = path.resolve(import.meta.dirname, "../..");
const scratchRoot = path.join(import.meta.dirname, "tmp", "host-atspi");

describe.skipIf(process.platform !== "linux")("AT-SPI", { timeout: 40_000 }, () => {
  let atspi: Awaited<ReturnType<typeof startAtspi>> | undefined;
  let channel: HmrChannel | undefined;
  let hostClient: HostClient | undefined;
  let app: Accessible;
  let stderrText = "";

  /** The text of the element with the id `id`, as the snapshot has it. */
  const shown = async (id: string) => {
    await waitIdle(hostClient!, REQUEST_TIMEOUT_MS);
    const root = await snapshot(hostClient!, REQUEST_TIMEOUT_MS);
    return find(root!, (node) => node.attributes.id === id)?.children[0]?.text;
  };

  /** The object of the tree with this role and name. */
  const object = async (wanted: number, label: string) => {
    const search = (node: AccessibleTree): Accessible | undefined => {
      if (node.role === wanted && node.name === label) return node.ref;
      for (const child of node.children) {
        const hit = search(child);
        if (hit) return hit;
      }
      return undefined;
    };
    return vi.waitFor(
      async () => {
        const hit = search(await walk(atspi!.bus, app));
        if (!hit) throw new Error(`no object named ${label}`);
        return hit;
      },
      { timeout: WAIT_TIMEOUT_MS },
    );
  };

  /** The names of the children of an object. */
  const childNames = async (node: Accessible) => {
    const names = [];
    for (const child of await children(atspi!.bus, node)) {
      names.push(await name(atspi!.bus, child));
    }
    return names;
  };

  /** Whether an object has the focused state. */
  const isFocused = async (node: Accessible) =>
    (await states(atspi!.bus, node)).includes("focused");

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
    atspi = await startAtspi();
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
      hostBin: resolveTestHostBin(),
      env: { ...process.env, ...atspi.env },
      onStderr: (line) => {
        stderrText += line;
      },
      integrations: { vite: (params) => channel?.dispatch(params) },
    });
    await started.start();
    // A watcher event that comes before the host has started has no child to reach.
    hostClient = started;
    app = await vi.waitFor(
      async () => {
        const found = await findApp(atspi!.bus);
        if (!found) throw new Error(`no app on the accessibility bus\n${stderrText}`);
        return found;
      },
      { timeout: WAIT_TIMEOUT_MS },
    );
    await object(ROLE.heading, "Title");
    await focusWindow(atspi.env.DISPLAY);
  }, WAIT_TIMEOUT_MS * 3);

  afterAll(async () => {
    try {
      await channel?.close();
    } finally {
      await hostClient?.stop();
      await atspi?.stop();
      await rm(scratchRoot, { recursive: true, force: true });
    }
  });

  it.each<{
    element: string;
    tag: string;
    snapshotRole: string;
    atspiRole: number;
    label: string;
    describedBy: string;
    snapshotStates: SnapshotStates;
    atspiStates: (keyof typeof STATE)[];
  }>([
    {
      element: "a heading",
      tag: "h1",
      snapshotRole: "heading",
      atspiRole: ROLE.heading,
      label: "Title",
      describedBy: "",
      snapshotStates: {},
      atspiStates: [],
    },
    {
      element: "a described button",
      tag: "button",
      snapshotRole: "button",
      atspiRole: ROLE.button,
      label: "Count 0",
      describedBy: "Adds one",
      snapshotStates: {},
      atspiStates: ["focusable"],
    },
    {
      element: "a checked checkbox",
      tag: "div",
      snapshotRole: "checkbox",
      atspiRole: ROLE.checkBox,
      label: "Agree",
      describedBy: "",
      snapshotStates: { checked: true },
      atspiStates: ["checked", "focusable", "checkable"],
    },
    {
      element: "a disabled button",
      tag: "button",
      snapshotRole: "button",
      atspiRole: ROLE.button,
      label: "Off",
      describedBy: "",
      snapshotStates: { disabled: true },
      atspiStates: [],
    },
    {
      element: "an input",
      tag: "input",
      snapshotRole: "textbox",
      atspiRole: ROLE.entry,
      label: "Field",
      describedBy: "",
      snapshotStates: {},
      atspiStates: ["editable", "focusable"],
    },
    {
      element: "a status",
      tag: "div",
      snapshotRole: "status",
      atspiRole: ROLE.statusBar,
      label: "State",
      describedBy: "",
      snapshotStates: {},
      atspiStates: [],
    },
  ])("gives $element the same role, name, description and states as the snapshot", async (row) => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    await waitIdle(hostClient!, REQUEST_TIMEOUT_MS);
    const root = await snapshot(hostClient!, REQUEST_TIMEOUT_MS);
    const node = find(root!, (n) => n.tag === row.tag && n.name === row.label);
    expect([node?.role, node?.description, node?.states]).toEqual([
      row.snapshotRole,
      row.describedBy,
      row.snapshotStates,
    ]);
    const ref = await object(row.atspiRole, row.label);
    expect(await description(atspi!.bus, ref)).toBe(row.describedBy);
    expect(await states(atspi!.bus, ref)).toEqual(row.atspiStates);
  });

  it("offers no action on a disabled button", async () => {
    expect(await actionCount(atspi!.bus, await object(ROLE.button, "Off"))).toBe(0);
  });

  it("leaves an aria-hidden subtree out of the tree", async () => {
    const names = (node: AccessibleTree): string[] => [node.name, ...node.children.flatMap(names)];
    expect(names(await walk(atspi!.bus, app))).not.toContain("Secret");
  });

  it("clicks a button through the Action interface", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    await doAction(atspi!.bus, await object(ROLE.button, "Count 0"));
    await object(ROLE.button, "Count 1");
    const root = await snapshot(hostClient!, REQUEST_TIMEOUT_MS);
    expect(find(root!, (n) => n.tag === "button" && n.name === "Count 1")).toBeDefined();
  });

  it("the focus reported over AT-SPI follows GrabFocus and Tab", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    const field = await object(ROLE.entry, "Field");
    await grabFocus(atspi!.bus, field);
    await vi.waitFor(async () => expect(await shown("focus")).toBe("input"), {
      timeout: WAIT_TIMEOUT_MS,
    });
    await vi.waitFor(async () => expect(await states(atspi!.bus, field)).toContain("focused"), {
      timeout: WAIT_TIMEOUT_MS,
    });

    await type(hostClient!, [{ kind: "text", text: "\t" }], undefined, REQUEST_TIMEOUT_MS);
    const next = await object(ROLE.button, "Announce");
    await vi.waitFor(async () => expect(await states(atspi!.bus, next)).toContain("focused"), {
      timeout: WAIT_TIMEOUT_MS,
    });
  });

  it("selects the text of an input through the Text interface", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    const field = await object(ROLE.entry, "Field");
    expect(await text(atspi!.bus, field)).toBe("abcd");
    await setSelection(atspi!.bus, field, 1, 3);
    await vi.waitFor(async () => expect(await shown("selection")).toBe("1,3"), {
      timeout: WAIT_TIMEOUT_MS,
    });
    await vi.waitFor(async () => expect(await caretOffset(atspi!.bus, field)).toBe(3), {
      timeout: WAIT_TIMEOUT_MS,
    });
  });

  it("scrolls an item below the fold into view", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    expect(await shown("scroll")).toBe("0");
    await scrollTo(atspi!.bus, await object(ROLE.listItem, "Item 3"));
    await vi.waitFor(async () => expect(Number(await shown("scroll"))).toBeGreaterThan(0), {
      timeout: WAIT_TIMEOUT_MS,
    });
  });

  it("announces the new text of a polite live region", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    const button = await object(ROLE.button, "Announce");
    const announced = nextSignal(atspi!.bus, "Announcement");
    await doAction(atspi!.bus, button);
    expect(await announced).toEqual({ detail1: 1, data: "sent" });
  });

  it.each([
    {
      owned: "Late",
      listbox: "Colors",
      own: "Red",
      host: "Main",
      kept: ["Colors"],
      drawn: "after",
    },
    { owned: "Early", listbox: "Sizes", own: "Small", host: "Nav", kept: [], drawn: "before" },
  ])("lists an aria-owns option drawn $drawn its listbox under the listbox", async (row) => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    const listbox = await object(ROLE.listBox, row.listbox);
    await vi.waitFor(async () => expect(await childNames(listbox)).toEqual([row.own, row.owned]), {
      timeout: WAIT_TIMEOUT_MS,
    });
    expect(await childNames(await object(ROLE.landmark, row.host))).toEqual(row.kept);
  });

  it("focuses an owned option", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    const option = await object(ROLE.listItem, "Late");
    await grabFocus(atspi!.bus, option);
    await vi.waitFor(async () => expect(await shown("focus")).toBe("late"), {
      timeout: WAIT_TIMEOUT_MS,
    });
    await vi.waitFor(async () => expect(await states(atspi!.bus, option)).toContain("focused"), {
      timeout: WAIT_TIMEOUT_MS,
    });
  });

  it("reports the active descendant of the focused listbox as focused", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    const option = await object(ROLE.listItem, "Square");
    await grabFocus(atspi!.bus, await object(ROLE.listBox, "Shapes"));
    await vi.waitFor(async () => expect(await states(atspi!.bus, option)).toContain("focused"), {
      timeout: WAIT_TIMEOUT_MS,
    });
  });

  it("reports an owned active descendant of the focused listbox as focused", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    const option = await object(ROLE.listItem, "Warm");
    await grabFocus(atspi!.bus, await object(ROLE.listBox, "Tones"));
    await expect.poll(() => isFocused(option), { timeout: WAIT_TIMEOUT_MS }).toBe(true);
  });

  it("moves the focus with an active descendant in a controlled list", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    const combobox = await object(ROLE.comboBox, "Pick");
    const apple = await object(ROLE.listItem, "Apple");
    const pear = await object(ROLE.listItem, "Pear");
    await grabFocus(atspi!.bus, combobox);
    await expect.poll(() => isFocused(apple), { timeout: WAIT_TIMEOUT_MS }).toBe(true);

    await doAction(atspi!.bus, await object(ROLE.button, "Choose pear"));
    await expect.poll(() => isFocused(pear), { timeout: WAIT_TIMEOUT_MS }).toBe(true);
    await expect.poll(() => isFocused(apple), { timeout: WAIT_TIMEOUT_MS }).toBe(false);

    await doAction(atspi!.bus, await object(ROLE.button, "Unpick"));
    await expect.poll(() => isFocused(combobox), { timeout: WAIT_TIMEOUT_MS }).toBe(true);
    await expect.poll(() => isFocused(pear), { timeout: WAIT_TIMEOUT_MS }).toBe(false);
  });

  it("lists the popup of a select, its groups and its owned option once", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    const combobox = await object(ROLE.comboBox, "Food");
    await expect
      .poll(() => childNames(combobox), { timeout: WAIT_TIMEOUT_MS })
      .toEqual(["Extra", ""]);
    const popup = (await children(atspi!.bus, combobox))[1]!;
    expect(await childNames(popup)).toEqual(["Citrus", "Fig"]);
    expect(await childNames((await children(atspi!.bus, popup))[0]!)).toEqual(["Lime"]);
  });

  it("reports the highlighted option of an open select as focused", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    const combobox = await object(ROLE.comboBox, "Food");
    const lime = await object(ROLE.listItem, "Lime");
    await grabFocus(atspi!.bus, combobox);
    await expect.poll(() => isFocused(combobox), { timeout: WAIT_TIMEOUT_MS }).toBe(true);
    await doAction(atspi!.bus, combobox);
    await expect.poll(() => isFocused(lime), { timeout: WAIT_TIMEOUT_MS }).toBe(true);
    await doAction(atspi!.bus, combobox);
    await expect.poll(() => isFocused(combobox), { timeout: WAIT_TIMEOUT_MS }).toBe(true);
  });

  it("chooses an option of a select through the Action interface", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    await doAction(atspi!.bus, await object(ROLE.listItem, "Fig"));
    await expect.poll(() => shown("changes"), { timeout: WAIT_TIMEOUT_MS }).toBe("1");
  });

  it("clicks an owned option through the Action interface", async () => {
    onTestFailed(() => console.error(`--- host stderr ---\n${stderrText}`));
    await doAction(atspi!.bus, await object(ROLE.listItem, "Late"));
    await vi.waitFor(async () => expect(await shown("click")).toBe("late"), {
      timeout: WAIT_TIMEOUT_MS,
    });
  });
});
