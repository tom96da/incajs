<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Dev protocol (host ↔ dev-client)

The messages `inca-host` and the Node process that spawns it exchange during
development, HMR delivery included. `@incajs/cli`'s `dev-client` is the Node end: it launches the
host binary and speaks every message below. [FFI.md](./FFI.md) covers the other boundary, JS
calling into Rust inside the host process.

## Transport

The protocol is opt-in:

```sh
inca-host --dev <path-to-bundle.js>
```

Without `--dev` the host reads no stdin and writes no protocol messages, as
described in `crates/inca-host/README.md`.

| Stream | Direction | Carries |
| --- | --- | --- |
| host stdin | client → host | protocol messages |
| host stdout | host → client | protocol messages only |
| host stderr | host → client | human-readable logs, and the running app's own `console` output |

One JSON object per line, UTF-8, `\n`-terminated. Diagnostics go to stderr.

A client drains stdout while the child lives. The host writes through an
unbounded channel on its own thread, so a client that stops reading does not
stall the app, and the host buffers without a limit.

A client logs a stdout line that is not a JSON-RPC object to stderr and
carries on.

## Startup

With `--dev` the host reads stdin from the start. It relays notifications
that arrive before `ready` into the loading app, except the requests of "Automation".

An entry whose evaluation settles in time opens the window at the app's
content size, then the host sends `ready`. An entry still pending 2 seconds
after it started opens the window at the size the config gives, else the
size of the content already mounted, else the default size, then the host
sends `ready`. The window resizes to the app's content once the app mounts.

While the app reports a failed load, the window stays closed. The window
opens when the load succeeds, or 2 seconds after the app reports a new
attempt, including a report and its retraction made within one poll.
`shutdown` answers at any time.

## Envelope

