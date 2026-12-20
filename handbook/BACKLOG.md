<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Backlog

Desktop-app-shaped gaps and quality-of-life fixes that fall outside
[ROADMAP.md](./ROADMAP.md)'s phased plan — things noticed while building.
Entries are ordered by ID within a priority, and any of them can be picked up at
any time, independent of the phase currently in progress.

Once a project needs external visibility or outside contribution, this
should move to GitHub Issues instead; for now, a single Markdown file is
enough overhead for a single maintainer plus AI pairing.

Each entry has a stable ID and a metadata line: the units it touches
(bridge, window, gpui, host, jsenv, core, cli, docs, ci), a size (S, M, L, or a range
such as S–M) and an impact (High, Medium, Low). `Status: needs repro` marks an
entry whose fix needs a manual reproduction first. Entries are grouped by
priority:

- P1: High impact, or picked up first.
- P2: Medium impact.
- P3: Low impact, or blocked on a design decision.

A fixed entry is deleted and its ID is never reused.

## P1

- **B-121 `:style` leaves out some CSS value and key forms**
  `Units: node · Size: S · Impact: Low`

  `:style` takes `px` as the only unit, so `"1em"`, `"10pt"` and `"50%"` for
  a size warn. A key that starts with `-` is unknown, except `-webkit-appearance`, so vendor
  prefixes (`-webkit-flex`) and custom properties (`--gap`) warn, and CSS accepts both. Percentages
  for sizes and shorthands are B-085.

- **B-123 The style vocabulary is not emitted as JSON and TypeScript types**
  `Units: gpui,core,cli · Size: L · Impact: Medium`

  `StyleProps` (`packages/core/src/types.mts`) copies the host's vocabulary
  by hand. Vue's `CSSProperties` type lists only CSS properties, so an
  editor that checks `:style` flags the host's own keys.
  `inca_node::STYLE_KEYS` lists the keys, their CSS names, value kinds and
  keyword names, but no description, and the padding and margin keys carry
  no precedence. A generator that writes JSON and TypeScript types from it,
  with descriptions added to the declaration, gives tools one source. It
  also needs the range of each kind as data, the synonyms inside a keyword
  list (`auto` and `scroll`), and a choice of the spellings the types
  expose: the host takes camelCase, kebab-case and snake_case keys at run
  time. The types let an editor check `:style` keys, and a Vite plugin
  can warn about static keys with file and line during the build. The
  Tailwind class resolver of Phase 7 reads the same data, and B-001 builds on
  the types. It follows B-121, which leaves out some CSS value and key forms.

## P2

- **B-012 The window and the app control each other only at start**
  `Units: bridge,host,core · Size: L · Impact: Medium`

  The host takes the window's size and title from the config and the
  `html` element. Each size axis fits once, when its content size first
  becomes known (`open()` and `maybe_auto_resize_to_content` in
  `crates/inca-host/src/app.rs`). A later change of the `width`/`height`
  of `html`, or of the title the app wants, leaves the window as it
  is, and the app has no binding to move it. A resize by the user stays in
  the window, and the host sends the app no event for it. The target is a
  window that the app and the user can both control at any time. GPUI has
  `Window::resize` and `Window::set_window_title`
  (`third_party/zed/crates/gpui/src/window.rs:2622, 2732`). Reaching them
  from JS is a binding, and settling which of these an app owns is Phase 9
  item 1.

- **B-014 A packaged app's console output reaches nobody**
  `Units: host,cli · Size: L · Impact: Medium`

  The host writes the errors and panics of a packaged app to a log file for
  each run. `inca dev` relays the console output of the app, so it is visible
  while developing. A double-clicked `.app` writes the console output to a
  stderr nothing reads. Where that output could go per platform and whether an
  app can opt out are undecided.

- **B-036 Reverting a script edit under HMR sometimes applies nothing**
  `Units: cli · Size: M · Impact: Medium · Status: needs repro`

  Editing `onClick` in `examples/click_counter` from `clicks.value += 1` to
  `+= 2` and then `+= 3` applies each value on the next click. Editing back
  to `+= 1` sometimes leaves the app on `+= 3`: the host receives nothing,
  the count keeps its value and the increment stays 3. A later style edit
  applies the style only. Linux and macOS both showed runs that applied the
  revert and runs that left it.

  A Vite dev server with `@vitejs/plugin-vue` delivers every revert: 18 of
  18 edits over six sessions, including reverts to the startup content. The
  loss sits in the CLI pipeline (`fileChangedPlugin`, the module runner, the
  50 ms merge of saves) or between the editor save and the watcher. A repro
  records the terminal output and the time between saves.

- **B-059 The host sets no time limit, and nothing follows a stop by an engine limit**
  `Units: jsenv,host · Size: M · Impact: Medium`

  The engine can stop a call after the time of `Limits::time`, and the host
  sets none. That stop skips `catch` and `finally`: a stop inside an update of
  the window's content leaves the update queue of Vue unfinished and the
  window never updates again, with the error reported only. A memory or
  stack error is catchable and reaches the reporter, and nothing else
  happens. Fix: decide a default time, a setting that turns the limit on,
  and what the host does after a stop: show the error in the window, ask to
  restart, or quit with a status.

- **B-097 `console` prints some classes and built-ins unlike Node**
  `Units: jsenv · Size: M · Impact: Medium`

  Properties keyed by a `Symbol` and extra properties on an array, a typed
  array or an `Error` are dropped. A `WeakMap` and a boxed primitive print
  as a plain object, `{}`, where Node prints `WeakMap { <items unknown> }`
  and `[Number: 1]`. `%o` leaves out the hidden fields of a typed array. A
  nested string, and an object key that is not an identifier, is always
  single-quoted, where Node picks the quote that avoids escaping. A class prints
  `[Function: A]`, where Node prints `[class A]`. An async or generator function
  loses its label. `ArrayBuffer` and `DataView` print `{}`. `Math`, `JSON`, an
  iterator and `arguments` lose their tag, a `WeakSet` prints as a plain object,
  and the own properties of a function are dropped.

- **B-122 Colors take fewer notations than CSS**
  `Units: gpui,docs · Size: M · Impact: Medium`

  A color is a `0xRRGGBB` number, a hex string of 3, 4, 6 or 8 digits,
  `transparent`, `rgb()` or `rgba()`. CSS adds, from small to large:
  `currentcolor`, `hsl()` and `hsla()` in the comma and the space syntax with
  an alpha, the 148 color names, `hwb()`, `lab()`, `lch()`, `oklab()`,
  `oklch()`, `color()`, `color-mix()`, relative colors, `light-dark()`, system
  colors, `none` and `calc()` inside `rgb()`, and `rgb(10%20%30%)` without
  spaces. `var(--x)` waits for CSS variables. A parsing crate such as
  `csscolorparser` covers part of the list, and its range needs a check before
  use. Only `background`, `border_color`, `outline_color` and `text_color` take a
  color. Per-side border colors, `box-shadow` and `text-decoration-color` come with the properties
  they belong to.

- **B-126 No test resolves `incajs/vue` and `incajs/style` through the published `exports`**
  `Units: cli,core · Size: S · Impact: Low`

  No test installs the packed `incajs` into a scratch app and resolves `incajs/vue` and
  `incajs/style` through the published `exports`. The UI tests cover the workspace link.

- **B-344 `SubtleCrypto` is missing every method except `digest()`**
  `Units: jsenv · Size: L · Impact: Medium`

  Browsers have `generateKey()`, `importKey()`, `exportKey()`, `sign()`, `verify()`, `encrypt()`,
  `decrypt()`, `deriveKey()`, `deriveBits()`, `wrapKey()` and `unwrapKey()`, and `CryptoKey`.
  Packages that import or generate a key fail. Fix: add `CryptoKey` and the algorithms one family
  at a time, each as a `SubtleCrypto` method in Rust, behind the same buffer rules as `digest()`.

- **B-410 A hidden child makes a padded scroll container scroll by its padding**
  `Units: gpui · Size: S · Impact: Medium`

  A container of 100 by 100 with `padding: 20px` and `overflow: auto` whose content fits scrolls by
  20 px on both axes, shows its scroll bars and reads `scrollHeight` and `scrollWidth` 20 px too
  large when one child has `display: none` (`v-show="false"`, `hidden`). `gpui` starts the scroll
  range at the smallest child origin, and the layout puts a hidden node at the corner of its
  parent, before the anchor child the range relies on (`crates/inca-gpui/src/element/wheel.rs`).
  Fix: leave a hidden child out of the scroll range.

- **B-411 An element with `display: none` still draws its outline**
  `Units: gpui · Size: S · Impact: Medium`

  A hidden element with an `outline` draws a ring of 4 by 4 px at the corner of its parent. `gpui`
  skips the children of a hidden element, but the parent paints the outline wrapper whatever the
  display of the element (`crates/inca-gpui/src/element/outline.rs`). A border on the same element
  draws nothing. Fix: skip the wrapper for an element with `display: none`.

- **B-412 Moving or detaching a scrolled container fires `scroll` in the next frame**
  `Units: window · Size: S · Impact: Medium`

  Moving a scrolled element to another place, or detaching it, resets its offset to 0 but keeps the
  offset last reported, so the next frame sees a movement and fires `scroll`. Chromium resets
  `scrollTop` to 0 and fires nothing. A Vue list that reorders scrolled items meets it
  (`crates/inca-window/src/view.rs`, `reset_scroll`). Fix: update the reported offset with the
  reset.

- **B-413 Typing after typing over a selection makes a second undo step**
  `Units: document · Size: S · Impact: Medium`

  With all of `hello` selected, typing `abc` and pressing Ctrl+Z once leaves `a`. Chromium goes
  back to `hello` with the old selection. Typing over a selection opens a step, and the next typed
  character starts a new one (`crates/inca-document/src/text/history.rs`). Fix: every `insertText`
  is a typing edit, and only an edit over an empty range joins the open step.

- **B-414 A falsy `:style` leaves `style=""` on the element**
  `Units: core · Size: S · Impact: Medium`

  `:style="null"` after a style keeps an empty `style` attribute, so `[style]` still matches. Vue
  removes the attribute in that case (`packages/core/src/vue/patchProp.mts`). Fix: remove the
  attribute for a falsy value.

- **B-417 A `capture` option that is not a boolean registers a bubble listener**
  `Units: core · Size: S · Impact: Medium`

  `addEventListener("x", f, { capture: 1 })` registers a listener for the bubble phase, and
  `removeEventListener` with a truthy `capture` that is not `true` finds nothing. Web IDL converts
  the option to a boolean (`packages/core/src/eventTarget.mts`). Fix: convert `capture` to a
  boolean in both methods.

- **B-433 A setter on `Object.prototype` or `Array.prototype` changes the results of natives**
  `Units: bridge,jsenv · Size: M · Impact: Medium`

  Many natives build their results with [[Set]], which runs a setter inherited by the object. After
  `Object.defineProperty(Array.prototype, 0, { set() {}, configurable: true })`, `insertMarkup`
  returns `[null, 11]`, `removeNode` returns `[]`, and `childNodeIds` of a parent with one child
  returns `[]`, so core sees no children and no inserted range. `getAll` of `URLSearchParams`
  returns an empty array. A `done` getter on `Object.prototype` ends the iterators of
  `URLSearchParams` at once, a `value` setter makes `[...el.classList]` read `[null, null]`, and
  a `name` or `timeOrigin` setter drops the key from the `toJSON` of a mark and of `performance`.
  Chromium keeps every result. The places are `crates/inca-bridge/src/node/mutation.rs`,
  `node/insert_markup.rs`, `abort/statics.rs`, `token_list/iterator.rs`, every native that returns
  a `Vec<NodeId>`, and in `inca-jsenv` `url/iterator.rs`, `url/params.rs`, `timeline/entries.rs`,
  `time.rs` and `structured_clone/buffer.rs`. `array_of` (`crates/inca-bridge/src/event/object.rs`)
  and `geometry.rs` already define their properties, as do `insertNodes` and the removed subtrees
  that `removeChild`, `setInnerHtml` and `setOuterHtml` return.
  Fix: one helper that defines an own data property and one that builds an array of own elements,
  used by every place.

- **B-434 `tooltip`, `term` and `definition` never have an accessible name**
  `Units: document · Size: S · Impact: Medium`

  `<div role="tooltip">hello</div>` and `<dt>hello</dt>` get the name `""`, and so do they with
  `aria-label`. Chromium names a `tooltip` and a `term` (`dt`, `dfn`) from their contents and from
  `aria-label`, and a `definition` (`dd`) from `aria-label`. The three roles are marked as
  prohibiting a name (`crates/inca-document/src/semantics/roles.rs`), and the name is `""` before
  `aria-label` is read. Fix: name `tooltip` and `term` from contents and author, and `definition`
  from author.

- **B-435 The wiring tests pass when a JS listener throws**
  `Units: host · Size: S · Impact: Medium`

  The wiring scenes collect the errors that a listener reports into a list that no test reads, and
  print nothing, so a test that asserts that nothing happened passes with every listener throwing.
  With the focus recorder made to throw, four focus tests still pass. Some scenes print the errors
  and never fail, and the scroll scene hands the list to the test
  (`crates/inca-host/tests/wiring/support/`). Fix: one reporter in the rig that fails the test on
  the first error, and an explicit list for the tests that expect one.

- **B-436 CI does not lint or type-check `examples/`, `scripts/`, `docs/` and the root configs**
  `Units: ci · Size: S · Impact: Medium`

  The lint job runs `oxlint`, `oxfmt` and `tsc` on `packages` only, while its path filter fires on
  `examples/**` and the root configs, so a type error in an example, in a script or in
  `vitest.config.ts` passes CI (`.github/workflows/ci.yml`). The areas are clean today. Fix: run the
  root `pnpm lint`, `pnpm format` and `pnpm typecheck`.

## P3

- **B-001 Vue template type-checking**
  `Units: core · Size: M · Impact: Low`

  `vue-tsc` mechanically works (verified
  against a vanilla `create-vue` scaffold), but it wouldn't catch anything
  in this repo's `.vue` files today. There's no `JSX.IntrinsicElements`/
  `GlobalComponents` typing wiring `packages/core`'s `StyleProps`
  (`packages/core/src/types.mts`) into Vue's template type system, so a
  `:style` binding or a `v-for` has nothing to check against. Declaring
  that typing is the prerequisite; only after that does adding `vue-tsc`
  (plus the full `vue` package, `@vue/tsconfig`) actually buy anything.
  The same typing covers event names: a misspelled `@click`, or a `v-on`
  object key such as `onMousedown`, fails the check, and custom event names
  keep a `string` entry.

- **B-002 Linux runtime dependencies in `inca package`**
  `Units: cli · Size: L · Impact: Low`

  Measured on an
  `aarch64` release build — 8 direct `NEEDED` libraries, desktop-typical
  except `libxkbcommon-x11`. Vulkan and Wayland are `dlopen`ed, and a
  Vulkan ICD is GPU-specific, so neither can be bundled meaningfully. The
  binary carries no `RPATH`/`RUNPATH`, so bundling anything means adding
  an `$ORIGIN` rpath (as `third_party/zed/script/bundle-linux` does) or a
  launcher first. `FREETYPE2_NO_PKG_CONFIG=1` drops `libfreetype` by
  building it statically; `RUST_FONTCONFIG_DLOPEN=1` only defers the
  failure to runtime. Whether this is worth doing at all is the question.

- **B-003 The documented Linux dependencies are wider than the binary's**
  `Units: docs,ci · Size: S–M · Impact: Low`

  In
  v0.0.3's published binaries FreeType is linked statically (its symbols
  are defined in the executable, no `NEEDED` entry), and fontconfig is
  replaced by the `fontconfig_parser` crate — neither architecture
  references a single `Fc*` symbol, though arm64 still carries a
  `libfontconfig.so.1` `NEEDED`. `README.md` and `docs/guide/index.md`
  list both as required. Measure what a minimal Ubuntu 22.04 actually
  needs to launch, then narrow both files. The set moved on its own when
  the build image changed, so a CI check on the binary's `NEEDED` list
  would keep the docs honest.

- **B-005 The dev protocol always ships inside `inca-host`**
  `Units: host,cli · Size: L · Impact: Low`

  `crates/inca-host/src/dev.rs`
  (stdin/stdout JSON-RPC, the stdout writer thread, `reload`) compiles into
  every `inca-host` binary, including the ones `inca package` distributes,
  even though a packaged app never passes `--dev` and never runs any of it.
  Worth a way to drop it from a release build — a Cargo feature gating
  `mod dev;` and the CLI's `--dev` flag, built once for `inca dev`'s own use
  and once (without the feature) for packaging — once it's worth the two
  build configurations that implies. The code is about 0.14% of the binary,
  so the gain is a smaller surface in a distributed app. Decide it together
  with how a packaged app finds and trusts its bundle.

