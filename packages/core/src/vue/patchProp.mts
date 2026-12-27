// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { callWithAsyncErrorHandling, ErrorCodes, warn } from "@vue/runtime-core";
import type { ComponentInternalInstance, RendererOptions } from "@vue/runtime-core";

import type {
  EventListener,
  RendererCore,
  Element,
  AddEventListenerOptions,
} from "../rendererCore.mts";

/** Whether a prop names an event listener (Vue's `isOn`). */
const isOn = (key: string): boolean =>
  key.charCodeAt(0) === 111 &&
  key.charCodeAt(1) === 110 &&
  (key.charCodeAt(2) > 122 || key.charCodeAt(2) < 97);

/** Whether a prop could be an element's handler property, such as `onclick`. */
const isNativeOn = (key: string): boolean =>
  key.charCodeAt(0) === 111 &&
  key.charCodeAt(1) === 110 &&
  key.charCodeAt(2) > 96 &&
  key.charCodeAt(2) < 123;

/** A key of the form `aria` plus an upper case letter, such as `ariaLabel`. */
const ARIA_PROPERTY = /^aria[A-Z]/;

/**
 * The suffix Vue's SFC compiler appends per event modifier: `@click.once`
 * becomes `onClickOnce`, `@click.once.capture` becomes `onClickOnceCapture`.
 * Matches `@vue/runtime-dom`'s `modules/events.ts`.
 */
const modifierSuffixRE = /(?:Once|Passive|Capture)$/;
/**
 * A key that is a bare modifier name is the event of that name.
 */
const bareModifierRE = /^on:?(?:Once|Passive|Capture)$/;

/** Same as `@vue/shared`'s `hyphenate`; core does not depend on `vue`. */
const hyphenate = (str: string): string => str.replace(/\B([A-Z])/g, "-$1").toLowerCase();

interface ParsedEventKey extends AddEventListenerOptions {
  event: string;
  once: boolean;
}

/** The parsed event keys by raw key, so a re-patch of a key parses nothing. */
const parsedKeys = new Map<string, ParsedEventKey>();

/**
 * Strips modifier suffixes off `rawKey`, repeatedly since Vue can combine
 * several, then reads what's left as the event name: `on:name` keeps the
 * name as written, `onXxx` is hyphenated (`onMyEvent` becomes `my-event`).
 */
function parseEventKey(rawKey: string): ParsedEventKey {
  const cached = parsedKeys.get(rawKey);
  if (cached) return cached;
  let key = rawKey;
  const parsed: ParsedEventKey = { event: "", once: false, capture: false, passive: false };
  let match: RegExpMatchArray | null;
  while ((match = key.match(modifierSuffixRE)) && !bareModifierRE.test(key)) {
    key = key.slice(0, -match[0].length);
    if (match[0] === "Once") parsed.once = true;
    else if (match[0] === "Capture") parsed.capture = true;
    else parsed.passive = true;
  }
  parsed.event = key[2] === ":" ? key.slice(3) : hyphenate(key.slice(2));
  parsedKeys.set(rawKey, parsed);
  return parsed;
}

// `setStyle` raises on a non-primitive value, the same way `setAttribute`
// does, so a value shape it can't take (e.g. an array, for DOM's multi-value
// CSS properties) is never sent.
const isSendable = (value: unknown): value is string | number =>
  typeof value === "string" || typeof value === "number";

// What native holds per element, keyed by style key. Vue can pass the same
// object as both the previous and next value after an in-place mutation, so
// the diff runs against this snapshot instead of the previous value.
const sentStyles = new WeakMap<Element, Map<string, string | number>>();

// The elements whose inline style was last set from a string.
const styleTexts = new WeakSet<Element>();

function patchStyle(core: RendererCore, el: Element, nextValue: unknown): void {
  let sent = sentStyles.get(el);
  if (!sent) sentStyles.set(el, (sent = new Map()));
  if (typeof nextValue === "string") {
    core.native().setAttribute(el.__node_id, "style", nextValue);
    sent.clear();
    styleTexts.add(el);
    return;
  }
  if (styleTexts.delete(el)) core.native().setAttribute(el.__node_id, "style", "");
  const next =
    typeof nextValue === "object" && nextValue !== null
      ? (nextValue as Record<string, unknown>)
      : {};

  let removed = false;
  for (const key of sent.keys()) {
    if (!isSendable(next[key])) {
      core.native().removeStyle(el.__node_id, key);
      sent.delete(key);
      removed = true;
    }
  }
  // A removal can clear a property that another spelling of the key still sets.
  for (const [key, value] of Object.entries(next)) {
    if (isSendable(value) && (removed || sent.get(key) !== value)) {
      core.native().setStyle(el.__node_id, key, value);
      sent.set(key, value);
    }
  }
}

