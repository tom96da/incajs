// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// A private AT-SPI stack on Linux (Xvfb, a session bus and the accessibility bus) and the calls
// that read and drive an app through it.

import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { connect } from "node:net";
import { tmpdir } from "node:os";
import path from "node:path";
import readline from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import type { ChildProcess } from "node:child_process";
import type { Readable } from "node:stream";

import { createClient, toPlain } from "dbus-native";
import type { Message, MessageBus } from "dbus-native";

/** An accessible object, named by the bus name of its app and its object path. */
export interface Accessible {
  dest: string;
  path: string;
}

/** An object of the tree as `walk` reads it. */
export interface AccessibleTree {
  ref: Accessible;
  role: number;
  name: string;
  children: AccessibleTree[];
}

/** The role numbers of AT-SPI that the tests read. */
export const ROLE = {
  checkBox: 7,
  comboBox: 11,
  listItem: 32,
  button: 43,
  statusBar: 54,
  entry: 79,
  heading: 83,
  listBox: 98,
  landmark: 110,
} as const;

/** The state bits of AT-SPI that the tests read. */
export const STATE = {
  checked: 4,
  editable: 7,
  focusable: 11,
  focused: 12,
  checkable: 41,
} as const;

/** How long a process of the stack may take to come up. */
const START_TIMEOUT_MS = 10_000;

const ROOT_PATH = "/org/a11y/atspi/accessible/root";

/** The first line a stream gives. */
async function firstLine(stream: Readable): Promise<string> {
  // A process that exits without a line never emits one, so the wait needs a bound.
  const signal = AbortSignal.timeout(START_TIMEOUT_MS);
  const lines = readline.createInterface({ input: stream });
  const [line] = (await once(lines, "line", { signal })) as [string];
  return line;
}

/** Waits until `name` has an owner on the bus. */
async function waitForName(bus: MessageBus, name: string): Promise<void> {
  const deadline = Date.now() + START_TIMEOUT_MS;
  while (
    !(await bus.invoke<boolean>({
      destination: "org.freedesktop.DBus",
      path: "/org/freedesktop/DBus",
      interface: "org.freedesktop.DBus",
      member: "NameHasOwner",
      signature: "s",
      body: [name],
    }))
  ) {
    if (Date.now() > deadline) throw new Error(`no owner for ${name}`);
    await delay(50);
  }
}

/**
 * Gives the window under the pointer the keyboard focus. Xvfb runs no window manager, so nothing
 * else does, and AT-SPI reports no focus for a window without it.
 *
 * @param display - the `DISPLAY` of the stack, such as `:5`
 */