- **B-006 QuickJS bytecode precompilation**
  `Units: jsenv,host,cli · Size: L · Impact: Low`

  Precompile JS to QuickJS bytecode
  ahead of time instead of parsing source at startup.

- **B-008 `dependabot.yml` is missing the `npm`/`cargo`/`github-actions` ecosystems**
  `Units: ci · Size: S · Impact: Low`

  It currently only auto-updates the devcontainer image/
  features.

- **B-013 GPUI window options with no `inca.config.ts` surface**
  `Units: host,cli · Size: M–L · Impact: Low`

  `window_bounds`,
  `titlebar.title`, `is_resizable`, `window_min_size` and `app_id` are
  wired; the rest of `WindowOptions` is not. `window_background` is felt:
  it is a `WindowBackgroundAppearance` (opaque, transparent, blurred), not
  a color, so it can't fill what a fixed-size root in a larger window
  leaves uncovered. A background color needs a full-size wrapper node in
  `HostedApp::render`, plus a matching `RuntimeConfig` field and an update
  to `tests/tests/config_contract.rs`. The remainder (`is_minimizable`,
  `is_movable`, `window_decorations`, `kind`, `display_id`, `focus`,
  `show`, `tabbing_identifier`, `titlebar.appears_transparent`,
  `titlebar.traffic_light_position`) is Phase 9 item 1's scope.

- **B-016 `inca.json`'s shape is declared twice**
  `Units: cli,host · Size: M · Impact: Low`

  `RuntimeConfig` in
  `packages/cli/src/config/loader.mts` and `AppConfig` in
  `crates/inca-host/src/config.rs`. `tests/tests/config_contract.rs` holds
  them to each other, so a member added to one side alone fails. Generating
  one from the other (`ts-rs`, `schemars`) would remove the duplication, at
  the cost of making one language's build depend on the other's — not worth
  it at eight fields. Revisit if the shape grows, or if the dev protocol's
  messages want the same treatment.

- **B-017 `icon` names two different things**
  `Units: host,cli · Size: M · Impact: Low`

  `inca.config.ts`'s `icon` is an
  `.icns` path, copied into the macOS `.app` bundle by `inca package`.
  GPUI's `WindowOptions.icon` is an `Arc<RgbaImage>` the X11 backend sets
  on the window, and nothing sets it. A Linux app therefore has no window
  icon at all. Either the config's `icon` feeds both, or the name says
  which one it is.

- **B-026 More `MouseEvent`/`KeyboardEvent` fields could reach JS**
  `Units: document,gpui,bridge · Size: M–L · Impact: Low`

  `MousePayload`/`KeyPayload` in `crates/inca-document/src/event/payload.rs`
  carry a deliberate subset of each DOM type's own fields. What's between
  each missing one and landing differs:
  - `screenX`/`screenY` are `Window::bounds`' origin plus the client
    position. Wayland reports no window position, so they equal
    `clientX`/`clientY` there, and X11 may report an origin that leaves out
    the window decorations. The fix direction is a platform query in `gpui` for the
    client area's screen position.
  - A key the input method takes during a composition fires no `keydown` or
    `keyup`, where browsers fire `keydown` with `keyCode` 229. The fix
    direction is a flag from `gpui` that marks a key the input method
    consumed, so the host fires the events with `isComposing` and 229.
  - Blocked on `gpui` itself: `code` and `location` — `Keystroke`
    (`third_party/zed/crates/gpui/src/platform/keystroke.rs`) carries
    only `{ modifiers, key, key_char }`, with no layout-independent
    scancode and no left/right or numpad distinction to recover either
    from. `location` is 0 for every key and `code` is an empty string. The
    fix direction is a `gpui` platform change that reports the scancode and
    the key location, then `code` and `location` read them.
  - `getModifierState` supports Control, Shift, Alt, Meta and Accel.
    `gpui`'s `Modifiers` holds four flags (plus `function`), so the lock
    keys (`CapsLock`, `NumLock`, `ScrollLock`) and `AltGraph`, `Fn`,
    `Hyper`, `Super` and `Symbol` return false. The fix direction is a
    platform query added to `gpui` for the lock state.
  - `key` for a shifted letter is upper case and for Shift+1 with no
    `key_char` it is `"1"`. The fix direction is a keyboard layout table in
    `inca-gpui`, or the layout's shifted character reported by `gpui`.

- **B-145 `contextmenu` fires on the press on every platform**
  `Units: gpui,bridge · Size: S · Impact: Low`

  `contextmenu` fires after `mousedown` of the secondary button, which is the
  macOS and Linux timing. Windows fires it after `mouseup`. Fix: when a
  Windows host ships, the root tracker in `inca-gpui` dispatches it from the
  secondary button's release on that platform.

- **B-146 Pointer fields of `click` follow Chromium only**
  `Units: bridge,docs · Size: S · Impact: Low`

  `click`, `auxclick` and `contextmenu` report `isPrimary` false. WebKit and
  Firefox report `true`, Firefox reports `pointerId` 0 and
  WebKit puts the click of a key at the center of the element and `pressure`
  0.5 on `contextmenu`. Fix: switch `isPrimary` to `true` and add the
  keyboard-click center once Chromium does.

- **B-148 `pointercancel` is never dispatched**
  `Units: gpui,bridge,docs · Size: S · Impact: Low`

  The host dispatches no `pointercancel`. Browsers fire it when a drag starts
  (Pointer Events, "suppress a pointer event stream"). The window losing focus
  during a press is a second trigger. Fix: dispatch it when B-155 starts a
  drag and when a press is reset.

- **B-027 No Playwright-driven GUI tests of the app**
  `Units: host,cli · Size: L · Impact: Low`

  The host answers `click`, `type`, `snapshot` and `waitIdle` on the dev
  protocol. A Playwright-style test also needs a Locator library, which B-107
  holds.

- **B-033 `[inca] reload`/`[inca] update`'s timing isn't the useful number**
  `Units: cli,host · Size: M · Impact: Low`

  both only measure how long the bundler took to prepare an update, not
  how long until the app actually applies it and the screen reflects
  it. Getting the real number needs the host to confirm back to Node
  once an update is actually applied, which no dev-protocol message
  does today.

- **B-037 Dev relay hardening (`__inca_dev__`)**
  `Units: bridge,host · Size: S–M · Impact: Low`

  Three related gaps in `crates/inca-host/src/dev/globals.rs`. `install_dev`'s
  `send` accepts any method name, including the host's own reserved ones
  (`ready`, `appError`), so a running app can spoof a host notification.
  `call_dev_receive` discards whatever `.ok()?` swallows when reading
  `__inca_dev__`/`receive` off globals, rather than capturing it as an `EngineError`. `receive` is
  invoked via a bare `Function::call`, leaving `this` unbound instead of
  bound to `__inca_dev__` — `handbook/PROTOCOL.md`'s own
  `__inca_dev__.receive?.(...)` implies a method call. Also,
  `PROTOCOL_VERSION` (`crates/inca-host/src/dev/wire.rs`) is still `0`
  despite this new relay surface landing; bump it or write down that it's
  a backstop that doesn't move on every feature addition.

- **B-038 The stdout writer channel is unbounded**
  `Units: host · Size: M · Impact: Low`

  `StdoutWriter::spawn`
  (`crates/inca-host/src/dev.rs`) backs its writer thread with
  `async_channel::unbounded`, so a client that stops reading stdout never
  blocks the host — it grows the host's memory without limit instead.
  Fixing the behavior itself means a bounded channel with real backpressure.

- **B-069 Node ids restart on every full reload while the window survives**
  `Units: gpui,host · Size: M · Impact: Low`

  Nodes are keyed to gpui by a node id that restarts at 0 on every full reload
  while the window survives. Per-element state such as a pending mouse-down or
  hover can carry over to a different node. A scroll offset can likewise carry
  over to a new scrolling container that gets the same id. Found by reading;
  not reproduced.

- **B-074 The development window and a production build differ in the `define` globals**
  `Units: cli · Size: S · Impact: Low`

  Under HMR the runtime installs, on the app's `globalThis`,
  each `define` value whose key is a plain identifier and whose code is a JSON
  literal. A production build inlines the `define` values and has no such
  globals, so the development window and a production build differ. Apply
  `define` in the module runner's pipeline.

- **B-075 A failed host start in inca dev is handled differently per mode, and the checks overlap**
  `Units: cli · Size: S–M · Impact: Low`

  `dev()` stops right away when no host binary resolves or the path is not a
  file. `startHost` handles every other start failure. Without HMR it prints
  "failed to start the host", keeps running and retries on the next rebuild.
  With HMR it stops.

  A file that exists but is not executable passes `assertHostBin` and takes
  the mode-dependent path above.

  `dev()` and `HostClient.start` each call `assertHostBin` on the same path.

  With HMR, a host that cannot start ends `inca dev` with exit code 0, where the errors page says
  it ends with a non-zero code.

  A possible fix: every start failure ends `inca dev` in both modes, which
  removes the retry path. Keep one check, and decide whether it should verify
  the execute permission.

- **B-079 A scrollbar has no track click, no arrow buttons, no `scrollbarWidth` and no `scrollbarColor`**
  `Units: node,gpui,core · Size: M · Impact: Low`

  A press on the track does nothing, no arrow button is drawn, `scrollbarWidth` and
  `scrollbarColor` are ignored, and a thumb drawn over the content hides at once where
  Chromium fades it out in under 200 ms.

  Fix: a press on the track scrolls by the client size toward the pointer and repeats while the
  button is held. The arrow buttons need the arrow geometry of the browser, measured per
  platform. `thin` and `none` change the reserved width, and the colours need parsing in
  `inca-style`.

- **B-082 Wheel scrolling has `gpui`'s axis rules and no gesture latching**
  `Units: gpui · Size: M · Impact: Low`

  A vertical wheel scrolls a container that scrolls only on x, and a
  horizontal wheel scrolls a container that scrolls only on y, where Chromium
  scrolls nothing. Only the
  dominant axis of a diagonal delta moves. The rules are `axis_step` in
  `crates/inca-gpui/src/element/wheel.rs`. The DOM latches a continuing
  gesture to the container it started on. Here a gesture moves to the parent
  as soon as the inner container reaches its limit.

- **B-084 Wheel scrolling differs from the DOM at the edges**
  `Units: gpui,bridge · Size: M · Impact: Low`

  There is no `overscroll-behavior` and no rubber-banding. Line deltas are
  scaled by `gpui`'s line height, which differs from the browser's.

- **B-085 Some box style values are not accepted**
  `Units: node · Size: M · Impact: Low`

  `width`, `height`, `min_*` and `max_*` take px numbers or px strings (or
  `"auto"`) only, and `padding` and `margin` take px numbers or px strings
  (`margin` also `"auto"`), so percentages are ignored, and `flex_basis` is not
  a key. `padding` and `margin` read one value per key, so the CSS shorthand
  `"1 2 3 4"` is ignored.

- **B-086 Some `console` methods only approximate the standard**
  `Units: jsenv · Size: M · Impact: Low`

  A format string supports `%s`, `%d`, `%i`, `%f`, `%o`, `%O`, `%c` and `%%`.
  `%d` reads a number argument through `parseInt` of its text, so `console.log("%d", 1e21)` prints
  `1` where Node prints `1e+21`. Fix: convert a number argument of `%d` with `Number()`.
  `%o` follows Node with `showProxy` off, but leaves out the hidden
  properties of a function and of an `Error`, such as `[stack]` and
  `[message]`. Fix: list the non-enumerable own properties of a function and
  of an `Error`. `%c` applies the `color` declaration only, with the basic
  color names, and the Console Standard leaves `%c` undefined. Fix: map the
  CSS properties `background-color`, `font-weight`, `font-style` and
  `text-decoration` to terminal styles, and accept hex, `rgb()` and `hsl()`
  values of `color`. A conversion that throws prints the value as `dir` does,
  where the standard throws. A `Symbol` or a label whose `toString` throws
  becomes the default label where the standard throws. `time`, `timeLog` and
  `timeEnd` always print milliseconds. `dir` ignores its `options`. `dirxml`
  formats like `log`. `clear` closes the open groups and leaves the terminal
  as it is. `groupCollapsed` prints its lines like `group`, since a terminal
  cannot fold them. `table` ignores a `columns` argument that is not an array,
  and drops properties keyed by a `Symbol` and a `Symbol` column name. `table`
  prints a `Map` or a `Set` as `log` does, where Node and Chromium draw a table. A row that is an
  object without own enumerable keys, or a function, adds a `Values` column holding `{}` or
  `[Function: f]`, where Node 26 draws only the other columns and an empty row. `console.table({})`
  prints `{}`, where Node draws an empty table (`crates/inca-jsenv/src/console/table.rs`). Fix:
  decide that a row is tabular by its type, object or function, and not by its key count. `trace`
  reads its stack through the global `Error`, which a script can replace.

  Printed values differ from the standard in these ways:

  - A string nested in an array or object, and an object key that is not an
    identifier, is quoted without escaping backslashes or control
    characters, so it can break a line.
  - An object or collection that refers back to itself prints `[Object]`,
    `[Array]`, `[Map]` or `[Set]` at the depth limit, with no circular
    marker. An `Error`'s `cause` is not printed.
  - A `Map`, `Set`, `Date` or `RegExp` prints without its own properties and
    without its subclass name, where the standard prints both, as in
    `Map(0) { foo: 1 }`. An object that only inherits from `Map.prototype`
    prints as `{}`. A `Proxy` around any of the four prints as its target.
  - A long object, array, `Map` or `Set` is never wrapped across lines,
    where the standard wraps long output.
  - A `RegExp` has one color, where the standard highlights its parts.
  - `%s`, `%d`, `%i` and `%f` convert an array that holds a `Proxy` through
    the array's own string form, which runs the `Proxy`'s traps.

- **B-093 A control character in a `productName` writes an invalid `Info.plist`**
  `Units: cli · Size: S · Impact: Low`

  `encodePlist` escapes `&`, `<` and `>` but passes every other character
  through. A `productName` or `identifier` holding a control character such
  as `U+0001` produces a document that XML 1.0 forbids, which `plutil -lint`
  rejects. The config check could refuse such a name, or the encoder could
  drop the character; neither is decided.

- **B-094 Intel macOS hosted runners are being retired**
  `Units: ci · Size: M · Impact: Low`

  GitHub has announced that it will stop supporting the Intel architecture on
  macOS hosted runners after the macOS 15 image retires in autumn 2027.
  `macos-26-intel` exists and no newer notice gives its retirement date.
  `ci.yml` and `cd.yml` build the x64 macOS host on that runner, so its end
  date limits how long the host can be built natively. A fallback is to
  cross-compile `x86_64-apple-darwin` on the arm64 runner and run a smoke
  test under Rosetta 2, which does not exercise Metal on Intel hardware.

- **B-095 The platform lists are kept in sync by hand**
  `Units: ci,cli,docs · Size: S · Impact: Low`

  The set of published host platforms is written in `npm/*/package.json`, the
  CLI's `optionalDependencies`, `host/package.mts`, `cd.yml` (the matrix, the
  manifest list in `verify`, two `for pkg in` loops and the four `Compress the`
  steps), the README and guide tables, and the Makefile's `LICENSE_PACKAGES` and
  `NOTICE_PACKAGES`. A platform missing from the `Compress the` steps publishes
  a package with no binary, and an npm publish cannot be undone. A test could
  read all of them and compare against the non-private `npm/*` manifests, since
  a platform is published when its manifest is not private. A `publish` step
  could check that every non-private host package has `bin/inca-host.br` and
  `incajs.host.sha256` before `pnpm publish`. This is needed before the Windows
  hosts are added.

- **B-096 `missing_docs` is not enforced**
  `Units: node,style,gpui,bridge,jsenv,ci · Size: M · Impact: Low`

  `inca-node` lacks docs on 24 public items, `inca-style` on 23, `inca-gpui` on
  38, `inca-bridge` on 6 and `inca-jsenv` on 2, as
  `RUSTDOCFLAGS="-W missing-docs" cargo doc -p <crate> --no-deps` counts
  them. `inca-host` has none. Setting
  `missing_docs = "warn"` under `[workspace.lints.rust]` applies to every
  crate that inherits the table. It fails CI, which runs clippy with
  `-D warnings`, until the gaps are filled. A crate cannot opt out of one
  inherited lint, so a crate that is not ready needs
  `#![allow(missing_docs)]` in its source.

- **B-098 The app cannot hook a reload or a shutdown**
  `Units: bridge,core,host · Size: M · Impact: Low`

  Nothing tells an app that a reload is about to discard its session or
  that the host is shutting down. The intended design adds no binding. The
  host dispatches a named event at `window` through the existing
  `addEventListener` path. The hook is observe-only: when a reload's hook
  would fire, the new bundle has already loaded, so there is nothing left to
  veto. A handler can await only microtasks that have already settled,
  because the job queue drains once after the hook and the reload stops the
  timers of the old session, and QuickJS has no I/O to resume it.
  `packages/core` wraps the event names in helpers, so the strings never
  become app-facing API.