/**
 * The handlers an `onXxx` value holds, or `null` for a falsy value, which unbinds the key. Any
 * other value that is neither a function nor an array holds none, and a development build warns.
 * @param value - the value of the prop
 * @param rawKey - the prop name, for the warning
 * @returns the handlers, or `null` to unbind
 */
function asHandlers(value: unknown, rawKey: string): unknown[] | null {
  if (!value) return null;
  if (typeof value === "function") return [value];
  if (Array.isArray(value)) return value;
  warn(
    `Wrong type passed as event handler to ${rawKey} - did you forget @ or : ` +
      "in front of your prop?\n" +
      `Expected function or array of functions, received type ${typeof value}.`,
  );
  return [];
}

// Runs `body` with the event's `stopImmediatePropagation` wrapped to raise a
// flag, so handlers behind one host callback stop where the host would have
// stopped separate callbacks. The original is still called.
function guardStop(args: unknown[], body: (stopped: () => boolean) => void): void {
  const event = args[0] as { stopImmediatePropagation?: unknown } | null | undefined;
  if (typeof event !== "object" || event === null) return body(() => false);
  const original = event.stopImmediatePropagation;
  if (typeof original !== "function") return body(() => false);

  const own = Object.hasOwn(event, "stopImmediatePropagation");
  let stopped = false;
  try {
    event.stopImmediatePropagation = (...a: unknown[]): unknown => {
      stopped = true;
      return (original as (...a: unknown[]) => unknown).apply(event, a);
    };
  } catch {
    return body(() => false);
  }
  try {
    body(() => stopped);
  } finally {
    if (own) event.stopImmediatePropagation = original;
    else delete event.stopImmediatePropagation;
  }
}

// A fired `.once` slot stays as a tombstone until its prop key is removed.
// `attachedAt` is the newest `eventId` seen when the slot was created; the
// slot skips that event and every older one.
interface Slot {
  attachedAt: number;
  handlers: unknown[];
  instance: ComponentInternalInstance | null;
  once: boolean;
  fired: boolean;
}

/**
 * What native holds per element, event, phase and passivity: one dispatcher,
 * registered while any slot is live, running the slots in insertion order.
 * Each slot is keyed by the raw prop name, so `onClick` and `onClickOnce`
 * coexist and patch independently.
 */
interface Entry {
  event: string;
  options: AddEventListenerOptions;
  slots: Map<string, Slot>;
  registered: boolean;
  dispatcher: EventListener;
}

const entriesByEl = new WeakMap<Element, Map<string, Entry>>();

const entryKeyOf = ({ event, capture, passive }: ParsedEventKey): string =>
  `${event}:${capture === true}:${passive === true}`;

/**
 * Brings the host registration in line with whether a live slot exists.
 */
function sync(core: RendererCore, el: Element, entryKey: string, entry: Entry): void {
  let live = false;
  for (const slot of entry.slots.values()) if (!slot.fired) live = true;
  if (live && !entry.registered && !core.isDestroyed(el)) {
    core.addEventListener(el.__node_id, entry.event, entry.dispatcher, entry.options);
    entry.registered = true;
  } else if (!live && entry.registered) {
    entry.registered = false;
    core.removeEventListener(el.__node_id, entry.event, entry.dispatcher, entry.options);
  }
  if (entry.slots.size === 0) entriesByEl.get(el)?.delete(entryKey);
}