[JSON-RPC 2.0](https://www.jsonrpc.org/specification), one object per line.

```json
{"jsonrpc": "2.0", "id": 1, "method": "reload"}
{"jsonrpc": "2.0", "id": 1, "result": null}
{"jsonrpc": "2.0", "method": "ready", "params": {"protocol": 0}}
```

- A request carries an `id`. Its response echoes the `id`, so answers stay
  matched when several requests are in flight.
- A notification has no `id` and takes no response. `"id": null` makes it a
  request.
- An unrecognized `method` in a request is answered `-32601` with the
  message `unknown method: <method>`. In a notification it is relayed into
  the running app (see "Extending it").
- Unused `params` are ignored.

## Messages

### To the host

| `method` | Response | Meaning |
| --- | --- | --- |
| `reload` | `null` once the new bundle's evaluation ends | Re-read the bundle at the entry path the host started with and evaluate it afresh. The window keeps the `name`, `identifier` and `window` it opened with, and the reload reads `dev` and `root` again. The window keeps the old bundle meanwhile. A later `reload` replaces a pending one, and every queued id gets the later outcome. Relayed notifications go to the loading bundle while it is pending, and to the window's bundle after it settles. |
| `shutdown` | `null` | Exit 0. The client kills the child if it has not exited after the response. |

### Automation

A debug host built with the `automation` Cargo feature also answers the requests below. A release
build cannot enable the feature, and a host without it answers them `-32601`. Each request acts on
the app in the window. The host answers after the work of the request has run. On a host with the
feature, a notification with one of these names runs the request and is not relayed into the app.

| `method` | `params` | Response | Meaning |
| --- | --- | --- | --- |
| `click` | `{"node": number}` | `null` | Presses and releases the primary button at the center of the node's box, after a `waitIdle` pass. A node with no box is clicked at its nearest ancestor with one. The request does not check which node receives the click. |
| `type` | `{"node"?: number, "steps": [step]}` | `null` | Focuses the node when one is given, then runs the steps in order and draws a frame after each key. A step is `{"kind": "text", "text": string}` (one key press per character: `keydown`, the text, `keyup`; `\n` is Enter, `\t` is Tab, any other control character is refused), `{"kind": "mark", "text": string}`, `{"kind": "commit", "text": string}` or `{"kind": "unmark"}` (the focused text control's input method; no key event). A key press has no `code`, sets no Shift for an uppercase letter or a symbol, and a character that is not on the US layout is a key press too. A `text` step during a composition first ends the composition and keeps its text, then types the key. The host fires `compositionend` before the text, the `keyup` has `isComposing` false, and a `\n` during a composition fires no `beforeinput`. |
| `select` | `{"node": number, "option": number}` | `null` | Clicks the `select` `node` as `click` does unless its popup is open, moves the highlight of its popup to the option `option` with ArrowDown or ArrowUp, presses Enter and draws a frame. It answers `-32602` when `node` is no `select`, `option` is not an enabled option of it, the popup does not open or the option cannot be highlighted. A popup that the last of these leaves open closes with nothing chosen. |
| `snapshot` | none | a node or `null` | The node tree under the document element, as it is now, with the boxes of the last drawn frame, or `null` when the document has no document element or it is a `<style>` or `<template>` element. `head`, `<style>` and `<template>` elements, their content and comments are left out. |
| `waitIdle` | none | `null` | Runs the queued jobs and the requested frame callbacks, then draws a frame. A timer is not waited for. |

A node is `{"id": number, "tag": string, "text": string | null, "role": string | null, "name":
string | null, "description": string | null, "states": object | null, "checked"?: boolean,
"attributes": object, "bounds": {"x", "y", "width", "height"} | null, "children": [node]}`. `text`
is the content of a `#text` node and `null` for every other node. `checked` is the checkedness of a
checkbox or radio button `input`, and every other node has no such key. `role` is the role of an
element and `null` for an element with none and for a text node. `name` is the accessible name of an
element, `""` when it has none, and `null` for a text node. `description` is the accessible
description of an element, `""` when it has none, and `null` for a text node. `states` holds the
states of an element that are set, and is `null` for a text node: `disabled`, `required`, `readOnly`
and `busy` as `true`, `checked` and `pressed` as `true`, `false` or `"mixed"`, `expanded` and
`selected` as `true` or `false`, `invalid` as `true`, `"grammar"` or `"spelling"`, and `current` as
`true`, `"page"`, `"step"`, `"location"`, `"date"` or `"time"`. An element with no state set has
`{}`, and an `aria-hidden` element keeps its states. `bounds` is the border box in window
coordinates, in logical pixels, or the box of a text node's text, and `null` for a node the last
frame did not draw.

### From the host

| `method` | Kind | Meaning |
| --- | --- | --- |
| `ready` | notification | The window is open and the first bundle's evaluation has ended (see Startup). `params.protocol` is the host's method-set revision. A client compares it with the revision it was built for. On a mismatch it reports on its own stderr and terminates the child. |
| `appError` | notification | The running app raised something the host caught and recovered from: an exception thrown by an event listener, a failing promise job, or a promise rejected with no handler. `params` is `{"message": string, "stack": string \| null}`. `message` is the thrown value as text, and `stack` is `null` when the value has none. The app's own `console` output goes to stderr. |

## Extending it

**New methods.** Add one and document it under Messages. An unrecognized
method follows the Envelope rules, so the two sides can be upgraded
separately.

**Bundler traffic.** A bundler integration sends notifications whose `method`
names the producer and whose `params` carry the payload. The host relays a
notification with an unrecognized `method` into the running app as
`globalThis.__inca_dev__.receive?.(method, paramsJson)`, where `paramsJson`
is `params` as a JSON string. A relay that throws, or finds no
`__inca_dev__.receive`, is reported as an event listener's throw is.

The app sends a notification back with `__inca_dev__.send(method,
paramsJson)`. It parses `paramsJson` as JSON and writes it out as a
notification named `method`. Invalid JSON raises a `TypeError`.
`__inca_dev__` exists only under `--dev`, as a global that a script
cannot replace or delete.

The app reports a failed first load with `__inca_dev__.setLoadFailed(failed)`.
`true` says the load failed and a retry may follow. `false` says a new
attempt begins or the load recovered. The call changes a host flag only, and
the wire protocol is unchanged.

Vite's `ModuleRunnerTransport` frames travel as `{"method": "vite",
"params": {...}}` notifications in both directions. A `fetchModule` goes from
the host to the client, and an HMR update goes from the client to the host.
`dev-client` depends on no bundler. The CLI's own commands pass it the handle
that owns a payload.

**Compiling app source.** `__inca_dev__.compile(params, body, filename)`
returns an async function: `(async function (params) {` on line 1 and `body`
from line 2. `params` is an array of strings, bound as the parameters in
order, and each entry fits on one line. The function runs in strict mode in
the global scope. A frame on line N of `body` reports line N + 1 of
`filename`, and columns are exact on every line. Line numbers count `\n`,
`\r\n` and `\r`. A `//` comment on the last line of `body`
is allowed.

`params` and `body` run as code, so pass trusted source. A NUL byte in any
argument raises an error, and an argument of the wrong type raises a
`TypeError`. A syntax error raises a `SyntaxError` whose stack names
`filename` and the line (the original position when `body` carries a map).

### Source maps

The host reads the last `//# sourceMappingURL=` line of each module it loads:
the body that `compile` receives, the entry bundle and each chunk. A `data:`
URL carries the map inline. Any other value is a percent-decoded path beside
the module, such as `bundle.js.map`, and the map's `sources` are relative to
the map. The first line of a `compile` body is line 2 of `filename`, so a map
for it starts with one empty line.

The stack of an error the host reports (`appError`, a `-32000` error and the
console output of an `Error`) names the original file, line and column for
every frame of such a module. A module whose map is missing or unreadable
keeps the generated positions. The `stack` property a script reads from an
`Error` itself holds the generated positions and names the file `filename` for
its first compile and `filename?t=N` for a later one, where `N` is unique to
each compile.

## HMR delivery

HMR runs on Vite's Runtime API (`vite/module-runner`).

- The `ModuleRunner` runs inside QuickJS. Vite hands the evaluator `__vite_ssr_exports__` and
  `__vite_ssr_import__` as same-realm objects, so the runner runs beside the evaluator. Only
  `fetchModule` results and HMR payloads cross the boundary, as JSON.
- A custom `ModuleRunnerTransport` carries those messages between the Node process and the host
  over the stdio channel `dev-client` owns, as the `vite` notifications of
  [Extending it](#extending-it).
- The CLI's own evaluator runs the transformed module source inside QuickJS. It subclasses Vite's
  `ESModulesEvaluator`. Its module step builds each module with `__inca_dev__.compile`, so a frame
  the host reports names the module. The host maps the frame to the original source through the
  inline source map that Vite appends ([Source maps](#source-maps)).

## Failure handling

The host never exits because of a message it couldn't use.

| Situation | Code | Response |
| --- | --- | --- |
| A line that isn't valid JSON | `-32700` | `id` is `null`, as there was none to read |
| Valid JSON that is no request object: not an object, no `jsonrpc: "2.0"`, no readable `method`, or an `id` that is not a string, a number, or null | `-32600` | `id` is `null` |
| A `method` this host doesn't implement | `-32601` | echoes the request's `id` |
| `click` with no `node` that is a node id, or `click` or `type` naming a node not in the snapshot (the tree under the document element) | `-32602` | echoes the request's `id` |
| `type` with params that do not match, a control character other than Enter and Tab, a node that does not take the focus, or an input-method step with no focused text control | `-32602` | echoes the request's `id` |
| An automation request before the window opens or after it closed | `-32001` | echoes the request's `id` |
| A panic in the host | `-32603` | `id` is `null`. The panic message also goes to stderr |
| A bundle that throws, or whose top-level `await` rejects, while being evaluated | `-32000` | echoes the `id`, after an `appError` for each job failure of that load. The window keeps the tree it already has |
| A *first* bundle that throws or rejects before the window opens, or an entry file that can't be read | `-32000` | reported with `id` `null` after an `appError` for each job failure of that load, then exit 1 |
| A *first* bundle whose top-level `await` rejects after the window opened | — | an `appError` notification, and the window stays |
| An exception the running app raised and the host caught | — | an `appError` notification, and the window keeps rendering. See Messages. |

`-32000` carries a thrown JS value: `message` is the value as text, and
`data` is `{"stack": string | null}`.

The host answers on the thread that runs the app's JS, so an app stuck in a
loop answers nothing, `shutdown` included. A client times out and kills the
child.

A reload evaluates the new bundle into a fresh `Engine` and `Host`, and swaps
the window over only if that succeeds.

## App config (`inca.json`)

A build writes `inca.json` beside the entry:

```json
{
  "name": "Demo",
  "identifier": "org.inca.demo",
  "window": { "width": 1024, "height": 768, "title": "Demo" },
  "root": ".."
}
```

Every member is optional. The CLI writes `root` into every build, so every
build has the file. `name` is what the platform calls the running app,
`identifier` its reverse-DNS id, and `window` the size, title, resizability
and minimum size it opens at. `root` is the app's root relative to the file's
directory, and `dev.stackPaths` is how a stack names a file, `relative` from
the root (the default) or `absolute`; only `inca dev` writes `dev`.

The host reads it once at each load of the bundle, before it evaluates the
entry. `name`, `identifier` and `window` apply when the window opens, `dev` and
`root` at each load. It reaches the file the same way whether a client spawned
it or a person double-clicked a packaged app. A missing file reads as the
defaults in silence. A file that cannot be read or parsed is named
on the host's stderr and reads as the defaults too. `--print-config` refuses
such a file with exit 1 and one stderr line, `failed to read <file>: <path>:
<reason>`, where `<path>` is a JSON array of keys and indices (`[]` for the
whole file); a client reads that line. An I/O failure has no path. It refuses a
value no window can use the same way: a blank `name`, `identifier` or `title`,
and a size that is not a finite number above zero.