- **B-101 `rust-version` has no floor check of its own**
  `Units: ci · Size: S · Impact: Low`

  `rust-version` equals the pinned toolchain, so it states no real floor.
  That holds while the crates have no consumers outside this repository.
  Once app crates compile against them (roadmap Phase 13), `rust-version`
  drops below the pin and needs its own CI job. The job installs the floor
  toolchain and runs `cargo +<msrv> check`, where `+<msrv>` overrides
  `rust-toolchain.toml`. It is a second toolchain, so it adds a second full
  gpui build under its own `Swatinem/rust-cache` key.

- **B-102 The HMR state e2e test timed out once in CI**
  `Units: ci,cli · Size: S · Impact: Low`

  `tests/tests/hmr-quickjs-state.test.mts` timed out once in CI at the edit
  that fixes a broken script: the second mount did not show up within the
  30 s `WAIT_TIMEOUT_MS`. The same job passed on a re-run. The path is the
  recovery from a broken live edit, which works in manual use. The test's
  own comments note a race between the `file-changed` event and the
  module's re-evaluation. A longer timeout would hide the cause. Logging the
  host's stderr and the HMR events at the point of the timeout would show
  which one is missing.

- **B-105 The quickjs module mirrors two gaps of rquickjs**
  `Units: jsenv · Size: S · Impact: Low`

  A panic stored by a Rust callback stays with the runtime until rquickjs
  resumes it, because the function that resumes it is private to rquickjs.
  `Value::as_proxy` returns `None` for a proxy whose target is callable, so
  `proxy_target` keeps one `unsafe` block. A fix in rquickjs would remove
  both.

- **B-106 Expose the app session to a framework test environment**
  `Units: host · Size: M · Impact: Low`

  A test environment that app authors use needs mocks and direct event
  firing. `Session` stays private until that environment is designed, and
  `Harness` covers what the host's own tests need.

- **B-107 A Locator library for the automation requests**
  `Units: host,cli · Size: L · Impact: Low`

  The host answers `click`, `type`, `snapshot` and `waitIdle`. A Node Locator
  library (`getByRole`, `getByText`, `getByTestId`, auto-wait, scroll into view and
  the interactability checks of a click) under `@playwright/test` builds on
  them, with the client moved into its own package below it. `getByRole`
  reads the `role` and `name` of each snapshot node. Whether it skips hidden
  elements is open, and with it whether the client needs a computed hidden
  flag on each node, since a stylesheet `display: none` cannot be seen from the
  attributes. A `click` whose point lies under a scrollbar reaches the bar: the
  scroll container gets `pointerdown`, `mousedown`, `pointerup` and `mouseup`
  and no `click`, and the node under the bar gets nothing. The library's scroll
  into view moves the point into the client area of the scrolling ancestor.
  Decide it together with B-005, which keeps the shipped binary's protocol
  surface small.

- **B-108 Screenshots in tests**
  `Units: host,ci · Size: L · Impact: Low`

  gpui renders headless on macOS only, and Linux has no offscreen renderer.
  Image comparison such as `toMatchSnapshot` needs one.

- **B-110 Real text shaping in the harness on macOS**
  `Units: host · Size: S · Impact: Low`

  Linux uses the platform text system headless. macOS needs a direct text
  system, so text widths there come from the fake one.

- **B-114 `inca dev` mixes the bundler's output with its own lines**
  `Units: cli · Size: S · Impact: Low`

  A failed rebuild prints the bundler's `build started...` line and its boxed
  error frame between the stamped `[inca]` lines, so one failure appears in
  two output styles.

- **B-116 `inca package` on Linux writes no icon and no `.desktop` file**
  `Units: cli · Size: M · Impact: Medium`

  `icon` takes a macOS `.icns` file, and only the macOS package uses it. A
  Linux package holds the host binary and the bundle, so a launcher or a task
  bar shows no icon. Linux needs an icon format such as PNG or SVG and a
  `.desktop` file that matches the window's `identifier`.

- **B-129 The host draws no default look for interactive states**
  `Units: gpui,core · Size: L · Impact: Low`

  The host adds no look for `:hover` and `:active`, on a checkbox and a radio button too. Fix: a
  preset stylesheet (hover and press looks) that an app switches on and off.

- **B-141 `hidden="until-found"` renders and focuses as an unhidden node**
  `Units: gpui,bridge · Size: M · Impact: Low`

  The Hidden Until Found state keeps the box and skips painting its content
  (`content-visibility: hidden`), and its content cannot take focus. The fix
  adds a `content-visibility` style that skips painting and the focus
  handles of the subtree, and maps `until-found` to it.

- **B-140 A container with `pointer-events: none` becomes `target`**
  `Units: gpui,core · Size: M · Impact: Low`

  Every container under the pointer can become `target`, whatever its style.
  Once a `pointer_events` style key exists, a container that sets `none`
  skips its target marker and its hitbox, so the next container below reports
  itself.

- **B-155 Drag-and-drop events are unsupported**
  `Units: gpui,bridge,docs · Size: L · Impact: Medium`

  `dragstart`, `drag`, `dragover`, `drop` and `dragend` listeners have no
  effect. Fix: start a drag from a `draggable` node on pointer movement and
  dispatch the sequence to the source and the drop target.

- **B-156 Touch events are unsupported**
  `Units: gpui,bridge,docs · Size: L · Impact: Low`

  `touchstart`, `touchmove`, `touchend` and `touchcancel` listeners have no
  effect, and a touch tap produces the mouse events and a `click`. A long
  press fires nothing. Fix: dispatch the touch sequence from `gpui` touch
  input with `touches` and `changedTouches`.

- **B-160 Element reads see the last drawn frame**
  `Units: gpui,bridge,core · Size: L · Impact: Medium`

  `getBoundingClientRect()`, the `offset*` and `client*` members and the
  `offsetX` and `offsetY` of mouse events use the box of the last drawn
  frame. A node created or changed in the same task reads as before the
  change, or as zeros. A read in `onMounted` gets zeros. A keyboard click has
  the client position `(0, 0)`, so its offsets count from there. Fix: a layout
  pass the bindings can call, or a notification after each frame, which fits
  the rule that JS does not run per frame.

- **B-161 Offsets of a template `ref` differ from the browser**
  `Units: core · Size: S · Impact: Low`

  `offsetParent` is always the direct parent. A browser uses the nearest
  positioned ancestor, and the offsets measure from it. Fix: pick the nearest
  ancestor with a `position` once that style exists.

- **B-162 Style warnings print as plain text outside the console**
  `Units: jsenv,host · Size: L · Impact: Low`

  `console` prints decorated lines, with colors, class names and the detail of
  `%o`. A style warning such as
  ``ignoring unknown style key `justifyContent` on node 1 (div) `` is a plain line that the
  document model writes to its default sink, so it cannot use that output. Fix: `console::install`
  returns a writer handle, plain data with `write(level, line)`, which enters the console before
  the decoration of each log level. `inca-host` builds the warning sink of the document model from
  the handle and sets it, so a line from Rust and a line from `console` get the same decoration.
  The decoration of each log level is meant to become that of the npm package `consola`, and the
  handle leaves that change to the decoration alone.

- **B-163 A failed transform of the app's modules shows after the host has started**
  `Units: cli · Size: S–M · Impact: Low`

  The development server transforms the entry before it starts the host. The failure of an
  import of the entry shows after the host has started, once, when the host fetches it
  over the `vite` relay.
  Fix: transform the imports of the entry before `startHost`, and keep the transform of a saved
  file fresh. Evaluation and mount errors still need the host's wait.

- **B-169 The Vue warning trace prints in the text color**
  `Units: core · Size: S · Impact: Low`

  The frames of an `Error` value print dimmed. Vue writes the component trace
  of a warning (`at <App>`) as plain string arguments of `console.warn`, so
  the host cannot tell it from other text, and `inca-jsenv` must not know
  Vue. Fix: the Vue adapter sets a default `app.config.warnHandler` that
  receives the message and the trace as separate values and prints the trace
  through `%c` with a gray `color`. The handler an app sets itself takes
  precedence.

- **B-172 Scroll members of a template `ref` and of `window` read the last drawn layout**
  `Units: gpui,bridge,core · Size: M · Impact: Low`

  The scroll maxima of an element and of the viewport (`window.scrollX`, `window.scrollTo()` and
  the other scroll members of `window`) come from the last drawn frame. Two differences from a
  browser remain:
  - An offset set beyond the end, or before the first draw, is clamped at the
    next frame, so a read right after the set returns a smaller offset. A
    browser clamps at once.
  - For a `visible` or `clip` element, `scrollWidth` and `scrollHeight` equal
    the client size. A browser reports the size of the content, overflow
    included.

  Fix: a layout pass the bindings can call, as in B-160. Both need the layout
  of the current tree.

- **B-174 `behavior: "smooth"` scrolls jump**
  `Units: gpui,bridge,core · Size: M · Impact: Low`

  The scroll methods of an element and of `window` (`scrollTo`, `scrollBy`, `scrollIntoView` and
  the like) apply every scroll at once. A browser animates a `smooth` scroll.

  Fix: an animation the host drives per frame, because the JS runtime does not
  run per frame.

- **B-175 The `scrollend` event is missing**
  `Units: gpui,bridge · Size: M · Impact: Low`

  Chromium and Gecko fire `scrollend` once a scroll has settled. The host fires
  `scroll` alone. A script write can fire `scrollend` in the same pass right
  after `scroll`. A wheel scroll needs a time threshold, because no frame
  follows the last wheel step and a quiet frame in the middle of a gesture
  would end it early.

  Fix: a `gpui` executor timer that fires `scrollend` after the threshold, with
  a rule for trackpad momentum. The threshold and the rule are design
  decisions.

- **B-176 `scroll-margin` and `scroll-padding` are missing**
  `Units: core,bridge · Size: M · Impact: Low`

  A browser keeps a node that `scrollIntoView()` or focus brings into view a
  `scroll-margin` away from the container edge, and a container's
  `scroll-padding` sets the edge that scrolling stops at. The host scrolls the
  node flush with the container edge in both cases.

  Fix: add `scroll-margin` on nodes and `scroll-padding` on containers as
  style keys, and subtract them from the client rectangle in the reveal geometry
  before aligning.

- **B-178 A queued scroll into view waits for any later frame**
  `Units: bridge · Size: S–M · Impact: Low`

  `scrollIntoView()` on a node with no box yet waits for the next frame. When
  no change requests a frame, such as a node that stays at `display: none`,
  the call stays queued and scrolls whenever a later frame draws. A browser
  scrolls at once, because layout is synchronous.

  Fix: request an animation frame when the call is queued, and give the host
  binding the window handle it needs for that.

- **B-194 Protocol lines produced during quit teardown are dropped**
  `Units: host · Size: S · Impact: Low`

  `close_writer_on_quit` closes the dev stdout writer in a gpui quit observer,
  before gpui clears its windows and flushes effects. A line produced in that
  teardown reaches a closed channel and is logged and dropped. The writer's
  join has no timeout either, so a parent that stopped reading a full stdout
  pipe makes the quit hang. `SHUTDOWN_TIMEOUT` bounds only the futures. Found
  by reading; not reproduced.

- **B-196 `#[gpui_cases]` drops parts of the function signature**
  `Units: gpui,bridge · Size: S · Impact: Low`

  `expand` rebuilds the case function from its name, parameters, return type
  and body only. `async`, `unsafe`, generics, lifetimes and a `where` clause
  are lost, so such a test fails to compile. The README does not say so.

- **B-198 Chromium fires `blur` and `focusout` when a focused node is removed or moved**
  `Units: bridge,docs · Size: S · Impact: Low`

  Chromium 153 fires `blur` and `focusout` at the removed or moved node, at the
  call. Firefox 155 and WebKit 26.6 fire neither. The host drops the focus at
  the call and fires neither, like Firefox and WebKit. Measured in
  `tmp/browser-check/focus-detach-results.md`. A fix fires the pair at the call
  and needs a decision on the engine to follow.

- **B-202 Chromium drops a wheel step the host passes on**
  `Units: gpui,bridge · Size: S · Impact: Low`

  Chromium sometimes drops the wheel step when a listener moves an inner
  container to its end: with a listener on the outer element, a passive
  document listener, or a document listener in some layouts. The host passes
  the step to the outer container, as Firefox and WebKit do. Fix: none until
  Chromium's rule is specified; it varies with the listener position and
  layout.

- **B-203 Chromium and the host give the step to different containers**
  `Units: gpui,bridge · Size: S · Impact: Low`

  When a listener moves an inner container off its end, Chromium gives the step
  to the outer container. The host gives it to the inner container, as Firefox
  and WebKit do. With a listener on the document all three engines give the
  step to the inner container. Fix: none until Chromium's rule is specified;
  it varies with the listener position and layout.

- **B-206 `vite()` cannot set `define`**
  `Units: cli,docs · Size: M · Impact: Low`

  `vite()` takes no `define`, so an app cannot set its own compile-time flags. Vue's `features`
  reach `@vitejs/plugin-vue` through its own options. Fix: a `define` option of `vite()`.

- **B-207 An event handler attribute runs nothing**
  `Units: core · Size: L · Impact: Low`

  An attribute that holds code, such as `onclick="count++"`, stays a plain
  attribute and runs nothing, where a browser compiles it into the element's
  handler. Fix: needs a decision on running code from strings.

- **B-211 A lone CR inside a block comment shifts mapped lines**
  `Units: jsenv · Size: M · Impact: Low`

  `QuickJS` counts `\n` and `\r\n` inside a block comment as a new line, and a
  lone `\r` there as none (`quickjs.c:23133-23143`), while the remap counts a
  lone `\r` everywhere, as source map generators do. A frame below such a
  comment maps one line too far.

  Fix: count lines as `QuickJS` does, which needs the remap to track block
  comments in the generated source.

- **B-214 `console.log` of an event shows only `isTrusted`**
  `Units: jsenv,bridge · Size: M · Impact: Low`

  The console prints own properties and calls no getter, and an event owns
  only `isTrusted`, so `console.log(event)` prints
  `PointerEvent { isTrusted: [Getter] }` for a click. Node prints `type`,
  `defaultPrevented`, `cancelable` and `timeStamp`, and browser consoles list
  the getters. Fix: let the host name, per prototype, the getters the console
  reads, and have the event prototypes name their base fields.

- **B-215 The scroll range relies on an anchor child**
  `Units: gpui · Size: S · Impact: Low`

  Every scroll container carries a zero-size, absolutely placed child before
  its children, so that the `gpui` scroll range covers the padding box. `gpui`
  subtracts the border box where the client size is the padding box, and
  measures from the first child box where the range starts at the content
  box. The anchor costs one `gpui` element and one layout node per scroll
  container, and `record_children` skips it and the bar element after the
  children by counting the children from the end. The anchor has no hitbox and
  no listener, and the virtual tree, the snapshot and the `children` of a
  template `ref` do not list it.

  Fix: change the range computation in `gpui` (`div.rs`,
  `clamp_scroll_position` and the content size of the children) and drop the
  anchor once the host can patch `gpui` or an upstream release carries the
  change.

- **B-216 A child's end margin is outside the scroll range**
  `Units: gpui · Size: M · Impact: Low`

  At the maximum offset the child of a scroll container that ends farthest
  meets the end padding with its border box, and `scrollHeight` and
  `scrollWidth` leave its `margin-bottom` and `margin-right` out. Browsers
  include the margin.

  Fix: `gpui` measures the range over the border boxes of the children. The
  range needs the end margins added, for example through a `gpui` change that
  measures margin boxes.

- **B-217 Content that overflows a child is outside the scroll range**
  `Units: gpui · Size: L · Impact: Low`

  A child of a scroll container or of the viewport that is smaller than its own content, with
  `overflow` `visible`, adds only its own box to the range. Content that overflows a `body` with a
  fixed height is outside the range of the viewport. Browsers add the overflowing content.

  Fix: `gpui` measures the direct children only. The range needs the overflow
  of the descendants, computed in the host from the recorded boxes or in
  `gpui`.

- **B-218 The commands resolve the app config through two paths that check different things**
  `Units: cli · Size: M · Impact: Low`

  `inca package` calls `resolveAppConfig`
  (`packages/cli/src/package.mts`). It requires `package.json`, requires a
  usable product name, refuses an `icon` that does not exist and refuses a
  bad `outDir`. `inca build` and `inca config` call `resolveRuntimeConfig`,
  which reads `package.json` only if it is there, checks the product name
  only when one is set and checks neither the icon nor `outDir`; `inca build`
  checks `outDir` through `resolveBuildConfig` and `assertOutDir`. `inca dev`
  runs `resolveBuildConfig`, then `resolveAppConfig`, and on a missing
  `package.json` or name prints `running unnamed. …` to stderr and falls back
  to `resolveRuntimeConfig`. Any other failure there, such as a missing icon,
  stops `inca dev` where `inca build` succeeds.

  Fix: one resolver that runs the checks as separate steps, each command
  choosing the steps it needs.