function createEntry(
  core: RendererCore,
  el: Element,
  entryKey: string,
  { event, capture, passive }: ParsedEventKey,
): Entry {
  /** Whether `slot` runs for the event `eventId`. A `.once` slot is retired here. */
  const runs = (slot: Slot | undefined, eventId: unknown): slot is Slot => {
    if (!slot || slot.fired) return false;
    if (typeof eventId === "number" && slot.attachedAt >= eventId) return false;
    // Retired before it runs, so a synchronous re-dispatch can't re-enter.
    if (slot.once) {
      slot.fired = true;
      sync(core, el, entryKey, entry);
    }
    return true;
  };
  const entry: Entry = {
    event,
    options: { capture, passive },
    slots: new Map(),
    registered: false,
    dispatcher: (...args) => {
      const eventId = (args[0] as { eventId?: unknown } | null | undefined)?.eventId;
      // One slot with one handler has no handler behind it to stop, so it skips the guard.
      const only = entry.slots.size === 1 ? entry.slots.values().next().value : undefined;
      if (only?.handlers.length === 1) {
        const handler = only.handlers[0];
        if (!runs(only, eventId) || !handler) return;
        callWithAsyncErrorHandling(
          handler as EventListener,
          only.instance,
          ErrorCodes.NATIVE_EVENT_HANDLER,
          args,
        );
        return;
      }
      const errors: unknown[] = [];
      guardStop(args, (stopped) => {
        // A slot removed by an earlier handler is skipped; one patched keeps its
        // place; one attached during this event waits for the next event.
        for (const key of Array.from(entry.slots.keys())) {
          if (stopped()) break;
          const slot = entry.slots.get(key);
          if (!runs(slot, eventId)) continue;
          // Copied per event, so a change to the array shows from the next event on.
          for (const handler of slot.handlers.slice()) {
            if (stopped()) break;
            // A falsy entry is skipped; Vue warns about any other entry that is not a function.
            if (!handler) continue;
            try {
              callWithAsyncErrorHandling(
                handler as EventListener,
                slot.instance,
                ErrorCodes.NATIVE_EVENT_HANDLER,
                args,
              );
            } catch (error) {
              errors.push(error);
            }
          }
        }
      });
      // The first error is thrown to the host; each later one is an unhandled rejection.
      for (const error of errors.slice(1)) void Promise.reject(error);
      if (errors.length > 0) throw errors[0];
    },
  };
  return entry;
}

function removeSlot(core: RendererCore, el: Element, parsed: ParsedEventKey, rawKey: string): void {
  const entryKey = entryKeyOf(parsed);
  const entry = entriesByEl.get(el)?.get(entryKey);
  if (!entry?.slots.delete(rawKey)) return;
  sync(core, el, entryKey, entry);
}

function patchEvent(
  core: RendererCore,
  el: Element,
  rawKey: string,
  nextValue: unknown,
  instance: ComponentInternalInstance | null,
): void {
  const parsed = parseEventKey(rawKey);
  const handlers = asHandlers(nextValue, rawKey);
  if (!handlers) {
    removeSlot(core, el, parsed, rawKey);
    return;
  }

  const entryKey = entryKeyOf(parsed);
  let entries = entriesByEl.get(el);
  if (!entries) entriesByEl.set(el, (entries = new Map()));
  let entry = entries.get(entryKey);
  if (!entry) entries.set(entryKey, (entry = createEntry(core, el, entryKey, parsed)));

  const existing = entry.slots.get(rawKey);
  if (existing) {
    existing.handlers = handlers;
    existing.instance = instance;
    return;
  }

  entry.slots.set(rawKey, {
    attachedAt: core.latestEventId(),
    handlers,
    instance,
    once: parsed.once,
    fired: false,
  });
  try {
    sync(core, el, entryKey, entry);
  } catch (error) {
    entry.slots.delete(rawKey);
    if (entry.slots.size === 0) entries.delete(entryKey);
    throw error;
  }
}

/**
 * Boolean attributes: a truthy value or `""` sets the attribute to `""`, and any other falsy value
 * removes it. The host reads `checked`, `disabled`, `hidden`, `inert`, `multiple`, `required` and
 * `selected` by presence; the rest are Vue's special boolean attributes. A `checked` or `selected`
 * prop on an element that has the property sets that property and then the attribute.
 */
const BOOLEAN_ATTRIBUTES = new Set([
  "checked",
  "disabled",
  "hidden",
  "inert",
  "multiple",
  "required",
  "selected",
  "allowfullscreen",
  "formnovalidate",
  "ismap",
  "itemscope",
  "nomodule",
  "novalidate",
  "readonly",
]);

/** Keys whose property reads another thing than the attribute says, so they are always attributes. */
const ATTRIBUTE_ONLY = new Set(["spellcheck", "draggable", "translate", "autocorrect", "form"]);

