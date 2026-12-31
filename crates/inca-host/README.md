<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# inca-host

The runtime binary behind an inca app: given the path to a prebuilt JS
entry file, it installs `__inca_native__` bindings and a `console`,
evaluates the entry as an ES module, and opens a GPUI window rendering
whatever tree it mounted. The app's `console` output goes to stderr.

```sh
cargo run -p inca-host -- path/to/bundle.js
```

Beside that entry it reads `inca.json`, if one is there: the name the
platform calls the app, its reverse-DNS identifier, and the size and title
its window opens at. Anything missing falls back to a default.

On Linux the host connects to the display server that `WAYLAND_DISPLAY`,
else `DISPLAY`, names. When that server cannot be reached it writes one line
naming the variable to stderr and exits 1. With neither set it runs without
a window.

The window carries an application menu with a `Quit` item, bound to `cmd-q`
on macOS and `ctrl-q` elsewhere. Only macOS draws a menu bar for it.

With no path argument the host looks for `bundle.js` beside its own executable, then beside it in
`../Resources/`. When it finds none, it reads the absolute path of `bundle.js` from
`INCA_BUNDLE_PATH`. A set variable that is relative, not UTF-8 or names no file is an error and the
host exits 1. An empty variable is unset. An explicit path argument ignores the variable.
`--print-config` with no path uses the same lookup. A launcher sets the variable for the host it
starts and never passes an inherited value.

It loads that one entry file, resolving any `import` in it against its
own directory on disk, with no knowledge of Vite, dev servers, or HMR, and
never watches for changes. Rebuild the bundle and re-run it to pick up
an edit.

With `--dev` the host also reads JSON-RPC messages on stdin and writes its
own on stdout. It starts the entry and serves those messages while the entry's
top-level `await` is pending. The window opens at the entry's content size once
the `await` settles. An entry still pending after 2 seconds opens the window at
the size the config gives, else the size of the content already mounted, else
the default size. When the app reports a failed load with
`__inca_dev__.setLoadFailed(true)`, the window stays closed until a load
succeeds, and a new attempt reported by the app restarts the 2 seconds. While a
reload's load is pending, notifications go to the loading app, and to the
window's app after the load settles.

A debug build with the `automation` feature also answers `click`, `type`, `select`, `snapshot` and
`waitIdle` under `--dev`: a click at the center of a node, typed text and input-method steps, a
choice of an option through the popup of a `select`, a copy of the node tree with the boxes of the
last frame, and a pass that runs the queued work and draws a frame. A notification with one of
these names runs in the host and is not relayed into the app. A release build with the feature fails
to compile.

`--print-config` reads the `inca.json` beside the entry, prints the settings
the host applies as JSON, and returns after printing. A `null` marks a value
the app leaves open: its `html` element sizes the window, and an unset limit
stays open. Given no path, it prints the config of the `bundle.js` found by
the lookup above. It exits 0 after printing. When the path is not a file, or the
`inca.json` beside it cannot be read or parsed, it prints nothing on
stdout, writes one line to stderr and exits 1. For a value of the wrong
type or broken JSON the line is `failed to read <file>: <path>: <reason>`,
where `<path>` is a JSON array of the keys and indices that lead to the
value, `["window","width"]`, and `[]` for the whole file.

```sh
cargo run -p inca-host -- --print-config path/to/bundle.js
```