- **B-220 The CLI spells the config file name twice**
  `Units: cli · Size: S · Impact: Low`

  The Vite adapter and `inca config` each write `inca.json` by name.

  Fix: inject the name through the adapter core, which leaves one spelling.

- **B-221 Events built from script miss some members of their class**
  `Units: bridge,host,core,docs · Size: M · Impact: Low`

  `initUIEvent()`, `initMouseEvent()`, `initKeyboardEvent()` and
  `initCompositionEvent()` are missing. An init dictionary's `view` is not read,
  `relatedTarget` takes any object, and `modifierAltGraph`, `modifierCapsLock`
  and the other `modifier` members are ignored. A built mouse event keeps
  `offsetX` and `offsetY` equal to its client position while it is dispatched;
  browsers measure them from the target's padding edge. `PointerEvent` has no
  `tiltX`, `tiltY`, `twist`, `tangentialPressure`, `altitudeAngle`,
  `azimuthAngle`, `persistentDeviceId`, `getCoalescedEvents()` or
  `getPredictedEvents()`. Every UI event reads `view` as `null`, where browsers
  give `window`. The `dataTransfer` and `targetRanges` members of an
  `InputEventInit` are not read.

  Fix: add the legacy init methods, keep the modifier states in the
  payload and set the offsets from the target's box in `dispatchEvent`. The
  host already exposes `window` and `document`, so `view` can name the
  window. A brand check on `relatedTarget`, so that only elements, `document`
  and the window are accepted, is the stricter option.

- **B-222 A template handler has no event type**
  `Units: core,cli,docs · Size: M · Impact: Low`

  `addEventListener` and the `on<event>` properties take their event type
  from `GlobalEventHandlersEventMap`. A handler in a template, such as
  `@click="(e) => ..."`, is typed by vue-tsc from the element declarations
  of the DOM, which the repository does not provide. Fix: element type
  declarations for vue-tsc, or types generated into `.inca/`, as Nuxt does
  into `.nuxt/`, so that a wrong annotation is an error; that needs a
  stricter constraint on the generic listener type.

- **B-225 Source maps of old compiles are never dropped**
  `Units: jsenv · Size: M · Impact: Low`

  Each compile keeps its generated source and map for the life of the
  context. A long `inca dev` session that edits a module many times keeps every
  version. A function of an old module can outlive the function that compiled
  it, so the host cannot tell when a version is unreachable.

  Fix: keep the newest versions of each file name and drop older ones, or have
  the evaluator hold each module's compiled function for as long as the module
  stays cached, then drop the entry with the function.

- **B-228 The text input lacks commands and members of a browser text field**
  `Units: gpui,bridge,core,docs · Size: L · Impact: Low`

  The macOS shortcuts Cmd+Left, Cmd+Right, Cmd+Backspace, Ctrl+A and Ctrl+E, double- and
  triple-click selection, text drag and drop and a blinking caret are missing. The text types,
  `number` and the date and time types edit as plain text: no type-specific editor refuses a key, so
  text a Number or date type cannot parse can be typed. It reads as an empty `value` and is bad
  input. `maxLength` and `size` are missing.
  Fix: no copy or cut out of a password, and a type-specific editor for the Number, Range, Color,
  date and time types.

- **B-229 `copy`, `cut` and `paste` are never dispatched**
  `Units: gpui,bridge,core,docs · Size: M · Impact: Low`

  The clipboard shortcuts of an `input` read and write the clipboard
  directly, so a `copy`, `cut` or `paste` listener has no effect and cannot
  change or cancel the transfer. Fix: fire a `ClipboardEvent` whose
  `clipboardData` holds the text before the transfer, and skip the transfer
  when a listener calls `preventDefault()`.

- **B-231 A built app fails to load an entry whose top-level `await` is still pending**
  `Units: host · Size: M · Impact: Low`

  `Session::load_with` (`crates/inca-host/src/app.rs`) evaluates the entry with
  `eval_module` before the window opens, and `eval_module` fails with an
  unsettled-promise error when a top-level `await` is still pending once the
  queued jobs have run. `inca dev` runs the same entry, because the serve loop
  keeps advancing a loading session. An entry that awaits a promise settled
  later, such as a timer, loads in development and fails in a built app.
  Found by reading; not reproduced. Fix: start a built app through
  `Session::begin_with` and the serve loop, which also gives it the load wait of
  `inca dev`.

- **B-232 `setTimeout` and `setInterval` refuse a string handler**
  `Units: core,docs · Size: S–M · Impact: Low`

  A handler that is not a function throws a `TypeError`. Browsers convert it
  to a string and run it as global code when the timer fires, unless a content
  security policy forbids it. Choices: accept every string as global indirect
  `eval`, accept only a `TrustedScript`, or keep the `TypeError`. Accepting a
  string opens a path that runs text as code, and the host has no policy to
  limit it, so the choice waits for a decision on Trusted Types and `eval`.

- **B-236 Nested components hit the stack limit at a smaller depth than in browsers**
  `Units: jsenv,host · Size: L · Impact: Low`

  At the 6 MiB stack limit a tree of nested components reaches 493 levels,
  349 for a component in a `div`, and 215 for slot wrappers. Chromium reaches
  750, 562 and 466, Firefox 1498, 1094 and 701, and WebKit 3001, 1716 and
  1164. Matching Chromium needs about 13 MiB, and the main thread of Linux
  has 8 MiB by default. Fix: run the engine on a thread with a larger stack,
  or cut the native frames per call.

- **B-238 `keypress` goes to the node its `keydown` went to**
  `Units: bridge · Size: M · Impact: Low`

  A `keydown` listener that moves the focus or removes the focused node sends
  the `keypress` of the same press, and the typed text, to the node the focus
  left. Chromium, Firefox and WebKit send them to the new focus, or to `body`
  when the node is gone. The host applies a focus request at the next frame,
  and a node that Vue removes stays detached until a frame frees it, so the
  detached node still hears the `keypress`. Fix: apply the focus inside the
  key path before `keypress` fires, then recheck the target.

- **B-239 `keypress` fires for a dead key on macOS**
  `Units: gpui,bridge · Size: S–M · Impact: Low`

  Option+E on a US Mac layout is a dead key. gpui reports the accent as
  `key_char`, so the host fires `keypress` with `key` `´`, and `keydown` reads
  `´` as `key`. Chrome fires `keydown` with `key` `Dead` and `keyCode` 229 and
  no `keypress`. Fix: report a dead key as `Dead` from the platform layer, or
  skip `keypress` for a key that starts a composition.

- **B-241 The log directory below the temporary directory can be prepared by another user**
  `Units: host · Size: S–M · Impact: Low`

  When the host finds no home directory, it writes below the temporary
  directory, where another user can prepare the log directory before the first
  entry. Fix: write in a private directory owned by the user. Another option is
  to let the person choose the save location in an OS dialog when the app
  crashes.

- **B-242 The host binary can't unpack itself**
  `Units: host,ci,cli · Size: L · Impact: Low`

  The host binary ships compressed in its npm package and the CLI unpacks it.
  An app that `inca package` builds holds the unpacked binary, so the app is as
  large as the binary. Fix: make `inca-host` a small launcher that holds the
  compressed binary, unpacks it into a cache directory on the first start,
  checks it and replaces itself with it. On Linux, an anonymous in-memory file
  could skip the cache at the cost of unpacking on every start. On macOS the
  unpacked binary needs its own signature and lives outside the `.app`. The host
  reads the bundle location from `INCA_BUNDLE_PATH`, so the launcher can sit
  away from the bundle. A launcher that finds no bundle must say so itself,
  since the host would report a search beside the unpacked binary.

- **B-248 The platform packages ship no notice for their MIT and Apache-2.0 dependencies**
  `Units: cli,host · Size: M · Impact: Low`

  The root `NOTICE` lists every crate of the published host binaries whose
  license has no MIT or Apache-2.0 option. It lists none of the 460 crates
  licensed under MIT, Apache-2.0 or an `OR` choice of the two, whose licenses
  also ask for their notice in a binary distribution. Fix: widen the generator
  behind `make notice` to those crates.

- **B-249 `:lang()`, `:dir(rtl)` and `:state()` never match**
  `Units: gpui · Size: S · Impact: Low`

  `closest()`, `matches()`, `querySelector()` and `querySelectorAll()` accept
  the three names and match nothing for them, and browsers evaluate them.
  Fix: `:lang()` inherits the `lang` attribute up the ancestors, and `:dir()` reads `directionality`
  of `inca-node`, `dir="auto"` included (`:dir(ltr)` matches every element today). `:state()` waits
  for custom elements.

- **B-251 The QuickJS run of the core tests is not part of CI**
  `Units: core,ci · Size: M · Impact: Medium`

  `pnpm --filter incajs test:quickjs` runs every test file of `packages/core`
  in the quickjs-ng build that npm publishes, and every test passes. No CI step
  runs it, so a change can break it unseen. The runner is checked under Node
  only. Fix: add a CI step for the run and run the runner under Bun. The
  direction is to move the whole core suite to QuickJS; the Node and Bun runs
  stay until then.
  The runner never disposes its runtime: disposing it after the weak-reference
  test of `createApp` makes quickjs-ng abort in `JS_FreeRuntime`. Check this
  again with the CI step and with each engine update.

- **B-255 The packaged app carries no license notice for its bundled JavaScript dependencies**
  `Units: cli · Size: M · Impact: Medium`

  A production build minifies the bundle and drops the `@license` comments of
  Vue and of the other npm packages, and `inca package` adds only the license
  files of the runtime. The app then ships Vue, `incajs` and the developer's own
  dependencies without their copyright notices and license texts. Fix: keep the
  legal comments in the production bundle, or write a notice file from the
  dependencies that end up in the bundle, and copy it into the app next to the
  license files of the runtime.

- **B-256 A held `Attr` misses a removal followed by a set between two reads**
  `Units: core,bridge,gpui · Size: M · Impact: Low`

  An `Attr` from `attributes` asks on each read whether its attribute is still
  set. When Vue or a script removes the attribute and sets it again before the
  next read, the held `Attr` stays attached and `attributes` returns the same
  object. The DOM standard detaches the old `Attr` at the removal and creates
  a new one at the set. Fix: keep a generation counter per attribute in Rust
  that changes on every set after a removal, return it with the value, and
  detach the `Attr` when it differs. Decide it with the Vapor node layer,
  which may need the same identity.

- **B-257 An `Attr` has no `Node` members**
  `Units: core · Size: M · Impact: Low`

  The standard `Attr` is a `Node`, so code typed with it expects `nodeType`,
  `nodeName`, `textContent`, `isConnected`, `ownerDocument` and the other
  `Node` members. The `Attr` objects of `attributes` carry their own members
  only, and those reads return `undefined`. Fix: give `Attr` the `Node`
  members when the Vapor node layer defines the node members of an element.

- **B-258 The QuickJS test runner names a missing global without its cause**
  `Units: core · Size: S · Impact: Low`

  `test:quickjs` prints `the QuickJS context has no global <name>` for every
  `ReferenceError` raised while the bundle evaluates. The error comes either
  from vitest reading a global while it loads, which a stub in the runner
  fixes, or from core code reading a missing global while the test file's
  imports evaluate, which a stub in the config file fixes. Fix: mark in the
  bundle where the test file's own imports start, and name the cause in the
  line.

- **B-259 `decode()` and `encodeInto()` follow the standard order where Chromium differs**
  `Units: jsenv · Size: S · Impact: Low`

  `encodeInto("a", view)` on a view over a detached resizable buffer throws
  `TypeError`, and `decode(view, options)` returns `""` when a `stream` getter
  of `options` detaches the view's buffer. Firefox and WebKit do the same.
  Chromium returns `{ read: 0, written: 0 }` for the first and decodes the
  bytes the view held before the getter ran for the second. The order follows
  the WebIDL conversion of the arguments, which rejects a resizable buffer and
  reads `options` before the method takes the bytes. Fix: none while Firefox,
  WebKit and the standard order agree; change the order if the standard moves
  to Chromium's result.

- **B-260 The `namespaceURI`, `prefix` and `specified` getters of `Attr` accept a foreign receiver**
  `Units: core · Size: S · Impact: Low`

  A getter taken from the prototype of an `Attr` and called on `{}` returns
  `null` for `namespaceURI` and `prefix` and `true` for `specified`. `name`,
  `value` and `ownerElement` throw `TypeError` for the same call, as do all six
  getters in Chromium, Firefox and WebKit. Fix: check the receiver in the three
  getters.

- **B-261 An entry of the run log names the cause of an error only in its text**
  `Units: host,jsenv,bridge · Size: M · Impact: Low`

  An entry of the run log says `error` or `startup`, and the cause of an error
  (a listener, a rejection, a limit stop) stays in the message text. Fix: give
  `EngineError` a kind.

- **B-264 The host tree cannot hold a lone surrogate**
  `Units: node,bridge · Size: M · Impact: Low`

  The host keeps text data as UTF-8, so an offset that falls inside a surrogate
  pair cannot keep the halves. With the data `"a😀b"`, `splitText(2)` leaves
  `"a\u{FFFD}"` and `"\u{FFFD}b"`, and `substringData(2, 1)` returns
  `"\u{FFFD}"`; `insertData`, `deleteData` and `replaceData` with such an
  offset do the same. Chromium, WebKit and Firefox keep the lone surrogates
  (`d83d`, `de00`).

  A string with a lone surrogate that a member writes into the document, as text data or as an
  attribute value, throws a `TypeError`, because the host reads every string as UTF-8. Chromium
  153 and WebKit 26.6 keep it.

  `setRangeText()` of an `input` moves an offset inside a pair to the end of the pair, so
  `setRangeText("X", 2, 2)` on `"a😀b"` gives `"a😀Xb"`. Chromium splits the pair.

  Fix: store text data and attribute values as UTF-16 in the host tree, or as WTF-8, and read a JS
  string into them without the UTF-8 check.

- **B-265 `requestAnimationFrame` callbacks wait while another window covers the app's window on macOS**
  `Units: host,bridge · Size: M · Impact: Low`

  GPUI stops delivering frames to a window that another window fully covers, so
  frame callbacks wait until it is uncovered. Chrome and Safari keep a covered
  window visible and run its callbacks at 60 Hz. Fix: keep the frame source
  running for a covered window that has pending frame callbacks, or drive the
  callbacks from a timer while GPUI reports the window occluded.

- **B-269 A style warning names no source file**
  `Units: bridge,cli · Size: M · Impact: Low`

  The line that the host prints for a rule or a declaration it drops names the
  rule or the declaration only. The host cannot map a sheet to a source file,
  because the `style` element carries no source name. Fix: the build writes a
  source name on the element, and the warning line names it.

- **B-270 CSS `v-bind()` in `<style>` has no effect in the host**
  `Units: core,cli · Size: M · Impact: Low`

  A build of a `.vue` file whose `<style>` block uses `v-bind()` succeeds, because the compiled
  block imports `useCssVars` from `vue`. At mount `useCssVars` throws, because `MutationObserver`
  is not defined. The declaration also reads a custom property that the host drops. Fix: give the
  host `MutationObserver`, custom properties and `var()` values.

- **B-271 `document` and a `DocumentFragment` lack `getElementById()`**
  `Units: core · Size: S · Impact: Low`

  `document` and the fragment that `document.createDocumentFragment()` returns have no
  `getElementById()`. Fix: add it to both.

- **B-272 `^` and `|` stay raw in the path of a URL**
  `Units: jsenv · Size: S · Impact: Low`

  `new URL("http://a/p^q|r").pathname` keeps `^` and `|` raw. Chromium
  percent-encodes both as `%5E` and `%7C`. The parser of the `url` crate
  decides this. Fix: an upstream fix in the crate that encodes both, or an own
  path encode set.

- **B-273 A `pathname` of `//x` on a URL with a path and no host drops the `/.` prefix**
  `Units: jsenv · Size: S · Impact: Low`

  Setting `pathname = "//x"` on `foo:/p` gives `foo://x`, which reads `x` as a
  host. Chromium gives `foo:/.//x`. Fix: an upstream fix in the `url`
  crate, or a check in the setter of the wrapper that adds the `/.` prefix.

- **B-274 `file:` URLs parse differently from Chromium**
  `Units: jsenv · Size: S · Impact: Low`

  The `url` crate keeps `C|` in `file:///C|/x`, accepts `file://C:/x`, drops
  the host `localhost`, keeps the drive letter for `file:///c:/../x` and for
  `/x` against `file:///C:/a/b`, and drops `localhost` for the `hostname`
  setter. Chromium percent-encodes the `|`, rejects `file://C:/x`, keeps
  `localhost` and drops the drive letter in the relative cases. Against
  `file:///D:/y`, `C|/x` gives `file:///C:/x` where Chromium gives
  `file:///D:/C%7C/x`, and `/..//x` gives `file:///D://x` where Chromium gives
  `file:///.//x`. Fix: an
  upstream fix in the crate, or an own `file:` parser.