/** The tags whose `width` and `height` are attributes. */
const EMBEDDED_TAGS = new Set(["IMG", "VIDEO", "CANVAS", "SOURCE"]);

/** Whether a key without a case of its own is set as a property of `el`, when it has one. */
function shouldSetAsProp(el: Element, key: string, namespace: unknown): boolean {
  if (namespace === "svg") return key === "innerHTML" || key === "textContent";
  if (ATTRIBUTE_ONLY.has(key)) return false;
  const tag = el.tagName;
  if (
    (key === "sandbox" && tag === "IFRAME") ||
    (key === "list" && tag === "INPUT") ||
    (key === "type" && tag === "TEXTAREA") ||
    ((key === "width" || key === "height") && EMBEDDED_TAGS.has(tag))
  ) {
    return false;
  }
  return key in el;
}

/** Assigns the property `key` of `el`. A cleared value gives the empty value of the property. */
function patchDomProp(core: RendererCore, el: Element, key: string, value: unknown): void {
  if (key === "innerHTML" || key === "textContent") {
    // A `null` is for the renderer to deal with before it patches the children.
    if (value !== null && value !== undefined) Reflect.set(el, key, value);
    return;
  }
  if (key === "value" && el.tagName !== "PROGRESS" && !el.tagName.includes("-")) {
    const next =
      value === null || value === undefined
        ? Reflect.get(el, "type") === "checkbox"
          ? "on"
          : ""
        : // an object gives its string form
          // oxlint-disable-next-line typescript/no-base-to-string
          String(value);
    if (Reflect.get(el, key) !== next || !("_value" in el)) Reflect.set(el, key, next);
    // A non-string value is lost in the property, so `v-model` reads it from here.
    Reflect.set(el, "_value", value);
    return;
  }
  let assigned = value;
  let needRemove = false;
  if (value === "" || value === null || value === undefined) {
    const type = typeof Reflect.get(el, key);
    if (type === "boolean") {
      assigned = value === "";
    } else if (value !== "" && type === "string") {
      assigned = "";
      needRemove = true;
    } else if (type === "number") {
      assigned = 0;
      needRemove = true;
    }
  }
  try {
    if (!Reflect.set(el, key, assigned)) throw new TypeError(`"${key}" has no setter`);
  } catch (error) {
    // A cleared value is not the script's own, so a failure to take it is not worth a warning.
    if (!needRemove) {
      warn(
        `Failed setting prop "${key}" on <${String(el.tagName).toLowerCase()}>: value ${String(assigned)} is invalid.`,
        error,
      );
    }
  }
  if (needRemove) core.native().removeAttribute(el.__node_id, key);
}

/**
 * Writes `value`, `checked` and `selected` as attributes after the property. The reset of a form
 * reads them, and a custom element keeps them as properties.
 */
function patchFormState(core: RendererCore, el: Element, key: string, value: unknown): void {
  if ((key === "value" || key === "checked" || key === "selected") && !el.tagName.includes("-")) {
    patchAttribute(core, el, key, value);
  }
}

/** Sets or removes the attribute `key` of `el`. */
function patchAttribute(core: RendererCore, el: Element, key: string, nextValue: unknown): void {
  // `v-model` on a checkbox reads these as values, which an attribute would turn into strings.
  if (key === "true-value") Reflect.set(el, "_trueValue", nextValue);
  else if (key === "false-value") Reflect.set(el, "_falseValue", nextValue);

  if (BOOLEAN_ATTRIBUTES.has(key)) {
    if (key === "hidden" && typeof nextValue === "string" && /^until-found$/i.test(nextValue)) {
      core.native().setAttribute(el.__node_id, key, nextValue);
    } else if (nextValue || nextValue === "") core.native().setAttribute(el.__node_id, key, "");
    else core.native().removeAttribute(el.__node_id, key);
  } else if (
    typeof nextValue === "string" ||
    typeof nextValue === "number" ||
    typeof nextValue === "boolean"
  ) {
    core.native().setAttribute(el.__node_id, key, nextValue);
  } else if (nextValue === null || nextValue === undefined) {
    core.native().removeAttribute(el.__node_id, key);
  } else {
    // objects stringify as in a browser attribute
    // oxlint-disable-next-line typescript/no-base-to-string
    core.native().setAttribute(el.__node_id, key, String(nextValue));
  }
}

