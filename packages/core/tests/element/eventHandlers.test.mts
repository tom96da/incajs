// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { beforeEach, describe, expect, it, vi } from "vitest";

import { leftHeld, markFreed, prototypes } from "../../src/element/lifecycle.mts";
import { adoptElement } from "../adopt.mts";
import { nativeStub } from "../setup.mts";
import type { Element } from "../../src/element/types.mts";
import type { HostCallback } from "../../src/ffi/types.mts";

let registrations: { event: string; id: number; callback: HostCallback }[] = [];
let nextId = 1;

/** Installs a fake host that numbers the listeners it registers, and returns it. */
function installNative() {
  const native = {
    addEventListener: vi.fn<
      (
        nodeId: number,
        event: string,
        callback: HostCallback,
        capture: boolean,
        passive: boolean,
      ) => number
    >((_nodeId, event, callback) => {
      const id = nextId++;
      registrations.push({ event, id, callback });
      return id;
    }),
    removeEventListener: vi.fn<(nodeId: number, event: string, callbackId: number) => boolean>(
      (_nodeId, _event, callbackId) => {
        registrations = registrations.filter((registration) => registration.id !== callbackId);
        return true;
      },
    ),
    getAttribute: vi.fn<() => null>(() => null),
  };
  vi.stubGlobal("__inca_native__", nativeStub(native as never));
  return native;
}

let native = installNative();

/** Runs the registrations of `event` in order, as the host does, and returns the payload. */
function fire(el: Element, event = "click") {
  const payload = { type: event, currentTarget: el, preventDefault: vi.fn<() => void>() };
  for (const registration of registrations) {
    if (registration.event === event) registration.callback(payload);
  }
  return payload;
}

beforeEach(() => {
  registrations = [];
  nextId = 1;
  native = installNative();
});

describe("element handler properties", () => {
  const element = () => adoptElement(1, "div");

  it("defines onclick on HTMLElement.prototype as an enumerable, configurable accessor", () => {
    const descriptor = Object.getOwnPropertyDescriptor(prototypes().HTMLElement, "onclick")!;

    expect([typeof descriptor.get, descriptor.enumerable, descriptor.configurable]).toEqual([
      "function",
      true,
      true,
    ]);
  });

  it.each(["invalid", "reset", "select", "selectionchange", "submit"])(
    "runs the on%s handler for the event",
    (event) => {
      const el = element();
      const calls: unknown[] = [];
      Reflect.set(el, `on${event}`, (e: unknown) => calls.push(e));
      const payload = fire(el, event);
      expect(calls).toEqual([payload]);
    },
  );

  it("reads null before a handler is set", () => {
    expect(element().onclick).toBeNull();
  });

  it("reads back the function it was given", () => {
    const el = element();
    const fn = vi.fn<() => void>();
    el.onclick = fn;
    expect(el.onclick).toBe(fn);
  });

  it("reads null after a value that is no function or object", () => {
    const el = element();
    el.onclick = () => {};
    Reflect.set(el, "onclick", "count++");
    expect(el.onclick).toBeNull();
  });

  it("keeps an object it was given", () => {
    const el = element();
    const object = { handleEvent: vi.fn<() => void>() };
    Reflect.set(el, "onclick", object);
    expect(el.onclick).toBe(object);
    fire(el);
    expect(object.handleEvent).not.toHaveBeenCalled();
    expect(native.addEventListener).toHaveBeenCalledTimes(1);
  });

  it("registers one bubble listener with the host on the first function", () => {
    const el = element();
    el.onclick = () => {};
    el.onclick = () => {};
    expect(native.addEventListener).toHaveBeenCalledTimes(1);
    expect(native.addEventListener).toHaveBeenCalledWith(
      1,
      "click",
      expect.any(Function),
      false,
      undefined,
      undefined,
    );
  });

  it("runs at the place of its first assignment among the listeners", () => {
    const el = element();
    const log: string[] = [];
    el.addEventListener("click", () => log.push("first"));
    el.onclick = () => log.push("handler");
    el.addEventListener("click", () => log.push("second"));
    fire(el);
    expect(log).toEqual(["first", "handler", "second"]);
  });

  it("keeps its place when a later function replaces it", () => {
    const el = element();
    const log: string[] = [];
    el.onclick = () => log.push("h1");
    el.addEventListener("click", () => log.push("listener"));
    el.onclick = () => log.push("h2");
    fire(el);
    expect(log).toEqual(["h2", "listener"]);
  });

  it("moves to the end when a function follows null", () => {
    const el = element();
    const log: string[] = [];
    el.onclick = () => log.push("h1");
    el.addEventListener("click", () => log.push("listener"));
    el.onclick = null;
    el.onclick = () => log.push("h2");
    fire(el);
    expect(log).toEqual(["listener", "h2"]);
  });

  it("removes its listener while it holds null", () => {
    const el = element();
    el.onclick = () => {};
    el.onclick = null;
    expect(native.removeEventListener).toHaveBeenCalledTimes(1);
    expect(native.removeEventListener).toHaveBeenCalledWith(
      1,
      "click",
      native.addEventListener.mock.results[0]!.value,
    );
  });

  it("cancels the event when the handler returns false", () => {
    const el = element();
    el.onclick = () => false;
    expect(fire(el).preventDefault).toHaveBeenCalledTimes(1);
  });

  it("leaves the event uncanceled when the handler returns another value", () => {
    const el = element();
    el.onclick = () => {};
    expect(fire(el).preventDefault).not.toHaveBeenCalled();
  });

  it("calls the handler on the element with the event", () => {
    const el = element();
    const calls: { self: unknown; args: unknown[] }[] = [];
    el.onclick = function (this: unknown, ...args: unknown[]) {
      calls.push({ self: this, args });
    };
    const payload = fire(el);
    expect(calls).toHaveLength(1);
    expect(calls[0]!.self).toBe(el);
    expect(calls[0]!.args).toHaveLength(1);
    expect(calls[0]!.args[0]).toBe(payload);
  });

  it("lets an error the handler throws reach the host", () => {
    const el = element();
    const boom = new Error("boom");
    el.onclick = () => {
      throw boom;
    };
    expect(() => fire(el)).toThrow(boom);
  });

  it("registers an assignment on a removed element", () => {
    const el = element();
    leftHeld(el, [el.__node_id]);

    el.onclick = () => {};

    expect(native.addEventListener).toHaveBeenCalledTimes(1);
  });

  it("stores an assignment after the node is freed and registers nothing", () => {
    const el = element();
    markFreed([el.__node_id]);
    const handler = () => {};
    el.onclick = handler;
    expect(el.onclick).toBe(handler);
    expect(native.addEventListener).not.toHaveBeenCalled();
  });
});