- **B-275 A space in a host and the label `xn--a` are refused**
  `Units: jsenv · Size: S · Impact: Low`

  `new URL("http://a b/")`, `hostname = "b c"` and
  `new URL("http://xn--a.com/")` fail. Chromium accepts the space and writes
  `%20`, and accepts `xn--a.com`. Fix: an upstream fix in the `url` crate, or an own host parser.

- **B-276 `protocol` set on a URL with an opaque path is refused**
  `Units: jsenv · Size: S · Impact: Low`

  `protocol = "http"` on `mailto:x?q#f` changes nothing. Chromium gives
  `http://x/?q#f`. Fix: an upstream fix in the `url` crate, or handle the
  case in the setter of the wrapper.

- **B-277 The origin of a `filesystem:` URL is `"null"`**
  `Units: jsenv · Size: S · Impact: Low`

  `new URL("filesystem:http://a/t/x").origin` is `"null"`. Chromium gives
  `http://a`. Fix: read the inner URL of the `filesystem:` scheme in the
  `origin` getter of the wrapper.

- **B-278 A trailing space of an opaque path goes when the query or fragment is removed**
  `Units: jsenv · Size: S · Impact: Low`

  With `data:a ?x`, `searchParams.delete("x")`, `search = ""` and, on
  `data:a #x`, `hash = ""` give `data:a`. Chromium keeps the space and gives
  `data:a `. The `url` crate strips it when it clears the query or the
  fragment. Fix: an upstream fix in the crate, or an own serializer for opaque
  paths.

- **B-279 A URL of 4 GiB or more aborts the host**
  `Units: jsenv · Size: S · Impact: Low`

  The `url` crate converts the length of the serialization with `unwrap` in
  `set_query` and `set_fragment`, so a URL over 4 GiB panics, and a panic
  aborts the host. The heap limit does not bound Rust copies, so a script may
  reach it. Fix: refuse a string over a fixed length in `usv`, or an upstream
  fix in the crate.

- **B-281 A `Proxy` record runs all its `getOwnPropertyDescriptor` traps before its `get` traps**
  `Units: jsenv · Size: S · Impact: Low`

  `new URLSearchParams(proxy)` calls `ownKeys`, then the descriptor trap of
  every key, then the `get` trap of every key. The record conversion of Web IDL
  calls the descriptor trap and the `get` trap of one key before the next key.
  rquickjs reads keys with a filter and gives no public way to read the
  enumerability of a symbol key. Fix: read the own property descriptor of each
  key in `record`, which needs a wrapper in the `quickjs` module that turns an
  atom into its key value.

- **B-282 A node moved or detached keeps `:hover` and `:active` until the next hover change**
  `Units: gpui,bridge · Size: S · Impact: Low`

  A keyed move of an element under a still pointer keeps `:hover` and
  `:active`, because gpui reports a hover change only when the element's own
  test differs, and `:active` also returns after a detach and re-attach.
  Chromium, WebKit and Firefox clear both until the next pointer move. A node
  moved under another parent stays `:hover` while its new parent is not, and
  the former ancestors of a detached hovered node keep `:hover` until the next
  pointer move, where browsers clear them at once. Fix: request a hover re-test
  after a move of a node in the hover or press path and clear a press path that
  no longer reaches the root through its recorded parents.

- **B-285 A freed reference throws `NotFoundError` before the node checks run**
  `Units: core · Size: S · Impact: Low`

  `insertBefore` and `replaceChild` check a freed reference or old child
  first. When the node cannot be inserted under the parent, as with a text
  node as the parent, browsers throw `HierarchyRequestError` before
  `NotFoundError`. A reference that is still alive follows the browser order.
  Fix: let the host treat an unknown reference as not a child, at the step
  where the host checks the reference.

- **B-288 The `ownerDocument` of a template's `content` and its nodes is `document`**
  `Units: core · Size: L · Impact: Low`

  In a browser, `content.ownerDocument` is a separate inert document that its
  nodes share, and a node moved out of the content has `document` as its
  `ownerDocument`. The host has one document, so the content and its nodes read
  `document` at all times. Fix: add a second document object for them with the
  `document` redesign.

- **B-290 Parsing markup with many misnested formatting end tags is slow**
  `Units: node · Size: M · Impact: Low`

  The cost is quadratic in the number of such tags: the open-element stack of html5ever keeps
  growing while the tree depth grows with it, and each token scans it. In a release build, 16,000
  nodes of repeated misnested formatting markup take 2.5 s with html5ever alone and 2.8 s with the
  host sink. Fix: limit the open-element stack in the parser, or accept it as a markup size limit.

- **B-291 A tree several thousand levels deep overflows the stack of the renderer**
  `Units: node,gpui,host · Size: L · Impact: Medium`

  Converting the tree into an element spec, dropping and cloning that spec, building the elements
  and writing the snapshot each recurse once per level. A tree thousands of levels deep, built with
  `appendChild()` or by markup with many repairs of formatting elements (about 1 MB of markup
  reaches 100,000 levels, and Chromium nests the same markup as deep), overflows the stack of the
  main thread. Fix: walk and drop the spec iteratively in each of these places.

- **B-292 A start-tag repair past the nesting cap places the new `a` or `nobr` differently**
  `Units: node · Size: M · Impact: Low`

  When `<a>` or a nested `<nobr>` repairs formatting elements and the furthest block lies past the
  nesting cap, the parser puts the new element inside the furthest block, and Chromium puts it
  beside the parent of the block. The deepest level is the same. Fix: follow the placement of
  Chromium for these repairs in the depth bookkeeping of the parser.

- **B-293 Only the HTML members fire `blur` and `focusout` when they remove the focus**
  `Units: bridge · Size: M · Impact: Low`

  Chromium fires `blur` and `focusout` at the focused element when its removal takes it out of the
  document. `innerHTML` and `outerHTML` fire them. `removeChild()`, `replaceChild()`, the
  `textContent` setter, `remove()`, `replaceWith()`, `replaceChildren()` and the moves of
  `appendChild()` and the other insertion members drop the focus silently. Fix: one shared
  step before the tree change that every mutation native calls, then drop the line about
  `removeChild()` and `replaceChild()` from `elements.md`.

- **B-296 `performance` lacks the observer, the navigation parts and the event target**
  `Units: jsenv · Size: M · Impact: Low`

  `PerformanceObserver`, `timing`, `navigation`, `memory`, `eventCounts`, `interactionCount`, the
  resource-timing methods, `navigationId` on entries, the built-in `navigation` and
  `visibility-state` entries and the `EventTarget` base are missing, and `measure()` has no real
  value for the load-event names. Fix: add `PerformanceObserver` over the timeline. Give
  `Performance` an `EventTarget` base once the event target lives below `inca-jsenv` or the bridge
  passes a hook. The navigation parts wait for a navigation model that a window does not have.

- **B-297 Nodes have no interface of their tag, of SVG or MathML, and no constructor**
  `Units: bridge,core · Size: L · Impact: Low`

  An element of the HTML namespace is an `HTMLElement` for every tag except `input`, `textarea` and
  `form`, an unknown tag such as `foo` reads `[object HTMLElement]` (browsers read
  `[object HTMLUnknownElement]`), and no `HTMLTemplateElement` holds the `content` of a template.
  An SVG or MathML element is an `Element` whose shared members sit on a prototype with no global,
  and reads `[object Element]`. `new EventTarget()`, `new Text()`, `new Comment()` and
  `new DocumentFragment()` throw. Fix: host
  class definitions for the interfaces of the tags, for `SVGElement` and `MathMLElement` with their
  chains, and constructors that create the node in the host. The types carry the standard names
  (`HTMLButtonElement` and the others) and the interface objects do not exist yet, so
  `x instanceof HTMLButtonElement` is a compile error and a `ReferenceError`. When each interface
  exists, `install_validation_members` gives the validation members to `select`, `button`,
  `fieldset`, `output` and `object`.

- **B-298 `new Document()` throws**
  `Units: node,bridge · Size: M · Impact: Low`

  In browsers `new Document()` builds an empty document with no element. The host has one
  document. Fix: let the tree hold inert documents that are never connected, then construct one.

- **B-301 `createElement()` ignores its second argument**
  `Units: core · Size: S · Impact: Low`

  In browsers `document.createElement(name, options)` reads `options.is` to build a customized
  built-in element. The host ignores the argument.

- **B-304 `DOMTokenList` has no indexed access**
  `Units: bridge · Size: M · Impact: Low`

  `classList[0]` reads `undefined`, and `Object.keys` and `JSON.stringify` show no indexes. In
  browsers the list exposes its tokens as indexed properties. `item(i)` and iteration read the
  tokens. Fix: make the class exotic for index access, after a spike proves that prototype lookup,
  expando properties and `defineProperty` still work on an exotic class.

- **B-305 `className` of an SVG element is a string**
  `Units: core · Size: S · Impact: Low`

  `className` of an `svg` element reads and writes the `class` attribute as a string. In browsers
  it is an `SVGAnimatedString`, and an assignment throws a `TypeError` in strict mode. Fix: return
  an `SVGAnimatedString`-like object once `className` uses namespaces.

- **B-307 Shorthand style keys: longhand reads and order**
  `Units: node · Size: M · Impact: Low`

  A shorthand (`padding`, `margin`, `overflow`) is stored as written. `style.paddingTop` after
  `style.padding = "4px"` reads `""`, and a longhand wins over its shorthand whatever the order
  they were set in. A browser expands the shorthand into its longhands, in the order of the
  shorthand. Fix: expand a shorthand when it is stored and keep the longhands in the props.

- **B-308 `!important`, `getPropertyPriority` and custom properties**
  `Units: node,bridge · Size: M · Impact: Low`

  The host reads `!important` and drops it. `getPropertyPriority` returns `""` for every
  property, and `setProperty` with the priority `important` stores the value without importance.
  A custom property (`--x`) is an unknown name: `setProperty("--x", "1")` prints a warning and
  stores nothing. Fix: store the priority beside each declaration and add custom properties to
  the props together with `var()`.

- **B-309 `style` has no index access and is not iterable**
  `Units: bridge · Size: M · Impact: Low`

  `style[0]` reads `undefined`, and `Object.keys(style)` and `[...style]` show no declarations. In
  browsers the declaration block exposes its property names as indexed properties. `item(i)` and
  `length` read them. The fix is the one of B-304.

- **B-310 `getAttribute("style")` returns the serialized declarations**
  `Units: node,bridge · Size: M · Impact: Low`

  In browsers `getAttribute("style")` returns the text that was set until the next declaration
  write, and an attribute selector sees that text. The host stores the declarations in serialized
  form at once, so `setAttribute("style", "width:1px")` reads back `width: 1px;`. A browser creates
  the attribute at the first read of `style`, the host creates it at the first declaration write,
  so `a`, `style.width`, `b` lists `a, style, b` where a browser lists `a, b, style`. Fix: keep the
  text as set beside the props and derive the serialized form on the first declaration write.

- **B-311 `isEqualNode` compares the derived style text**
  `Units: node · Size: S · Impact: Low`

  `isEqualNode` compares the serialized declarations, so `width:1px` and `width: 1px;` are equal
  and `#f00` equals `rgb(255, 0, 0)`. A browser compares the text as written and answers `false`.
  Fix: compare the text as set once B-310 keeps it.

- **B-312 Attributes have no namespace**
  `Units: node,bridge,core · Size: M · Impact: Low`

  `setAttributeNS()`, `getAttributeNS()` and the other `NS` attribute methods are missing, and
  `Attr.namespaceURI` and `Attr.prefix` read `null`. `xlink:href` is one attribute with that name.
  Browsers report the namespace `xlink` and the local name `href` for it. Fix: store a namespace
  and a prefix on each attribute and add the `NS` methods.

- **B-314 `lookupNamespaceURI()`, `isDefaultNamespace()` and `lookupPrefix()` are missing**
  `Units: core · Size: S · Impact: Low`

  Nodes have `namespaceURI` and `prefix`, but not the three lookup methods of the DOM standard.
  Fix: add them to the node handles, walking the ancestors for `xmlns` attributes.

- **B-315 A Vue-rendered `<svg>` is an element of the HTML namespace**
  `Units: core · Size: S · Impact: Medium`

  The renderer ignores the `namespace` argument of Vue's `createElement`, so an `<svg>` made by a
  template reads `namespaceURI` HTML, `tagName` `SVG` and folds attribute names such as `viewBox`
  to lower case. Fix: pass the argument through once Vue's own `createApp` runs on the node layer
  (v0.0.34).

- **B-317 A root rendered with `render()` reloads through `window.location`**
  `Units: cli,core · Size: S · Impact: Low`

  A root made by a hand-built `createRenderer(...).render()` has no `reload` method, so a `<script>`
  edit makes Vue's HMR call `window.location.reload()`. `window` has no `location`: the call throws
  `cannot read property 'reload' of undefined`, Vue catches it and prints `Full reload required`,
  and the edited script does not run again. `createIncaApp` roots are not affected. Fix: give
  `window` a `location` with a `reload()` that reloads the app, or guard the call.

- **B-318 A prefixed HTML element with a void name writes its child and an end tag**
  `Units: node · Size: S · Impact: Low`

  For an element made with `createElementNS()` in the HTML namespace, with a prefix, a void local
  name (`x:br`, `x:img`, `x:input`) and a child, Chromium and WebKit write `<p><x:br></p>` with
  neither child nor end tag, and Firefox writes `<p><br></p>`. The host writes the child and the
  end tag (`<p><x:br>in</x:br></p>`).

- **B-319 Reading `tagName` and calling `insertBefore()` cost more**
  `Units: core · Size: S · Impact: Low`

  A release host reads `tagName` of 1000 elements in about 242 µs, against 84 µs before, and runs
  1000 `insertBefore()` calls that move the last element in front of the first in about 7.4 ms,
  against 7.0 ms. A member runs on the interface prototype, and each call checks its receiver in
  the brand map. Fix: shorten the check for the common receiver, then measure again.

- **B-320 An invalid inline style value hides the value of a rule**
  `Units: node · Size: M · Impact: Low`

  `set_style`, the path of an object bound to `:style`, stores a value that the reader of its key
  rejects: a negative width, `NaN`, a non-finite opacity or text such as `half`. The computed
  style puts the inline layer over the rules, so the rejected value wins and then reads as unset,
  and the value of a matching rule is lost. Browsers ignore an invalid declaration, so the rule
  applies. `setProperty()` and `setAttribute("style", ...)` reject before storing and keep the
  earlier value. Fix: skip an inline value that the reader of its key rejects when the computed
  style is built, or reject it in `set_style`.

- **B-321 A handle inside a detached subtree does not keep the subtree alive**
  `Units: core,node · Size: M · Impact: Low`

  When the script keeps a node of a detached subtree (a removed one, one built under a parent that
  was never inserted, a fragment or a copy made by `cloneNode()`) and the handle of the subtree's
  top is collected, the host frees the whole subtree at the next frame and the kept node reads as
  freed: `parentNode` is
  `null` and its members read nothing. In browsers the node keeps its subtree. The other direction
  holds: the handle of a removed node keeps the handles below it alive. Fix: let the host keep a
  detached subtree while a node in it has a live handle, and let core hold the top of such a
  subtree until the kept handle is collected. Vue does not meet it: it holds every node it creates
  and the container it mounts into.
  A removed node whose top has no handle is in the same state as one whose top handle was
  collected. A hold is a flag and not a count, so the finalizer of a collected handle can end the
  hold that a new handle of the same node relies on (`packages/core/src/element/lifecycle.mts`).
  Found by reading the code.

- **B-322 The nodes of a copied document report `document` as their owner**
  `Units: core,node,bridge · Size: M · Impact: Low`

  `ownerDocument` of a node inside `document.cloneNode(true)`, and of a node made by the copy's
  `createElement()`, reads `document`. In browsers it reads the copy. Fix: record the node document
  of each node in the host, set it in the copy and in the creation methods of a copy, and read it in
  `ownerDocument`. B-298 builds on it.

- **B-324 One run can create at most 2^32 - 3 nodes**
  `Units: node,bridge,core · Size: M · Impact: Low`

  Node ids are never reused, so once `2^32 - 3` nodes have been created over the run, every call
  that creates a node throws a `TypeError`. A removed node still counts. An app that creates 1000
  nodes a second reaches it in about 50 days. Browsers have no such limit. Fix: reuse a freed id
  once no handle, callback or table entry can name it, or widen the id to 53 bits on both sides.

- **B-326 `run_jobs` reports a stopped module without the limit**
  `Units: jsenv · Size: S · Impact: Low`

  The report reads `InternalError: interrupted` where `poll_module` reads the text with the limit.
  Fix: record the stop on the module's promise at the stop (the vault entry of the module carries
  a flag) so `take_rejections` names the limit whatever call runs first. Then the `run_jobs` test
  expects the named text.