/**
 * {@link RendererOptions.patchProp} applies one changed `v-bind`/
 * attribute/event prop to a host element.
 *
 * ### `style`
 *
 * A string is the whole inline style. The host parses its declarations and replaces every
 * declaration set before. An object is diffed against the entries already sent for this element.
 * - `core.native().setStyle` runs for each entry that is new or changed.
 * - `core.native().removeStyle` runs for each sent entry that is now absent, `null`, or not a
 *   string or number. After a removal, `core.native().setStyle` runs again for every remaining
 *   string or number entry.
 * - An object that follows a string starts from an empty style.
 * - `null` and `undefined` remove every declaration.
 * - A key takes kebab-case (`flex-direction`) or camelCase (`flexDirection`). If an object names
 *   one property more than once, the value set most recently applies.
 *
 * ### `onXxx`
 *
 * The key registers `nextValue` as a listener for `xxx`, taking a function
 * or an array of them. A falsy `nextValue` unbinds that key's listener. Any
 * other value keeps a listener that runs nothing, and a development build
 * warns about it. A nested array runs its functions. Any other entry that is
 * not a function runs nothing, and a development build warns about it when
 * the event fires. A falsy entry of the array itself is skipped without a
 * warning.
 * - Order: each distinct key (`onClick`, `onClickOnce`) is its own listener.
 *   Keys that share the event, phase and passivity run in the order first
 *   registered, a re-patch keeps its place, and the host sees one registration
 *   per element, event, phase and passivity. Capture registrations run before
 *   every bubble registration, also on the target. Within a pass,
 *   registrations run in the order the host registered them.
 * - Propagation: `stopImmediatePropagation()` stops the listeners after it.
 * - Timing: a listener attached while an event is being handled first runs
 *   for the next event; events are told apart by the `eventId` the host puts
 *   on each one.
 * - Modifiers: a trailing `Once`/`Passive`/`Capture` suffix (from Vue's
 *   `.once`/`.passive`/`.capture` modifiers) is stripped first. `.once`
 *   removes the listener after it fires once, and a listener that has fired
 *   stays spent until its key is removed. `.capture` registers the listener
 *   for the phase in which the event travels down to the target, and
 *   `.passive` ignores `preventDefault()` calls inside it.
 * - Event names: `onXxx` listens for the hyphenated name (`onMyEvent` listens
 *   for `my-event`), and `on:xxx` listens for the name after the colon as
 *   written (`on:myEvent` listens for `myEvent`). The listener runs when the
 *   host dispatches that name. `GlobalEventHandlersEventMap` gives the event type of each
 *   name the host dispatches.
 * - Errors: an error a handler throws, or a rejection of an async handler,
 *   goes to the `onErrorCaptured` hooks and the app's `errorHandler`. Every
 *   handler of an event runs even when an earlier one fails, until one calls
 *   `stopImmediatePropagation()`. An error that no hook or `errorHandler`
 *   takes is logged to the console in a production build, or raised to the
 *   host's error report when `throwUnhandledErrorInProduction` is set. A
 *   development build warns and raises it to the host's error report, once
 *   per failing handler.
 *
 * ### `onxxx`
 *
 * A lowercase key that names a handler property of the element, such as
 * `onclick`, assigns `nextValue` to that property. A string `nextValue`
 * clears the property and goes to `core.native().setAttribute` like other props.
 *
 * ### `value`, `checked` and `selected`
 *
 * On an element that has the property, `value` gives the string of the value, and `null` and
 * `undefined` give `"on"` on a checkbox and `""` elsewhere. The bound value is kept for
 * `v-model`. `checked` and `selected` take `""` as `true` and `null` and `undefined` as `false`.
 * Each is then written as the attribute of the same name too, which the reset of a form reads, and
 * `null` and `undefined` remove the attribute. The `.prop` modifier does the same, and an element
 * whose tag has a hyphen keeps them as properties only.
 *
 * Each value of a checkbox bound with `v-model` sets its attribute and keeps the bound value.
 * - `true-value`
 * - `false-value`
 *
 * ### `aria` properties
 *
 * A key of the form `aria` plus an upper case letter that the element has as a property, such as
 * `ariaLabel`, on an element outside the SVG namespace, assigns that property. `null` and
 * `undefined` assign `""` to a property that reads a string and `null` to any other. A key the
 * element lacks and a key on an SVG element go to the attribute path below.
 *
 * ### `.prop` and `^attr`
 *
 * A key that starts with `.` assigns the property that the rest of the key names, whether or not
 * the element has it, as the properties below are assigned. A key that starts with `^` goes to the
 * attribute path below under the rest of the key.
 *
 * ### Properties
 *
 * A key that is not a boolean attribute and that the element has as a property, such as
 * `defaultValue` or `tabIndex`, assigns that property. The attribute path takes these keys:
 * `spellcheck`, `draggable`, `translate`, `autocorrect`, `form`, `sandbox` on an `<iframe>`, `list`
 * on an `<input>`, `type` on a `<textarea>`, `width` and `height` on an `<img>`, `<video>`,
 * `<canvas>` or `<source>`, and every key on an SVG element but `innerHTML` and `textContent`.
 * - A property that reads a boolean takes `true` for `""` and `false` for `null` and `undefined`.
 * - `null` and `undefined` give `""` to a property that reads a string and `0` to one that reads a
 *   number, and then remove the attribute of that name.
 * - `innerHTML` and `textContent` ignore `null` and `undefined`.
 * - A property that cannot take the value is left as it is, and a development build warns unless
 *   the value was `null` or `undefined`.
 *
 * ### Other props
 *
 * A truthy value or `""` for a boolean attribute (`checked`, `disabled`, `hidden`, `inert`,
 * `multiple`, `required`, `selected` and the names Vue treats as boolean) goes to
 * `core.native().setAttribute` as `""`, except `hidden="until-found"` in any letter case, which
 * goes as it is. A falsy value other than `""` goes to `core.native().removeAttribute`. Any other
 * string, number or boolean goes to `core.native().setAttribute` as it is. A `null` or `undefined`
 * `nextValue` goes to `core.native().removeAttribute`, which includes a prop that is absent from
 * the new vnode. Any other value (an object, array, function or symbol) goes to
 * `core.native().setAttribute` as `String(nextValue)`. An `onUpdate:` key is a component event and
 * sets nothing.
 *
 * @param core - the incajs bindings to drive the native tree through
 */