export async function focusWindow(display: string): Promise<void> {
  const socket = connect(`/tmp/.X11-unix/X${display.slice(1)}`);
  try {
    // The X11 connection setup, little-endian, protocol 11, no authorization.
    socket.write(Buffer.from([0x6c, 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    await once(socket, "data");
    // Two SetInputFocus, to None and then to PointerRoot, make the server send FocusIn to the
    // window under the pointer. The GetInputFocus reply tells that both have run.
    const setFocus = (window: number) => [42, 0, 3, 0, window, 0, 0, 0, 0, 0, 0, 0];
    socket.write(Buffer.from([setFocus(0), setFocus(1), [43, 0, 1, 0]].flat()));
    await once(socket, "data");
  } finally {
    socket.destroy();
  }
}

/**
 * Starts Xvfb, a session bus and the AT-SPI bus, and turns assistive technology on.
 *
 * @returns `env` to start the app with, `bus` connected to the accessibility bus, and `stop`
 */
export async function startAtspi(): Promise<{
  env: { DISPLAY: string; DBUS_SESSION_BUS_ADDRESS: string };
  bus: MessageBus;
  stop: () => Promise<void>;
}> {
  const dir = await mkdtemp(path.join(tmpdir(), "inca-atspi-"));
  const processes: ChildProcess[] = [];
  const buses: MessageBus[] = [];
  const stop = async (): Promise<void> => {
    for (const bus of buses) await bus.close();
    for (const child of processes.toReversed()) {
      if (child.exitCode !== null || child.signalCode !== null) continue;
      const exited = once(child, "exit");
      child.kill();
      await exited;
    }
    await rm(dir, { recursive: true, force: true });
  };
  const run = async (
    command: string,
    args: string[],
    env: NodeJS.ProcessEnv,
  ): Promise<ChildProcess> => {
    const child = spawn(command, args, { env, stdio: ["ignore", "pipe", "ignore", "pipe"] });
    await once(child, "spawn");
    processes.push(child);
    return child;
  };

  try {
    const xvfb = await run(
      "Xvfb",
      // Without -noreset the server resets when its last client leaves, and refuses connections
      // while it does.
      ["-displayfd", "3", "-screen", "0", "1280x800x24", "-nolisten", "tcp", "-noreset"],
      process.env,
    );
    const display = `:${await firstLine(xvfb.stdio[3] as Readable)}`;

    const daemon = await run(
      "dbus-daemon",
      ["--session", `--address=unix:path=${dir}/session`, "--nofork", "--print-address"],
      process.env,
    );
    const env = { DISPLAY: display, DBUS_SESSION_BUS_ADDRESS: await firstLine(daemon.stdout!) };
    const session = createClient({ busAddress: env.DBUS_SESSION_BUS_ADDRESS });
    buses.push(session);

    await run("/usr/libexec/at-spi-bus-launcher", ["--launch-immediately"], {
      ...process.env,
      ...env,
    });
    await waitForName(session, "org.a11y.Bus");
    const a11y = { destination: "org.a11y.Bus", path: "/org/a11y/bus" };
    for (const property of ["IsEnabled", "ScreenReaderEnabled"]) {
      await session.invoke({
        ...a11y,
        interface: "org.freedesktop.DBus.Properties",
        member: "Set",
        signature: "ssv",
        body: ["org.a11y.Status", property, ["b", true]],
      });
    }
    const address = await session.invoke<string>({
      ...a11y,
      interface: "org.a11y.Bus",
      member: "GetAddress",
    });
    const bus = createClient({ busAddress: address });
    buses.unshift(bus);
    await bus.addMatch("type='signal',interface='org.a11y.atspi.Event.Object'");
    return { env, bus, stop };
  } catch (error) {
    await stop();
    throw error;
  }
}

/** Calls a method of an accessible object. */
function call<T>(
  bus: MessageBus,
  node: Accessible,
  iface: string,
  member: string,
  args: Pick<Message, "signature" | "body"> = {},
): PromiseLike<T> {
  return bus.invoke<T>({
    destination: node.dest,
    path: node.path,
    interface: iface,
    member,
    ...args,
  });
}

/** Reads a property of an accessible object. */
async function property<T>(
  bus: MessageBus,
  node: Accessible,
  iface: string,
  name: string,
): Promise<T> {
  const value = await call(bus, node, "org.freedesktop.DBus.Properties", "Get", {
    signature: "ss",
    body: [iface, name],
  });
  return toPlain<T>(value);
}

const ACCESSIBLE = "org.a11y.atspi.Accessible";
const TEXT = "org.a11y.atspi.Text";

export async function children(bus: MessageBus, node: Accessible): Promise<Accessible[]> {
  const refs = await call<[string, string][]>(bus, node, ACCESSIBLE, "GetChildren");
  return refs.map(([dest, objectPath]) => ({ dest, path: objectPath }));
}

/** The first app registered on the accessibility bus, if any. */
export async function findApp(bus: MessageBus): Promise<Accessible | undefined> {
  const desktop = { dest: "org.a11y.atspi.Registry", path: ROOT_PATH };
  return (await children(bus, desktop))[0];
}

export function role(bus: MessageBus, node: Accessible): PromiseLike<number> {
  return call(bus, node, ACCESSIBLE, "GetRole");
}

export function name(bus: MessageBus, node: Accessible): Promise<string> {
  return property(bus, node, ACCESSIBLE, "Name");
}

export function description(bus: MessageBus, node: Accessible): Promise<string> {
  return property(bus, node, ACCESSIBLE, "Description");
}

/** The state bits that are set, among those of {@link STATE}. */
export async function states(bus: MessageBus, node: Accessible): Promise<(keyof typeof STATE)[]> {
  const words = await call<number[]>(bus, node, ACCESSIBLE, "GetState");
  return (Object.keys(STATE) as (keyof typeof STATE)[]).filter(
    (key) => ((words[Math.floor(STATE[key] / 32)]! >>> (STATE[key] % 32)) & 1) === 1,
  );
}

/** Reads the subtree of `node`, itself included. */
export async function walk(bus: MessageBus, node: Accessible): Promise<AccessibleTree> {
  const tree: AccessibleTree = {
    ref: node,
    role: await role(bus, node),
    name: await name(bus, node),
    children: [],
  };
  for (const child of await children(bus, node)) tree.children.push(await walk(bus, child));
  return tree;
}

/** The number of actions, 0 for an object without the action interface. */
export async function actionCount(bus: MessageBus, node: Accessible): Promise<number> {
  const interfaces = await call<string[]>(bus, node, ACCESSIBLE, "GetInterfaces");
  if (!interfaces.includes("org.a11y.atspi.Action")) return 0;
  return property(bus, node, "org.a11y.atspi.Action", "NActions");
}

/** Runs the first action, the one AccessKit names `click`. */
export function doAction(bus: MessageBus, node: Accessible): PromiseLike<boolean> {
  return call(bus, node, "org.a11y.atspi.Action", "DoAction", { signature: "i", body: [0] });
}

export function grabFocus(bus: MessageBus, node: Accessible): PromiseLike<boolean> {
  return call(bus, node, "org.a11y.atspi.Component", "GrabFocus");
}

/** Scrolls the object into view, wherever it fits. */
export function scrollTo(bus: MessageBus, node: Accessible): PromiseLike<boolean> {
  const anywhere = 6;
  return call(bus, node, "org.a11y.atspi.Component", "ScrollTo", {
    signature: "u",
    body: [anywhere],
  });
}

export function text(bus: MessageBus, node: Accessible): PromiseLike<string> {
  return call(bus, node, TEXT, "GetText", { signature: "ii", body: [0, -1] });
}

export function setSelection(
  bus: MessageBus,
  node: Accessible,
  start: number,
  end: number,
): PromiseLike<boolean> {
  return call(bus, node, TEXT, "SetSelection", { signature: "iii", body: [0, start, end] });
}

export function caretOffset(bus: MessageBus, node: Accessible): Promise<number> {
  return property(bus, node, TEXT, "CaretOffset");
}

/**
 * The `detail1` and data of the next event signal `member`. It listens from the call on, and the
 * app sends its events without a `RegisterEvent`.
 */
export function nextSignal(
  bus: MessageBus,
  member: string,
): Promise<{ detail1: number; data: unknown }> {
  return new Promise((resolve) => {
    const listener = (message: Message): void => {
      if (message.member !== member) return;
      bus.connection.off("message", listener);
      const [, detail1, , data] = message.body as [string, number, number, unknown];
      resolve({ detail1, data: toPlain(data) });
    };
    bus.connection.on("message", listener);
  });
}