- **B-327 A module a job stops stays pending**
  `Units: jsenv · Size: M · Impact: Low`

  `poll_module` returns `None` for ever and `eval_module` reports `WouldBlock`. The engine ends the
  async function without settling it. Fix: settle the module's promise with the stop's error when a
  job ends on an uncatchable error, in the vendored source or in a wrapper that rejects the
  module's promise after a tripped job.

- **B-328 The injected names reach every package**
  `Units: cli · Size: M · Impact: Low`

  The build binds `document` and `window` in every module, dependencies included. A dependency that
  tests `typeof window` takes its browser branch and finds a window with the event members and the
  viewport scroll members only. The injection adds no build time (170 ms before and after). Fix: an
  exclude list or an allow list per package and per name, applied in the inject plugin by the
  module's package. The list is an option of the frontend, beside its `inject`.

- **B-329 `window` and `document` are not global properties**
  `Units: cli,core · Size: M · Impact: Low`

  A browser answers `window === globalThis`. Here `window` is an object the build binds in each
  module that names it: `typeof window` is `"object"` while `globalThis.window` is `undefined`, and
  `window.window`, `self` and `window.globalThis` are absent. `document` behaves the same way:
  `typeof document` is `"object"` and `globalThis.document` is `undefined`. The types of `document`
  (a `var`) accept `globalThis.document`, and the types of `window` (a `const`) reject
  `globalThis.window`; the `document` type disagrees with the runtime. Code that never passes the
  build sees neither name. `window` is no global object, so the members of `Window`, the event
  handler attributes among them, sit on `Window.prototype` where the `[Global]` interface puts them
  on `window` itself, and `Window.prototype` links straight to `EventTarget.prototype` where the
  standard puts the named properties object `WindowProperties` between the two. Fix: define
  `window` as a global once every entry point passes the build, or give the injected object the
  self-references. Needs: B-328 (scope of the names).

- **B-330 `window` lacks the members of the browser scope**
  `Units: core · Size: M · Impact: Low`

  `window` has the event members and the viewport scroll members only. The host fires no `resize`
  or `load` event at it (`focus` and `blur` reach it by capture only). `navigator`, `performance`,
  `innerWidth`, `innerHeight` and `getComputedStyle()` are absent from it, so Vue and
  dependencies that read them take their fallback or throw a `TypeError` (`Transition` reads
  `window.getComputedStyle`). `performance` is a global and no member of `window`. `location` is
  B-317. Fix: add each member as its own entry when a host feature backs it.

- **B-333 `text_size` stops at 2048px**
  `Units: node · Size: S · Impact: Low`

  A font size above `2048px` applies as `2048px`; Chromium allows `10000px`. The limit keeps the
  glyph buffer of `zeno` small. Fix: on the Mac, at scale factor 2, measure the peak memory of
  `4096px`, `8000px` and `10000px` and raise the limit to the largest size that stays small, up to
  `10000`. The tests, the docs line and the contract in `FFI.md` take the new value.

- **B-334 An overflowing length or flex factor reads back as the host's limit**
  `Units: node,gpui · Size: M · Impact: Low`

  `width: 1e999px` and `width: 99999999px` read `33554428px`, `margin-left: -1e999px` reads
  `-33554428px`, and `flex-grow: 1e999` and `flex-grow: 1e19` read `1000000000000000000`. Chromium
  reads the specified value (`3.40282e+38px` for `1e999px`, `3.40282e+38` for `1e999`) and clamps
  only the layout. Fix: store the value unclamped (the largest number for an overflowing text) and
  move the limits to the conversion in `inca-gpui` and to the window rule. The fix removes the
  finite case (`99999999px`, `1e19`) too.

- **B-335 An overflowing opacity reads back with more digits than Chromium**
  `Units: node · Size: S · Impact: Low`

  `opacity: 1e999` reads `3.4028234663852886e+38`; a JS number above that reads as written.
  Chromium reads `3.40282e+38`. Fix: clamp a stored opacity to the largest number.

- **B-337 A window close or a quit runs no `beforeunload`, `pagehide` or `unload` listener**
  `Units: host,bridge · Size: M · Impact: Low`

  Browsers run these listeners on a page close. A real close fires none of the events `close`,
  `unload`, `pagehide` and `beforeunload`: four listeners never fired in 120 runs. A quit dispatches
  nothing by code reading, and Cmd+Q is unmeasured. So an app has no hook for work at the end. Fix:
  dispatch `pagehide` and `unload` on `window` (already the event target) before the windows clear.
  `beforeunload` is left out: a cancellable close needs gpui's `on_window_should_close`, which the
  host does not use.

- **B-338 A packaged app runs any bundle that an argument or the environment names**
  `Units: host,cli · Size: M · Impact: Low`

  The host takes a bundle path as an argument, so a packaged app runs any
  bundle that is named on its command line. `INCA_BUNDLE_PATH` is a second
  way when nothing sits beside the executable. Fix: the later `inca-app`
  binary, which ships to users, runs only its own bundle and accepts neither.
  `inca package` then copies `inca-app`.

- **B-342 A mutation method that throws with several nodes moves none of them**
  `Units: core,bridge · Size: M · Impact: Low`

  A mutation method that throws with several nodes leaves every node where it was. Chromium 153
  and WebKit 26.6 have moved the earlier nodes out of their parents by then, and a single node
  moves nothing.

  Fix: run the conversion into a fragment before the checks.

- **B-343 An `auto` scrollbar reserves no width**
  `Units: gpui · Size: M · Impact: Low`

  A browser reserves the width of an `auto` scrollbar only while the content overflows. Here the
  thumb of an `auto` scrollbar is drawn over the content on every platform.

  Fix: lay the container out a second time when the overflow appears, or reserve the width on the
  overflow of the previous frame, which needs per-container state at layout time.

- **B-345 `structuredClone` clones a view that tracks the length of a resizable buffer with a fixed length**
  `Units: jsenv · Size: M · Impact: Low`

  The view of a clone does not follow its buffer when the buffer resizes, because the engine does
  not expose whether a view tracks. Fix: add a wrapper for the tracking flag when the engine offers
  one, then build the view without a length.

- **B-347 `structuredClone` runs `Error.prepareStackTrace` while it builds the clone**
  `Units: jsenv · Size: S · Impact: Low`

  A script that sets `Error.prepareStackTrace` and then clones an `Error` runs the hook once while
  the clone is built. In Chromium 153 a hook that throws surfaces from `structuredClone(new
  Error("x"))`. WebKit has no hook. The engine swallows the exception that the hook throws while it
  builds the clone, and a host cannot surface it. The hook receives the unfinished clone as its
  first argument, so a script can keep it or freeze it, and a frozen clone makes `structuredClone`
  throw a `TypeError` instead of returning. Fix: unknown. The engine drops the hook's exception
  inside `build_backtrace`, and no binding in `rquickjs` reads that exception.

- **B-348 `structuredClone` refuses a `SharedArrayBuffer`**
  `Units: jsenv · Size: M · Impact: Low`

  Browsers on an isolated page clone it over the same memory. The engine shares memory between two
  buffer objects only through reference-counting hooks that the host does not set. Fix: set the
  hooks, then clone the buffer with the shared data and the same `maxByteLength`.

- **B-349 A signal that one of its listeners refers to is kept until it aborts**
  `Units: bridge · Size: M · Impact: Low`

  The callback table holds every listener, so a listener that refers to its signal or controller
  keeps the signal alive. A controller that never aborts stays with its listeners. In a Vue app a
  component that creates a controller in `setup()`, listens to its signal with a callback that reads
  the controller and is unmounted without an abort leaves one controller, one signal and one
  listener per mounted instance in memory. Fix: keep the listeners of a signal weakly in a table
  that the signal owns, and drop them with the signal. The same commit drops the matching line of
  `docs/reference/built-ins.md`.

- **B-351 The quota error of `getRandomValues()` is a `DOMException`, where Chromium throws a `QuotaExceededError` class**
  `Units: jsenv · Size: S · Impact: Low`

  `crypto.getRandomValues()` throws a `DOMException` named `QuotaExceededError` for an array above
  65536 bytes. Chromium 153 has a global `QuotaExceededError` class that extends `DOMException` and
  throws an instance of it, with `quota` and `requested` unset. WebKit 26.6 throws a plain
  `DOMException`, as the host does. `err instanceof QuotaExceededError` is a `ReferenceError` in the
  host. Fix: add the global class when an API needs it.

- **B-352 `structuredClone` throws a `RangeError` for a view of a buffer that grew after it was cloned**
  `Units: jsenv · Size: S · Impact: Low`

  In `const x = { a: rab, get g() { rab.resize(16); x.v = new Uint8Array(rab, 0, 16); return 1; },
  v: null }` with a resizable `rab` of 8 bytes, `structuredClone(x)` clones `a` at 8 bytes before
  the getter runs, and the view needs 16. Chromium 153 returns `null`, WebKit 26.6 throws a
  `TypeError` ("Unable to deserialize data."), and the host throws a `RangeError`. With
  `{ transfer: [rab] }` the browsers and the host return a clone whose buffer and view have 16
  bytes. Fix: grow the clone of the buffer to the end of the view before the view is built, as the
  transfer case does, or leave it, since the browsers disagree.

- **B-353 `performance.measure()` accepts a negative `duration` option**
  `Units: jsenv · Size: S · Impact: Low`

  `performance.measure('m', { start: 5, duration: -1 })` gives startTime 5 and duration -1, and
  `{ end: 5, duration: -1 }` gives startTime 6 and duration -1. Chromium 153 does the same. WebKit
  26.6 throws a `TypeError`. Fix: throw a `TypeError` for a negative duration.

- **B-354 `:scope` on a fragment matches no element**
  `Units: node · Size: M · Impact: Low`

  The scoping root of `querySelector()` and `querySelectorAll()` may be a `DocumentFragment`, so
  `fragment.querySelectorAll(":scope > .a")` matches the top-level `.a` children. The host returns
  nothing for a selector that starts with `:scope` from a fragment, because the matching context
  has no scope for it and the parent of a top-level child is no element. Fix: give the matching
  context a virtual scope for a fragment.

- **B-355 A reload of core leaves the callbacks of the first copy unreleased**
  `Units: core · Size: M · Impact: Low`

  A second copy of core in one realm, from a reload or from a failed import that evaluates core
  again, replaces `__inca_released__` and has its own callback maps. The host then releases nothing
  from the maps of the first copy, so every listener and every `onabort` handler registered through
  the first copy keeps its JS-side entry after its node or signal is gone. The `onabort` accessor
  that the first copy installed stays in place. Fix: let the new copy chain the previous release hook, or share the
  tables across copies.

- **B-356 The other event classes have no constructor type**
  `Units: core · Size: S · Impact: Low`

  `MouseEvent`, `KeyboardEvent` and the other event classes have no `new` signature in
  `globals.d.mts`, so a script cannot build one for `dispatchEvent`. Only `Event` and `CustomEvent`
  have one. Fix: declare a constructor type for each class with its init dictionary.

- **B-359 `Event.eventId` is a non-standard public member**
  `Units: core,bridge · Size: S · Impact: Low`

  `Event` declares `eventId`, which no standard defines. It is public so that the shape test of
  `globals.d.mts` finds it in the built declaration file, which strips `@internal` members. Fix:
  remove the member from the host and from the types, and the name from the shape test.

- **B-360 `dataset` is a JS proxy over host natives**
  `Units: core,bridge · Size: M–L · Impact: Low`

  `dataset` is a JS proxy over the dataset natives. Moving it to a host class needs an exotic
  object with a `defineProperty` hook, and the rquickjs exotic class has
  `define_own_property: None` (`third_party/rquickjs/core/src/runtime/exotic.rs:14`). Fix: add the
  hook in a wrapper or the vendored source, then make `dataset` a host class.

- **B-361 `tabIndex` of `video` and `audio` reads -1, Chromium reads 0**
  `Units: node · Size: S · Impact: Low`

  The host reads the default list of the HTML standard, which has neither element (WebKit reads
  -1). Fix: add `video` and `audio` to the default list in `semantics/tab_index.rs` when the
  standard lists them.

- **B-362 `tabIndex` of a MathML `a` reads 0, Chromium reads -1**
  `Units: node · Size: S · Impact: Low`

  The standard lists the MathML `a` (WebKit and Firefox read 0). Fix: remove the MathML `a` from
  the default list in `semantics/tab_index.rs` when the standard drops it.

- **B-363 A detached element resolves no element set from script, Chromium resolves it**
  `Units: node · Size: S · Impact: Low`

  The host resolves the elements set through an ARIA property such as `ariaLabelledByElements` only
  for an element that has a parent (WebKit reads `null` and `[]`). Chromium resolves them inside a
  detached subtree. Fix: resolve inside the subtree of a detached element in
  `VirtualTree::aria_elements` when the standard does.

- **B-364 `HTMLCollection.namedItem()` returns the first match in tree order**
  `Units: node,core · Size: S · Impact: Low`

  `namedItem()` returns the first element child in tree order that has the id or is in the HTML
  namespace with that `name`. Chromium and WebKit return a child whose `id` matches before an
  earlier child whose `name` matches. Example: for the children `<a name="x"></a><b id="x"></b>`,
  `namedItem("x")` gives the `a`, and Chromium and WebKit give the `b`. Fix: none while the DOM
  Standard keeps tree order, follow the standard if it changes.

- **B-365 A modifier key held at an activation becomes the baseline with no key event**
  `Units: window · Size: S · Impact: Low`

  The modifier keys an activation finds held become the baseline with no key event
  (`window_activated` in `inca-window/src/activation.rs`). The `gpui` test platform reports no held
  modifier at an activation, so only a real platform reaches this path. Fix: decide the key event
  of a held modifier at an activation once the test platform can report one.

- **B-366 The `editable` flag that the input element passes at paint reaches only a real platform**
  `Units: host · Size: S · Impact: Low`

  The input element passes its `editable` flag to the platform text input handler at paint. `gpui`
  reads it for the platform text input configuration and for character input, and the `gpui` test
  platform exposes neither. Fix: send character input through the test platform once `gpui`
  exposes the test window.

- **B-367 A button that its `keydown` listener disables hears no `keyup`, Chromium delivers it**
  `Units: node,gpui · Size: S · Impact: Low`

  After a `keydown` listener sets `disabled` on the focused button, the host sends the `keyup` to no
  listener of that button. The host delivers `keypress` and omits `keyup`. Chromium delivers both
  and clicks nothing. Fix: keep the key target of a pressed key until its release.

- **B-368 A focus request made inside a focus listener takes effect at the next frame**
  `Units: gpui,bridge · Size: M · Impact: Low`

  `focus()` or `blur()` called inside a `focus` listener moves the focus when the next frame
  begins, so the listener returns first and the first node still gets `focusin`. Chromium moves the
  focus before the listener returns and fires no `focusin` on the first node. Example: `a` focuses
  `b` in its `focus` listener, the host logs `focus:a focusin:a blur:a focusout:a focus:b focusin:b`
  and Chromium logs `focus:a blur:a focusout:a focus:b focusin:b`. Same mechanism as B-238. Fix:
  apply the request inside the call that makes it.

- **B-369 A release after a key press targets `html` until the pointer moves**
  `Units: gpui · Size: M · Impact: Low`

  The `:hover` state that gates a container's mouse-up listener is off after a key press, until
  the next pointer move. A `mouseup` at an unmoved pointer, with or without a press before, then
  reaches no container: `pointerup` and `mouseup` fire at `html` and the `click` of the press goes
  there too. UI Events targets `mouseup` at the topmost element under the pointer.
  Example: hold the mouse on a `button`, press and release Space, release the mouse. Fix: let the
  release use the hit test of the pointer position whatever the last input was.

- **B-370 `:hover` follows the node under the pointer during a capture**
  `Units: window · Size: S · Impact: Low`

  While a node holds the pointer capture, the `:hover` rule stays on the node under the pointer.
  Chromium matches `:hover` on the capture target. Fix: build the hover path from the capturing
  node in `report_hover_with`.

- **B-371 A capture outlives the release of one of two buttons**
  `Units: window · Size: S · Impact: Low`

  The host keeps the capture until the last button is released.
  Chromium ends it at the first move after the release of the other button. Fix: none while the
  standard decides, follow it if it changes.

- **B-372 `contextmenu` of a right press that sets a capture goes to the pressed node**
  `Units: window · Size: S · Impact: Low`

  The `pointerdown` listener of a node sets the capture after the host stored that node as the
  press target, so `contextmenu` fires at the pressed node. Chromium fires it at the node the
  capture names. Fix: process the pending capture before the `contextmenu` target is chosen.

- **B-373 `dblclick` of a captured release fires at the capture target**
  `Units: window · Size: S · Impact: Low`

  The release ends the capture and `dblclick` fires at the node that held it. Pointer Events 3
  sends every event after the release of a capture, except `click`, `auxclick` and `contextmenu`,
  to the hit-tested node (`specs/w3c/pointerevents/index.html:1374`, `:2669-2677`). Fix: fire
  `dblclick` at the common ancestor of the pressed and the released node.