export function createPatchProp(
  core: RendererCore,
): RendererOptions<unknown, Element>["patchProp"] {
  return (
    el: Element,
    key: string,
    _prevValue: unknown,
    nextValue: unknown,
    namespace?: unknown,
    parentComponent?: ComponentInternalInstance | null,
  ): void => {
    if (key === "style") {
      patchStyle(core, el, nextValue);
    } else if (isOn(key)) {
      // A component's `v-model` update event; Vue binds nothing for it on an element.
      if (!key.startsWith("onUpdate:"))
        patchEvent(core, el, key, nextValue, parentComponent ?? null);
    } else if (key.startsWith(".")) {
      patchDomProp(core, el, key.slice(1), nextValue);
      patchFormState(core, el, key.slice(1), nextValue);
    } else if (key.startsWith("^")) {
      patchAttribute(core, el, key.slice(1), nextValue);
    } else if (isNativeOn(key) && key in el) {
      if (typeof nextValue === "string") {
        Reflect.set(el, key, null);
        core.native().setAttribute(el.__node_id, key, nextValue);
      } else {
        Reflect.set(el, key, nextValue);
      }
    } else if (
      namespace !== "svg" &&
      key.charCodeAt(0) === 97 &&
      ARIA_PROPERTY.test(key) &&
      key in el
    ) {
      // The current value tells a text member from an element member.
      // Only a cleared value needs it.
      const clears = nextValue === null || nextValue === undefined;
      try {
        Reflect.set(
          el,
          key,
          clears ? (typeof Reflect.get(el, key) === "string" ? "" : null) : nextValue,
        );
      } catch {
        // An element member throws for a value that is no element; the throw is ignored.
      }
    } else if (
      (key === "checked" || key === "selected" || !BOOLEAN_ATTRIBUTES.has(key)) &&
      shouldSetAsProp(el, key, namespace)
    ) {
      patchDomProp(core, el, key, nextValue);
      patchFormState(core, el, key, nextValue);
    } else {
      patchAttribute(core, el, key, nextValue);
    }
  };
}