- **B-374 A thumb drag release fires boundary events at the node under the pointer**
  `Units: window · Size: S · Impact: Low`

  The release at the end of a thumb drag fires `pointerout`, `pointerleave`, `pointerover`,
  `pointerenter` and the mouse counterparts at the node under the pointer, after `pointerup` and
  `mouseup`. Chromium fires no boundary event at the release. Fix: end the drag without firing them
  and let the next pointer move report the change.

- **B-376 A window deactivation ends the pointer capture**
  `Units: window · Size: S · Impact: Low`

  The host ends the capture with `lostpointercapture` when the window loses focus. Chromium keeps
  the capture and fires `lostpointercapture` after `mouseup` at the release. Fix: keep the capture
  across the deactivation and end it at the release.

- **B-377 A press held across a window deactivation clicks nothing at its release**
  `Units: window · Size: S · Impact: Low`

  The host forgets the press at the deactivation, so the release fires no `click`. Chromium fires
  one `click` at the release. Fix: keep the press record across the deactivation.

- **B-378 A Space held across a window deactivation clicks nothing at its release**
  `Units: window · Size: S · Impact: Low`

  The `blur` of the deactivation clears the Space press, so the `keyup` fires no `click`. Chromium
  fires one `click` at the `keyup`. Fix: keep the Space press across the `blur` of a deactivation.

- **B-379 A `class` write that shows a focusable control does not put it in the Tab order**
  `Units: document,bridge · Size: S · Impact: Medium`

  A `class` change that removes `display: none` or `visibility: hidden` from a focusable control
  queues no focus re-check. The control stays untracked, so Tab skips it and `focus()` is dropped
  until another write queues the check. A `class` change that adds either leaves a focused control
  focused. `hidden`, `inert` and `style` queue the check, and so do `style.display`,
  `style.visibility` and tree changes. Chromium makes the control focusable at once. Fix: queue
  the subtree re-check for a `class` write, for `classList` writes and for a style sheet change.

- **B-380 A Tab that reselects the node whose blur a tree change owes loses the focus**
  `Units: document · Size: S · Impact: Low`

  A `keydown` listener moves the focused node, which is the only Tab stop, past a sibling. The move
  owes a blur for that node. When Tab runs before the next focus frame, it selects the node again,
  and the frame applies the old blur and clears the focus without a `focus` event. Chromium
  focuses the node. Fix: drop the owed blur when Tab selects its node.

- **B-381 A removed node can get a `focus` event without a `blur`, depending on the dirty order**
  `Units: document · Size: S · Impact: Low`

  The dirty pass handles its nodes in hash order. When a connected node that lost its `tabindex` is
  handled before a removed node that still holds the window focus, the pass reports a focus
  transition for the removed node and then blurs it silently. Fix: release the window focus of every
  removed node before the pass reports a transition.

- **B-382 The box of `html` is the window**
  `Units: style,gpui,host · Size: M · Impact: Low`

  `getBoundingClientRect()`, `offsetTop` and `offsetHeight` of `html` give the window box,
  `clientLeft` and `clientTop` read `0`, and its border and padding stay in place while the content
  scrolls. A browser lays out `html` at its content size and moves it with the scroll. Fix: a
  viewport box of its own above `html`, once lengths take percentages (B-085) so an app can still
  fill the window.

- **B-383 No key scrolls**
  `Units: window · Size: M · Impact: Medium`

  `PageDown`, `PageUp`, `Space`, `Home`, `End` and the arrow keys scroll neither the viewport nor a
  scroll container. No key default scrolls, and Tab scrolls only through the reveal of the node it
  focuses. A browser scrolls the nearest scroll container of the focused node, or the viewport, by
  a line or a page. Fix: a key default in `inca-window` that scrolls by the step of the key after
  the listeners did not cancel.

- **B-384 The scroll natives have no caller outside the tests**
  `Units: bridge,core,host · Size: S · Impact: Low`

  No code of `packages/core` calls `scrollOf`, `scrollNode` and `scrollIntoViewNode` of
  `__inca_native__` outside its tests; the scroll members of elements and of `window` live on the
  Rust prototypes. Only the wiring tests of `inca-host` (`scroll/events.rs`, `reveal.rs`,
  `wheel.rs`), the bridge tests of `element/scroll.rs` and the fakes of `packages/core` reach them.
  Fix: delete the three natives, their `NativeBindings` members and FFI.md rows, and move each test
  to the prototype members (`scrollTop`, `scrollLeft`, `scrollTo`, `scrollIntoView`,
  `window.scrollTo`); a test that passes a null axis or a raw alignment gets the form of the member.

- **B-385 `scrollIntoView` does not read `container`**
  `Units: bridge,window · Size: S · Impact: Low`

  The `container` member of `ScrollIntoViewOptions` is not read, so `"nearest"` still scrolls every
  scroll container around the node and an unknown value does not reject. A browser stops after the
  nearest scroll container and rejects a value that is not `"all"` or `"nearest"`. Fix: read
  `container` as the enum `ScrollIntoViewContainer` and stop the reveal chain at the nearest scroll
  container.

- **B-386 SVG and MathML elements have no implicit role, and SVG elements no name from `title`**
  `Units: document · Size: M · Impact: Low`

  SVG-AAM and MathML-AAM map their elements to roles. SVG-AAM also names an SVG element from a
  child `title` and makes a child `desc` its description. The host maps neither. Fix: the implicit
  roles of SVG-AAM and MathML-AAM beside those of HTML-AAM, and the `title` name rule of SVG-AAM.

- **B-388 A landmark scope reads only the first `role` token**
  `Units: document · Size: S · Impact: Low`

  The scope that decides the role of `header`, `footer` and `aside` reads the first token of an
  ancestor's `role`. The role of the ancestor itself skips an unnamed `region` or `form` and takes
  the next token, so `role="region navigation"` without a name scopes as no landmark although the
  ancestor is a `navigation`. Fix: read the scope from the role the ancestor resolves to.

- **B-389 CJK word stops can differ from Chromium's**
  `Units: document · Size: M · Impact: Low`

  CJK word stops follow the `icu_segmenter` dictionary and can differ from the dictionary of
  Chromium on some words. 私は東京に住んでいます ends in 住 | んで | いま | す in the host, with a
  stop at 10, and in 住 | んで | い | ます in Chromium, with a stop at 9. Fix: a segmenter whose
  dictionary gives Chromium's stops, or a correction table for the words that differ.

- **B-390 `type` has no step for non-text keys and differs from Chromium during a composition**
  `Units: host,cli · Size: M · Impact: Low`

  `type` presses only the keys of text, Enter and Tab. A `key` step would press the others (arrows,
  Backspace, Escape and modifier chords such as the word-wise keys). A `text` step during a
  composition fires `compositionend` with the composed text before the text of the key, and the
  `keyup` has `isComposing` false. Chromium fires no `compositionend` and keeps `isComposing` true.
  A `\n` during a composition fires no `beforeinput`, where Chromium fires `insertLineBreak`. Fix:
  the `key` step, and a composition that stays open after the text.

- **B-391 `selectionchange` is not fired on a focus onto selected text and on a read-only undo**
  `Units: document · Size: S · Impact: Low`

  Tab onto an input whose whole text is already selected fires no `selectionchange`, and Chromium
  fires one. An undo or a redo whose step sits on a `readonly` or disabled input moves the step
  and changes no selection, so no `selectionchange` fires, and Chromium fires one at both inputs.
  Fix: queue the event for the focus onto selected text and for the history step of a read-only
  input.

- **B-392 No `selected` member exists**
  `Units: bridge,core · Size: M · Impact: Low`

  No `selected` member exists, so a Vue binding of `selected` writes the attribute and also changes
  `:default`. Fix: the member, with the binding of `selected` set as a property.

- **B-393 A `textarea` always wraps its text and has no resize grip**
  `Units: gpui,style · Size: M · Impact: Low`

  A `textarea` wraps its text at the width of its box whatever `wrap` says, so `wrap="off"` keeps
  the wrapping, and no `resize` property exists, so the box has no grip. Fix: shape without a wrap
  width and add a horizontal scroll range for `wrap="off"`, and a `resize` property, `both` by
  default on a `textarea`, with a grip that writes the content-box `width` and `height` inline.

- **B-394 A tab in a `textarea` advances to a stop of 4 spaces on Linux**
  `Units: gpui · Size: M · Impact: Low`

  A tab in a `textarea` advances to the next stop of 4 spaces on Linux and to the stops that
  CoreText places on macOS, where `tab-size` gives 8 spaces. Fix: add a `tab-size` property, 8 by
  default, and pass it through the text system of `gpui` as the tab width that `gpui_wgpu` gives
  `ShapeLine::new` in place of the fixed 4, and as the tab stops of the `CTLine` on macOS.

- **B-395 The width a `textarea` takes from `cols` steps by the advance of `0`**
  `Units: gpui · Size: S · Impact: Low`

  The width a `textarea` takes from `cols` steps by the advance of `0`, so a font whose average
  character width differs from it gets another width. `gpui` reads no average width from the font.
  Fix: expose the average character width of the primary font from the text system and step by it.

- **B-396 PageUp and PageDown in a `textarea` scroll the caret's row to the top edge**
  `Units: gpui · Size: S · Impact: Low`

  PageUp and PageDown in a `textarea` scroll the caret's row to the top edge, where a browser
  leaves it 2 px below. Fix: find the source of the 2 px and leave the row there.

- **B-397 Typing in a `textarea` scrolls only the `textarea` to the caret**
  `Units: gpui,window · Size: M · Impact: Low`

  Typing in a `textarea` scrolls only the `textarea`, never its ancestors, to the caret. Fix: queue
  the caret box as a reveal for the ancestors after the frame.

- **B-398 A composition change in a `textarea` fires one `input`**
  `Units: window · Size: S · Impact: Low`

  A composition change in a `textarea` fires one `input`, also when its text holds a line break.
  Fix: fire `insertCompositionText` per hard line of the change, with `data` `null` for each line
  break.

- **B-399 `input` and `textarea` have no `form` or `labels`**
  `Units: bridge,core · Size: M · Impact: Low`

  `HTMLInputElement` and `HTMLTextAreaElement` have no `form` or `labels`. `form` returns the
  `HTMLFormElement` of the form owner. Fix: add the two members to both.

- **B-400 `HTMLInputElement` reflects few of its content attributes**
  `Units: document,bridge,core · Size: M · Impact: Low`

  `name`, `disabled`, `readOnly`, `required`, `placeholder`, `maxLength` and the other content
  attributes of an `input` set an own property of the handle and leave the attribute as it was.
  Fix: an `INPUT_REFLECTIONS` table over the `ReflectKind`s, with the kinds the `input` adds:
  `ReflectURL` for `src`, the `formAction`, `height` and `width` setters and the `size` rule.

- **B-401 `Blob` has no `stream()` and `textStream()`, and there is no `File`**
  `Units: jsenv · Size: L · Impact: Low`

  The host has no `ReadableStream` and `TextDecoderStream`, and no `File` or `FileReader`. Fix: add
  them with the streams, then `File` as a `Blob` with a `name` and a `lastModified`.

- **B-402 The bytes of a `Blob` are not counted by the memory limit**
  `Units: jsenv · Size: M · Impact: Low`

  The bytes sit in Rust memory, and `Limits::memory` bounds only the `QuickJS` heap, so a script can
  hold more than the limit in `Blob`s and object URLs. Fix: count the bytes against the limit when a
  `Blob` is made, or keep them in a `QuickJS` buffer.

- **B-403 Outline styles other than `none`, `auto`, `solid` and `dashed` are not drawn, and dashes differ**
  `Units: style,gpui · Size: S · Impact: Low`

  `outline-style` takes `none`, `auto`, `solid` and `dashed` only. `dotted`, `double`, `groove`,
  `ridge`, `inset` and `outset` warn, and `outline-width` takes no keyword. A `dashed` outline
  draws dashes 2 widths long with gaps of 1 width, where Chromium draws 3 widths and near 2. Fix:
  draw the outline dashes as quads of their own.

- **B-404 The `auto` focus ring of a `button` and an `input` sits further out than in Chromium**
  `Units: gpui · Size: S · Impact: Low`

  The `auto` focus ring of a `button` and an `input` sits 1px further out than Chromium's, which
  draws it 1px inside the border box for those controls, and its dark band has corners of radius
  3.5 where Chromium draws a zero-radius `button` or `input` with square ones. Fix: draw the
  `auto` ring of a `button` and an `input` 1px further in, with the corner radius of the border
  box.

- **B-406 A `pattern` that backtracks without end stalls the validity of a control**
  `Units: node · Size: L · Impact: Low`

  The `pattern` of an `input` runs on `regress`, which has no step limit, and its second engine
  is as slow. `pattern="(a+)+"` on 24 `a` and a `!` takes about 8 seconds, and `:valid`,
  `:invalid` and `:user-invalid` wait for it. Chromium answers the same value in milliseconds.
  Fix: run a pattern without a back reference or a look-around on a linear engine, or run
  `regress` from a copy that counts steps and gives up.

- **B-407 The step of a number or date input is judged in `f64`, so a small offset from a large value passes**
  `Units: node · Size: M · Impact: Low`

  `step_mismatch` allows an error of one `f64` epsilon of the operands, so
  `1000000000000000.125` on a Number input with the default step counts as on the grid. Chromium
  judges the step with decimal arithmetic and reports a mismatch. Fix: judge the step on the
  decimal text of the value, the base and the step.

- **B-408 Home, End and the vertical moves of a textarea read the rows of the last drawn frame**
  `Units: gpui,window · Size: M · Impact: Low`

  The window reads the rows of the last drawn frame for `Home`, `End`, `ArrowUp`, `ArrowDown` and
  the page moves. A `keydown` listener that changes the value in the same frame leaves them stale.
  When a `Home` keydown listener sets `abc\ndef` to `ab\ncdef` and puts the caret at byte 4, the
  `Home` goes to byte 4, the start of the old second row, and not to byte 3. Fix: lay the rows out
  again for the current value through a function of `inca-gpui` that is given the window, and
  have the window call it for these keys.

- **B-409 A `textarea` of right-to-left text that wraps onto three rows or more cuts its rows at the wrong bytes**
  `Units: gpui · Size: M · Impact: Low`

  `gpui` lists the wrap boundaries of a line in glyph-stream order, which runs against the byte
  order in right-to-left text. `rows_of` takes each boundary as the start of the next row, so a
  stream of bytes 7 to 0 wrapped at bytes 4 and 1 draws bytes 5..8, 2..5 and 0..2 while the host
  records rows from the wrong offsets. A guard keeps the slices valid but the caret, the selection
  and the vertical motion land on the wrong row. Fix: map each wrap and each caret stop of a
  right-to-left run to its own byte range, as the segments of the glyph stream give them.

- **B-419 The full-reload mode deletes the chunks the running app still needs when the reload fails**
  `Units: cli,host · Size: S · Impact: Low · Status: needs repro`

  With `dev.hmr: false`, `inca dev` removes the old chunks of the bundle before it reloads the app.
  When the new bundle throws, the host keeps the old app on screen, and a lazy `import()` of that
  app fails because its chunk is gone (`packages/cli/src/dev.mts`). Found by reading the code. Fix:
  remove the old chunks after the new app has loaded.

- **B-420 The Menu key gives a `keyCode` of 0**
  `Units: document · Size: S · Impact: Low`

  `keydown` and `keyup` of the `ContextMenu` key give `keyCode` and `which` 0. Chromium gives 93.
  The table of `key_code` has no row for the key (`crates/inca-document/src/event/key_code.rs`).
  Fix: add the row.

- **B-421 `autocomplete` of a `textarea` keeps the case of the field name**
  `Units: document · Size: S · Impact: Low`

  `autocomplete="EMAIL"` reads `"EMAIL"` and `"username WEBAUTHN"` stays as written. Chromium
  lowercases both (`crates/inca-document/src/autofill.rs`). Fix: lowercase the field name and the
  `webauthn` token.

- **B-422 `outline: 3px` reads back as `none`**
  `Units: style · Size: S · Impact: Low`

  The text form of `outline` leaves out a width equal to the default of 3 px and then has nothing
  left, so `style.outline` and the `style` attribute read `none`. Chromium reads `3px`
  (`crates/inca-style/src/spec/outline.rs`). Drawing is not affected. Fix: keep a width that was
  written.

- **B-423 A size of `" auto "` with spaces is dropped while `" 10px "` applies**
  `Units: style · Size: S · Impact: Low · Status: needs repro`

  A length trims spaces before it is read, but `auto` is compared before the trim
  (`crates/inca-style/src/spec/number.rs`). Found by reading the code. Fix: trim before the
  comparison, as for a length and a color.

- **B-424 A thrown value whose `message` getter throws leaves an exception pending in the engine**
  `Units: jsenv · Size: S · Impact: Low`

  `EngineError::capture` reads `name`, `message` and `stack` of a thrown value and drops the error
  of a getter that throws without clearing it, so the next `catch` of the context returns that
  stale error (`crates/inca-jsenv/src/engine/runtime.rs`). Fix: read the properties through
  `inspect::settled`, which clears what it catches.

- **B-426 The window applies a blank `name` or `identifier` that `--print-config` refuses**
  `Units: host · Size: S · Impact: Low`

  `--print-config` refuses an `inca.json` whose `name` or `identifier` is blank, but the window
  takes the blank value as its title, its menu name and its app id. Only a file edited by hand
  reaches it, since the CLI writes the file. Fix: let the window read the file through the same
  check.

- **B-427 `inca dev` can report the exit of the host before the last lines of its output**
  `Units: cli · Size: S · Impact: Low · Status: needs repro`

  The development client acts on the `exit` event of the host process, which can come before the
  last lines of standard output are read, so those lines arrive after the report or not at all
  (`packages/cli/src/dev-client/client.mts`). Found by reading the code. Fix: act on `close`.

- **B-428 The host panics on an argument that is not UTF-8, and `--dev --print-config` runs a bundle**
  `Units: host · Size: S · Impact: Low`

  `env::args()` panics on an argument that is not valid UTF-8. A bundle beside the executable in a
  directory whose name is not UTF-8 is found and then fails with a "No such file" error.
  `inca-host --dev --print-config` runs a bundle named `--print-config`
  (`crates/inca-host/src/main.rs`). Fix: read the arguments with `args_os` and parse the flags in
  any order.

- **B-429 A panic is not logged once the lock of the run log is poisoned**
  `Units: host · Size: S · Impact: Low`

  `record_panic` gives up when the lock of the run log is poisoned, so the panic after the one that
  poisoned it goes unlogged (`crates/inca-host/src/run_log/writer.rs`). Only the debug host keeps a
  run log. Fix: take the guard out of the poisoned lock.

- **B-430 `requestAnimationFrame` throws "timer ids are exhausted"**
  `Units: jsenv · Size: S · Impact: Low`

  When the frame handles run out, `requestAnimationFrame` throws an error that names timer ids
  (`crates/inca-jsenv/src/frames.rs`). Fix: name the frame handles in the message.

- **B-431 Three `URL` cases differ from Chromium**
  `Units: jsenv · Size: S · Impact: Low`

  Setting `protocol` to `"file"` on `http://h/p` changes nothing, where Chromium gives `file://h/p`;
  the `url` crate refuses the switch whenever the URL has a host. The query of a non-special URL
  keeps `'` as it is, where Chromium writes `%27` (`foo://h/?'`). `new URL("blob:ftp://a/x").origin`
  is `"null"`, where Chromium gives `ftp://a`. Fix: an upstream fix in the crate, or handling in
  `URL` for the three cases.

- **B-432 `layerX`, `layerY` and the `wheelDelta` members are missing, and a `DOMException` has a `stack`**
  `Units: bridge,jsenv · Size: S · Impact: Low`

  `MouseEvent` has no `layerX` and `layerY`, and `WheelEvent` has no `wheelDelta`, `wheelDeltaX`
  and `wheelDeltaY`. Chromium has all five; no standard defines them. A `DOMException` carries a
  `stack` string, where Chromium has none. Fix: add the five members, and leave `stack` off a
  `DOMException`.

- **B-437 `new URLSearchParams(sequence)` checks each pair while it iterates and closes the iterator**
  `Units: jsenv · Size: S · Impact: Low`

  A pair of the wrong length throws during the iteration and calls the iterator's `return()`, and
  a generator that throws after a short pair reports the length error. Chromium converts the whole
  sequence first, closes nothing and reports the generator's own error
  (`crates/inca-jsenv/src/url/params_init.rs`, `class/iterate.rs`). Fix: collect every pair without
  closing, then check the lengths; the `close` parameter of the iteration then has no user.

- **B-438 A `TypeError` from an iteration carries the wording of rquickjs**
  `Units: jsenv · Size: S · Impact: Low`

  `new Blob({ [Symbol.iterator]() { return 1; } })` throws `Error converting from js 'int' into type
  'object'`, which breaks the form of the host's messages (`crates/inca-jsenv/src/class/iterate.rs`,
  `vault.rs`). Fix: read the iterator and its `next` as values and throw a message of the house
  form.

- **B-439 `Object.prototype.toString.call(console)` gives `[object Object]`**
  `Units: jsenv · Size: S · Impact: Low`

  A namespace gets no `Symbol.toStringTag`, and Chromium gives `[object console]`
  (`crates/inca-jsenv/src/class/define.rs`). Fix: define the tag in `define_namespace`.

- **B-440 A constructed `InputEvent` keeps an unknown `inputType`**
  `Units: bridge · Size: S · Impact: Low`

  `new InputEvent("i", { inputType: 5 }).inputType` reads `"5"`, where Chromium reads `""`
  (`crates/inca-bridge/src/event/construct_init.rs`). Fix: read a value outside the host's input
  types as `""`.

- **B-441 Two entry-monitor tests of `inca dev` pass without a monitor**
  `Units: cli · Size: S · Impact: Low`

  `allClosed()` of the test watches is true for an empty list, and two tests of the entry monitor
  assert only that, so they pass with the monitor removed
  (`packages/cli/tests/support/watches.mts`). Fix: let `allClosed()` require a watch.

- **B-442 The e2e tests run the host binary under `target/` whatever `CARGO_TARGET_DIR` says**
  `Units: ci · Size: S · Impact: Low`

  The tests look for the host under `<repo>/target` only and take `debug` over `release` whichever
  is newer, so with `CARGO_TARGET_DIR` set a local run tests a binary of other code, or one without
  `automation` (`tests/support/hostBin.mts`). `tests/tests/js_core_integration.rs` reads a built
  `rendererCore.js` the same way, so a stale build passes or fails on old code. CI builds first.
  Fix: read the target directory from `CARGO_TARGET_DIR` or `cargo metadata`, and build or check
  the age of the core bundle.

- **B-443 The CI path filters miss files that change what the checks check**
  `Units: ci · Size: S · Impact: Low · Status: needs repro`

  The `rust` filter leaves out `clippy.toml` and `.cargo/config.toml`, so a change to only those
  runs no clippy and no build. The `lock` filter leaves out `npm/*/package.json`, whose `license`
  the notice check reads, so a license edit there is checked only in CD
  (`.github/workflows/ci.yml`). Found by reading the code. Fix: add the three paths.

- **B-444 `make check-licenses` rewrites the tracked `package.json` files**
  `Units: ci · Size: S · Impact: Low`

  `pnpm pack` runs `prepack`, which rewrites `package.json` in place, so a local run removes the
  `scripts` of six packages until they are restored (`Makefile`). CD throws its checkout away. Fix:
  pack from a copy, or restore the files after the pack.

- **B-445 The config contract test does not require a new `dev` member**
  `Units: cli,host · Size: S · Impact: Low · Status: needs repro`

  `tests/emit-config.mts` types its config as `Required<RuntimeConfig>`, which reaches one level
  only, and `dev` is a `Pick` with an optional member, so a member added to it type-checks without a
  value and the contract test passes without it. Found by reading the code. Fix: type `dev` as a
  required copy of its own type, as `window` is.

- **B-446 A failed `reload` in one test fails every later test of the file**
  `Units: cli · Size: S · Impact: Low · Status: needs repro`

  The failures of `reload` calls are module state that `settleReloads` never clears, so the second
  caller in `tests/tests/hmr-quickjs-state.test.mts` reports the first one's error
  (`tests/support/reloads.mts`). Found by reading the code. Fix: clear the list in `settleReloads`.

- **B-448 The Rust state of a realm is kept in three different ways**
  `Units: jsenv,bridge · Size: M · Impact: Low`

  A realm keeps its Rust state as context userdata, as a native class stored in the vault, and as
  an `Rc` captured by the closures of the natives. Each new piece of state picks one of the three,
  and a reader has to know which. Moving everything to one place touches `inca-host`, which reads
  the timers and the frames of the bindings, and would change the scope of the blob URL store from
  one realm to the whole runtime. Fix: choose one home for per-realm state and move the others in
  steps, keeping the blob URL store per realm.

- **B-449 Reading the state of a text control copies it**
  `Units: window · Size: S–M · Impact: Low`

  `text_control_state` in `inca-window` clones the whole state of a text control, value and
  history included, at each of its 19 call sites, so a key in a large `textarea` copies its text
  several times. Several callers keep the state across a listener call, so a borrow cannot replace
  every copy. Fix: read the state by borrow where no listener runs in between, and copy only the
  fields a caller keeps.

- **B-450 The cache of parsed event prop names never shrinks**
  `Units: core · Size: S · Impact: Low`

  `patchProp` keeps each event prop name it parsed in a module-level map for the life of the app.
  The names of a template are few, but `v-on="obj"` with keys made at run time adds a new entry for
  each new key. Fix: cap the map, or parse a key that is not cached without storing it.

- **B-452 `aria-relevant` has no effect**
  `Units: document,gpui · Size: M · Impact: Low`

  `aria-relevant` has no effect: AccessKit has no field for it, so every live region behaves as the
  default `additions text`: added nodes and changed text are announced, and `removals` and `all`
  change nothing. On macOS a removal inside an atomic region announces the remaining text. Fix: add
  the field upstream, then carry it in the accessibility tree.

- **B-453 The accessibility tree is rebuilt whole after each change**
  `Units: document · Size: M · Impact: Low`

  One attribute write or one hover rebuilds the name of every node. Fix: rebuild only the subtrees
  a change reaches.

- **B-454 A collapsed flex item keeps its space**
  `Units: gpui · Size: M · Impact: Low`

  `visibility: collapse` hides an element like `hidden`. The flexbox strut of a collapsed flex item
  (zero main size, line cross size kept) is not drawn, because taffy 0.15.0 leaves step 10 of the
  flex algorithm unimplemented and gpui's `Visibility` has no collapse. Fix: wait for taffy and
  gpui, then give a collapsed flex item the strut.

- **B-455 `reportValidity()` and a blocked submission draw no message bubble**
  `Units: gpui,window · Size: M · Impact: Low`

  `reportValidity()` and a form submission blocked by an invalid control focus the control and show
  no message at it. Fix: draw the `validationMessage` in a bubble at the control, which needs a
  popup layer.

- **B-456 `validationMessage` is not localized**
  `Units: node · Size: S · Impact: Low`

  `validationMessage` is English whatever the language of the platform. Fix: take the strings from
  a locale table chosen by the platform language.

- **B-459 A required control that fails reads invalid to assistive technology after the user leaves it**
  `Units: document · Size: S · Impact: Low`

  The invalid state of a control follows HTML-AAM, so an empty `required` field reads invalid once
  the user has interacted with it. Chromium keeps it not invalid after the interaction and after
  `reportValidity()`. Fix: after user validity, read the native invalid state as true only when the
  control suffers from a constraint other than a missing value.

- **B-460 A native number or range input does not step**
  `Units: node,document,window · Size: M · Impact: Low`

  ArrowUp and ArrowDown in an `input type=number` or `type=range` move the caret, and assistive
  technology is offered no `Increment` or `Decrement` on it, so neither the keyboard nor a screen
  reader can step its value; only a text edit changes it. Fix: the step-up and step-down of HTML in
  `inca-node`, on the step grid of the constraint validation of `inca-node`, run as the key default
  of ArrowUp and ArrowDown with `input` and `change`, and `Increment` and `Decrement` offered on
  such an input.

- **B-461 A hidden `label` names its control**
  `Units: document · Size: S · Impact: Low`

  A control whose `label` is left out of the accessibility tree (`hidden`, `display: none` or
  `visibility: hidden`) takes the text of the `label` as its name. HTML-AAM says that a hidden
  `label` gives no name, and Chromium gives `""`. Fix: skip a hidden `label` when the name is
  computed.

- **B-462 Assistive technology on Linux reads a disabled button as enabled**
  `Units: gpui · Size: S · Impact: Medium`

  A disabled button, like every disabled element whose role has no read-only state, reads as
  `Enabled` and `Sensitive` over AT-SPI, so a screen reader does not announce it as disabled. It
  offers no click action. `accesskit_atspi_common` sets the two states on every node that supports
  no read-only state. Fix: an upstream change there that leaves `Enabled` and `Sensitive` off a
  disabled node.

- **B-463 An item of a scrolled list was not found over AT-SPI**
  `Units: gpui · Size: M · Impact: Medium`

  In one run of the AT-SPI test, Item 10 of an `overflow: auto` list was not found over AT-SPI. The
  cause is unknown. The clip filter of AccessKit is ruled out, because nothing sets
  `ClipsChildren`. Next step: compare `Window::debug_a11y_tree_json()` with the AT-SPI walk in the
  same frame.

- **B-464 Most ARIA properties of composite widgets and tables are not carried**
  `Units: document,gpui · Size: M · Impact: Medium`

  These reach no assistive technology, so a virtual list announces no position:

  - `aria-controls`, `aria-details`, `aria-errormessage`, `aria-flowto`
  - `aria-posinset`, `aria-setsize`, `aria-sort`
  - `aria-colcount`, `aria-colindex`, `aria-colindextext`, `aria-colspan`
  - `aria-rowcount`, `aria-rowindex`, `aria-rowindextext`, `aria-rowspan`
  - `aria-autocomplete`, `aria-keyshortcuts`, `aria-multiline`, `aria-roledescription`
  - `aria-braillelabel`, `aria-brailleroledescription`
  - `aria-dropeffect`, `aria-grabbed`

  Fix: carry each one that AccessKit has a field or a role for in the accessibility tree, and write
  it on the platform node.

- **B-465 A role that HTML does not allow drops the native state**
  `Units: document · Size: M · Impact: Low`

  A native state or hint, such as `checked` or `placeholder`, is left out when the `role` attribute
  gives the element a role that does not support it. ARIA in HTML lists the roles each element may
  take, and Incarnative.js does not hold that list, so a role that is not allowed also drops the
  state. Fix: keep the list in `inca-document` and ignore the `role` it does not allow.

- **B-466 Linux does not honor `aria-atomic` and `aria-busy`**
  `Units: gpui · Size: M · Impact: Medium`

  A change in an atomic region announces only the changed text, and a busy region is still
  announced, since `accesskit_atspi_common` reads neither. Fix: read both upstream, or shape what
  the accessibility tree announces for AT-SPI as it does for macOS.

- **B-467 A `summary` does not open or close its `details`**
  `Units: document,bridge,style · Size: M · Impact: Low`

  A click on a `summary` stops the search for an activation target and does nothing, and a
  `details` draws its contents whatever `open` says and fires no `toggle`. Fix: the activation
  behavior of `summary`, the details notification task steps and the UA style of a closed
  `details`.

- **B-468 A command, a popover target and a picker do nothing on activation**
  `Units: document,bridge,window,gpui,style · Size: L · Impact: Low`

  A `button` with `command` or `commandfor` runs no command, a `button` or an `input` of type
  `button` with `popovertarget` shows no popover, and an `input` of type `file` or `color` opens no
  picker. The click fires and nothing follows. Fix: the command steps of `button`, the popover
  target attribute activation behavior with the top layer, and a file and a color picker.

- **B-469 `validationMessage` and validity differ from Chromium in some cases**
  `Units: node · Size: S · Impact: Low`

  Five cases read another text or validity than Chromium. A number limit is named by its attribute
  text, `5.50`, where Chromium writes the number, `5.5` or `1e+3`. A date, month, week or
  datetime-local range with `min` above `max` and both bounds violated reads
  `Minimum value (…) must be less than the maximum value (…).`, where Chromium reads
  `Minimum date (…) must come before Maximum date (…).`. With `min` above `max` and one bound
  violated, the host reads the underflow or overflow text, where Chromium reads the reversed-range
  text. An email with a misplaced `.` or a symbol such as `(` or `_` reads `Please enter an email
  address.`, where Chromium names the `.` or the symbol. `type=date min=1970-01-01 step=1.00001`
  with `2026-01-02` is a step mismatch, where Chromium reads it valid. Fix: give each case the text
  and the validity that Chromium reads.

- **B-470 A `solid` or `dashed` outline around a small corner radius adds the whole offset and width to it**
  `Units: gpui · Size: S · Impact: Low`

  A radius above 0 adds the whole offset and width to the corner of the outline
  (`crates/inca-gpui/src/element/outline.rs`). CSS Backgrounds 3 adds less of them to a radius
  smaller than the two together (outset-adjusted border radius).
  Fix: compute that radius for the band.

- **B-471 `accent-color: auto` is a fixed blue, not the platform's accent**
  `Units: gpui · Size: M · Impact: Low`

  A checkbox and a radio button with `accent-color: auto` draw one blue on every platform, since
  `gpui` exposes no accent color. Fix: an upstream change that reads the platform's accent color,
  and draw with it.
