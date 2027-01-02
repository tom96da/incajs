<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Changelog

Follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed

- a thrown error in the file watcher of `inca dev` is printed instead of crashing the CLI ([38d7b57d](https://github.com/tom96da/incajs/commit/38d7b57d))

## [0.0.41] - 2027-01-01

### Added

- a range `input` draws a slider, which the pointer drags and presses move ([8335aeaf](https://github.com/tom96da/incajs/commit/8335aeaf))
- `accent-color` colors a range, and `appearance: none` drops its track ([8335aeaf](https://github.com/tom96da/incajs/commit/8335aeaf))
- `stepUp()` and `stepDown()` step a number, range, date or time `input` ([0639d482](https://github.com/tom96da/incajs/commit/0639d482))
- the keys and assistive technology step a number or range `input` ([0639d482](https://github.com/tom96da/incajs/commit/0639d482))
- a `select` is operated from the keys, and typing searches its options ([aa2c661b](https://github.com/tom96da/incajs/commit/aa2c661b))
- `select`, `option` and `optgroup` have their DOM members, and `v-model` binds a `select` ([aa2c661b](https://github.com/tom96da/incajs/commit/aa2c661b))
- assistive technology reads and chooses the options of a `select` ([aa2c661b](https://github.com/tom96da/incajs/commit/aa2c661b))
- a `select` opens a popup to choose an option ([f33700df](https://github.com/tom96da/incajs/commit/f33700df))
- `:open` matches an open `details` or `dialog` and a `select` whose popup is open ([f33700df](https://github.com/tom96da/incajs/commit/f33700df))

### Changed

- a date, month, week or local date and time past 275760-09-13 is no value ([0639d482](https://github.com/tom96da/incajs/commit/0639d482))

### Fixed

- a checkbox or radio button smaller than its control scrolls nothing ([76fdd2a0](https://github.com/tom96da/incajs/commit/76fdd2a0))
- a small offset from a large value, such as `1000000000000000.125`, is a step mismatch ([0639d482](https://github.com/tom96da/incajs/commit/0639d482))
- a range value sits on its step without float error ([0639d482](https://github.com/tom96da/incajs/commit/0639d482))
- a control that a class, style sheet or state change shows takes Tab and `focus()` at once ([4e93e7d2](https://github.com/tom96da/incajs/commit/4e93e7d2))
- a padded scroll container whose content fits and that holds a hidden child does not scroll ([37ab9b2c](https://github.com/tom96da/incajs/commit/37ab9b2c))
- an element with `display: none` draws no outline ([37ab9b2c](https://github.com/tom96da/incajs/commit/37ab9b2c))
- a scroll container hidden by `display: none` reads as unscrolled and keeps its offset until shown ([37ab9b2c](https://github.com/tom96da/incajs/commit/37ab9b2c))
- the failure of a module the app imports shows before the window opens ([257c778b](https://github.com/tom96da/incajs/commit/257c778b))

## [0.0.40] - 2026-12-25

### Added

- an `input` has `defaultValue`, and a checkbox or radio reads `on` without a `value` attribute ([df620501](https://github.com/tom96da/incajs/commit/df620501))
- a checkbox and a radio button look like controls without a style ([f29c85fd](https://github.com/tom96da/incajs/commit/f29c85fd))
- `appearance` and `accent-color` are available as styles ([4f68c10f](https://github.com/tom96da/incajs/commit/4f68c10f))
- checkboxes, radios, `label` and forms work, with `requestSubmit()` ([066c2f2d](https://github.com/tom96da/incajs/commit/066c2f2d))
- an `input` element has `checked` and the other members of a checkbox or radio button ([066c2f2d](https://github.com/tom96da/incajs/commit/066c2f2d))
- arrow keys move through a radio button group, which has one Tab stop ([15c87700](https://github.com/tom96da/incajs/commit/15c87700))
- `v-model` works on a checkbox and a radio button ([15c87700](https://github.com/tom96da/incajs/commit/15c87700))
- the automation snapshot has `checked` ([15c87700](https://github.com/tom96da/incajs/commit/15c87700))

### Changed

- style warnings start with what is ignored and name the place after it ([47d60ca3](https://github.com/tom96da/incajs/commit/47d60ca3))
- an error message's second sentence says what to do ([47d60ca3](https://github.com/tom96da/incajs/commit/47d60ca3))
- only a text `input` takes typing ([15c87700](https://github.com/tom96da/incajs/commit/15c87700))
- the `input` event is typed as `Event` ([15c87700](https://github.com/tom96da/incajs/commit/15c87700))

### Fixed

- a radio button group has at most one `:checked` member ([72d2955e](https://github.com/tom96da/incajs/commit/72d2955e))
- an `input` takes its initial value from its `value` attribute ([b4a8bc5e](https://github.com/tom96da/incajs/commit/b4a8bc5e))
- a `textarea` keeps the selection direction when its text changes ([aa9faec7](https://github.com/tom96da/incajs/commit/aa9faec7))
- `v-html` and `v-text` set the content of an element ([8dcd9ff3](https://github.com/tom96da/incajs/commit/8dcd9ff3))
- a `:defaultValue` binding sets the default value of an `input` and a `textarea` ([8dcd9ff3](https://github.com/tom96da/incajs/commit/8dcd9ff3))
- a square outline around a square box has square corners ([29235942](https://github.com/tom96da/incajs/commit/29235942))
- a style sheet and a `style` attribute take a property name only with hyphens ([100e587b](https://github.com/tom96da/incajs/commit/100e587b))

## [0.0.39] - 2026-12-20

### Added

- `visibility` leaves an element out of painting, focus and the accessibility tree ([e7c9b4eb](https://github.com/tom96da/incajs/commit/e7c9b4eb))
- `input` and `textarea` tell whether their value is valid and why not ([e2876086](https://github.com/tom96da/incajs/commit/e2876086))
- `checkValidity()` and `reportValidity()` fire `invalid` at a control that fails a check ([e2876086](https://github.com/tom96da/incajs/commit/e2876086))
- `setCustomValidity()` makes a control invalid with a message of the script ([e2876086](https://github.com/tom96da/incajs/commit/e2876086))
- assistive technology on macOS and Linux reads and operates the elements of an app ([d1986233](https://github.com/tom96da/incajs/commit/d1986233))

### Changed

- the error of a class that cannot be constructed names the class and where to get an instance ([b548df44](https://github.com/tom96da/incajs/commit/b548df44))
- an error of an event, a constructor, `scrollIntoView` or an insertion says what to do ([140f9840](https://github.com/tom96da/incajs/commit/140f9840))
- an exhausted node id throws a `RangeError` that says to restart the app ([55f6bbe3](https://github.com/tom96da/incajs/commit/55f6bbe3))
- a removed node keeps its listeners while the script holds it and frees them when it lets go ([0e968009](https://github.com/tom96da/incajs/commit/0e968009))
- `addEventListener()` and handler properties work on a removed node that the script holds ([0e968009](https://github.com/tom96da/incajs/commit/0e968009))
- `type="password"` is drawn as bullets, and copy and cut leave its value alone ([d1986233](https://github.com/tom96da/incajs/commit/d1986233))

### Fixed

- a control in a disabled `fieldset` matches `:disabled` and takes no edit, Space or click ([e7c9b4eb](https://github.com/tom96da/incajs/commit/e7c9b4eb))
- a control in the first `legend` of a disabled `fieldset` stays enabled ([e7c9b4eb](https://github.com/tom96da/incajs/commit/e7c9b4eb))
- `compositionupdate` and `compositionend` are not cancelable ([fdba8e9e](https://github.com/tom96da/incajs/commit/fdba8e9e))

## [0.0.38] - 2026-12-11

### Changed

- a frame in which nothing changed skips the style pass, and pages with many rules restyle faster ([b75f4754](https://github.com/tom96da/incajs/commit/b75f4754))
- a script that changes nothing drawn no longer makes the window redraw ([3c0ccf3d](https://github.com/tom96da/incajs/commit/3c0ccf3d))
- `select`, `iframe` and the first `summary` of a `details` take focus, and a hidden `input` does not ([8422b395](https://github.com/tom96da/incajs/commit/8422b395))

### Fixed

- `console` prints a large or tiny number in exponent form, such as `1e+21`, and keeps the sign of `-0` ([beaff8f7](https://github.com/tom96da/incajs/commit/beaff8f7))

## [0.0.37] - 2026-12-11

### Added

- typing and pasting into an `input` stop at its `maxlength` ([71c86137](https://github.com/tom96da/incajs/commit/71c86137))
- an `input` moves and deletes by word, and undoes and redoes its edits ([670eaf17](https://github.com/tom96da/incajs/commit/670eaf17))
- an `input` fires `select` and `selectionchange` when its selection changes ([d4a341b1](https://github.com/tom96da/incajs/commit/d4a341b1))
- `HTMLInputElement` is available, with `setSelectionRange()` and the other selection members ([c62825a6](https://github.com/tom96da/incajs/commit/c62825a6))
- `:focus-visible` matches an indicated focus and draws its ring, and `focus()` takes `focusVisible` ([b11f6fdf](https://github.com/tom96da/incajs/commit/b11f6fdf))
- an element draws an `outline`, with `outlineStyle`, `outlineWidth`, `outlineColor` and its offset ([b11f6fdf](https://github.com/tom96da/incajs/commit/b11f6fdf))
- the pseudo-classes of the state and the validity of form controls match ([b11f6fdf](https://github.com/tom96da/incajs/commit/b11f6fdf))
- an `input` sanitizes its value by its type, and a number input flags text that is no number ([b11f6fdf](https://github.com/tom96da/incajs/commit/b11f6fdf))
- `HTMLTextAreaElement` is available, with `value`, `defaultValue` and the reflected members ([2c5aee84](https://github.com/tom96da/incajs/commit/2c5aee84))
- a `textarea` wraps its rows, takes line breaks, moves across rows and binds with `v-model` ([2c5aee84](https://github.com/tom96da/incajs/commit/2c5aee84))
- `Blob` is available, with `slice()`, `text()`, `arrayBuffer()` and `bytes()`, and it clones ([16bbcd95](https://github.com/tom96da/incajs/commit/16bbcd95))
- `URL.createObjectURL()` and `URL.revokeObjectURL()` create and revoke the object URL of a `Blob` ([16bbcd95](https://github.com/tom96da/incajs/commit/16bbcd95))
- the renderer inserts the static content of a Vue template by parsing it once and copying it ([6abd2216](https://github.com/tom96da/incajs/commit/6abd2216))

### Changed

- an app sets its `frontend` and `bundler` in the config and installs the Vue plugin for Vite ([e2f2d7b6](https://github.com/tom96da/incajs/commit/e2f2d7b6))

### Fixed

- a state attribute of a form control that is bound to `false` is removed from the element ([b11f6fdf](https://github.com/tom96da/incajs/commit/b11f6fdf))

## [0.0.36] - 2026-11-30

### Added

- `mount()` takes a selector, and so does the `to` of a `Teleport` ([8b86cf15](https://github.com/tom96da/incajs/commit/8b86cf15))
- `document` has `body` and `head`, an app mounts under `document.body`, and `html` sizes the window ([acc7651d](https://github.com/tom96da/incajs/commit/acc7651d))
- `Window` is available as a global, and `window` is an instance of it ([70ecd6e7](https://github.com/tom96da/incajs/commit/70ecd6e7))
- the viewport scrolls when the content is taller or wider than the window ([a659fba7](https://github.com/tom96da/incajs/commit/a659fba7))
- `window` has `scrollTo` and the other viewport scroll members ([baa4a9fb](https://github.com/tom96da/incajs/commit/baa4a9fb))
- `document` has `scrollingElement` ([72a3ab81](https://github.com/tom96da/incajs/commit/72a3ab81))
- a scroll of the viewport fires `scroll` at the document, which bubbles to `window` ([2f618af0](https://github.com/tom96da/incajs/commit/2f618af0))

### Changed

- a touch listener is passive by default like a wheel one, on html and body in place of the app root ([3140a758](https://github.com/tom96da/incajs/commit/3140a758))
- the scroll methods of an element return a promise, and their options are named `ScrollToOptions` ([e838cdcd](https://github.com/tom96da/incajs/commit/e838cdcd))
- creating a node, and adding, moving or removing many nodes, is faster ([29dba873](https://github.com/tom96da/incajs/commit/29dba873))

### Fixed

- an edit saved while the app loads in `inca dev` is applied ([ed55709f](https://github.com/tom96da/incajs/commit/ed55709f))
- a change to an array of event handlers shows from the next event ([15c3c145](https://github.com/tom96da/incajs/commit/15c3c145))
- a project reached through a symlink builds a bundle that carries no path of the machine ([cfa2c42b](https://github.com/tom96da/incajs/commit/cfa2c42b))
- a retry after a failed first load picks up a file saved meanwhile ([db45c0f0](https://github.com/tom96da/incajs/commit/db45c0f0))
- `keyCode` and `which` of a key event follow the key printed on the keyboard ([60059f0b](https://github.com/tom96da/incajs/commit/60059f0b))

## [0.0.35] - 2026-11-19

### Added

- `DOMRect`, `DOMRectReadOnly` and `SVGRect` are available ([31680dfe](https://github.com/tom96da/incajs/commit/31680dfe), [6328c498](https://github.com/tom96da/incajs/commit/6328c498))
- `Event` and `CustomEvent` have global types, and `dispatchEvent()` takes an event object ([5dab1f3a](https://github.com/tom96da/incajs/commit/5dab1f3a))
- `role` and the ARIA properties of elements, such as `ariaLabel`, are available ([477672cc](https://github.com/tom96da/incajs/commit/477672cc))
- Tab and Enter reach an `a` element with `href` ([e51336eb](https://github.com/tom96da/incajs/commit/e51336eb))
- `dev.hmr` in `inca.config.ts` turns HMR off for `inca dev`, and it is on by default ([597c6451](https://github.com/tom96da/incajs/commit/597c6451))

### Changed

- the types have their Web standard names, such as `Element`, and are globals from `incajs/globals` ([cfb288a4](https://github.com/tom96da/incajs/commit/cfb288a4))
- `getBoundingClientRect()` returns a `DOMRect`, whose edges follow an assigned size or position ([d6f3ff88](https://github.com/tom96da/incajs/commit/d6f3ff88))
- reading `children` and `childNodes` of a large list costs far less ([d565bc4b](https://github.com/tom96da/incajs/commit/d565bc4b))
- `tabIndex` reads the default of each element kind, such as 0 for `a` ([ba21a57b](https://github.com/tom96da/incajs/commit/ba21a57b))
- `--experimental-hmr` and `INCA_EXPERIMENTAL_HMR` are removed ([c1cc2ce6](https://github.com/tom96da/incajs/commit/c1cc2ce6))

### Fixed

- a `focus()` call in a `focus` or `blur` listener takes effect on the next frame ([1dc35fe8](https://github.com/tom96da/incajs/commit/1dc35fe8))
- the layout reads of a removed element, such as `getBoundingClientRect()`, give 0 ([5e1dda86](https://github.com/tom96da/incajs/commit/5e1dda86))
- removing a subtree through a node method releases its nodes without waiting for a frame ([39dd7da4](https://github.com/tom96da/incajs/commit/39dd7da4))
- an edit saved right after a failed first load of the app is applied ([a80744c0](https://github.com/tom96da/incajs/commit/a80744c0))

## [0.0.34] - 2026-11-17

### Added

- `crypto.getRandomValues()` and `crypto.randomUUID()` are available ([5152e892](https://github.com/tom96da/incajs/commit/5152e892))
- `crypto.subtle.digest()` is available, with SHA-1, SHA-256, SHA-384 and SHA-512 ([71911211](https://github.com/tom96da/incajs/commit/71911211))
- `structuredClone()` is available and moves the `ArrayBuffer` objects of `transfer` ([65ea6c62](https://github.com/tom96da/incajs/commit/65ea6c62))
- scroll containers draw a scrollbar, and its width is left out of the client size ([27fc09ec](https://github.com/tom96da/incajs/commit/27fc09ec))
- the thumb of a scrollbar can be dragged ([982ec9b6](https://github.com/tom96da/incajs/commit/982ec9b6))
- `Node`, `Element`, `Text` and the other node interfaces are available, so `instanceof` works ([99f44ce6](https://github.com/tom96da/incajs/commit/99f44ce6))
- text nodes, fragments and `document` have the tree and listener members they lacked ([dd7175af](https://github.com/tom96da/incajs/commit/dd7175af))
- `structuredClone()` throws a `DataCloneError` for a node, `document` and `window` ([dd7175af](https://github.com/tom96da/incajs/commit/dd7175af))
- nodes have the modern mutation members such as `append()`, `before()` and `replaceWith()` ([f7a128d2](https://github.com/tom96da/incajs/commit/f7a128d2))
- `AbortController` and `AbortSignal` are available, with `abort()`, `timeout()` and `any()` ([6324c47c](https://github.com/tom96da/incajs/commit/6324c47c))
- `addEventListener()` removes a listener when its `signal` option aborts ([d201f549](https://github.com/tom96da/incajs/commit/d201f549))

### Changed

- `TextDecoder.decode()` names a resizable buffer as the cause when it refuses one ([9343be0c](https://github.com/tom96da/incajs/commit/9343be0c))
- `document` reads as `[object HTMLDocument]` ([99f44ce6](https://github.com/tom96da/incajs/commit/99f44ce6))
- a comment has only the members of `Node` and `CharacterData` ([99f44ce6](https://github.com/tom96da/incajs/commit/99f44ce6))
- `reactive()` and `ref()` keep a node as it is, so its properties are not tracked ([99f44ce6](https://github.com/tom96da/incajs/commit/99f44ce6))
- `click()` and the `offset` members exist on HTML elements only ([dd7175af](https://github.com/tom96da/incajs/commit/dd7175af))
- `style`, `dataset` and `focus()` need an HTML, SVG or MathML element, so a text node, a comment and a fragment lose them ([dd7175af](https://github.com/tom96da/incajs/commit/dd7175af))
- the types of `createElementNS()`, `querySelector()` and `children` have no HTML members ([dd7175af](https://github.com/tom96da/incajs/commit/dd7175af))
- `Object.keys()`, a spread and `JSON.stringify()` skip the members of a node, and `console.log()` prints the interface ([dd7175af](https://github.com/tom96da/incajs/commit/dd7175af))
- a method of a node called on another object throws a `TypeError` ([dd7175af](https://github.com/tom96da/incajs/commit/dd7175af))

### Fixed

- the `detail` of a mark or a measure is a copy of the object you passed ([9d97fd77](https://github.com/tom96da/incajs/commit/9d97fd77))
- Tab focuses the node that `replaceChild()` moves into the place of the pressed node ([cb62077c](https://github.com/tom96da/incajs/commit/cb62077c))
- a config file that fails to load shows an appropriate error message ([d11364d6](https://github.com/tom96da/incajs/commit/d11364d6))
- `textContent` keeps the children when the new text cannot be created ([294fefd6](https://github.com/tom96da/incajs/commit/294fefd6))

## [0.0.33] - 2026-11-15

### Added

- `window` needs no import in a module ([7bd158cd](https://github.com/tom96da/incajs/commit/7bd158cd))
- `opacity` takes a percentage such as `50%` ([010c1b60](https://github.com/tom96da/incajs/commit/010c1b60))
- `document.cloneNode()` returns a copy of the document ([d5970d07](https://github.com/tom96da/incajs/commit/d5970d07))

### Changed

- the CLI writes warnings to stderr and information to stdout ([ce166a6f](https://github.com/tom96da/incajs/commit/ce166a6f))
- a size above the largest value, such as `1e999px`, applies at the largest value ([7e323be3](https://github.com/tom96da/incajs/commit/7e323be3))
- a number with a dot before the exponent, such as `1.e2px`, is ignored ([c5ad5433](https://github.com/tom96da/incajs/commit/c5ad5433))
- `incajs/globals` declares `document` as a constant ([7fd0ef97](https://github.com/tom96da/incajs/commit/7fd0ef97))
- node handles have no `parent` member, and `parentNode` reads the parent ([c8001eb1](https://github.com/tom96da/incajs/commit/c8001eb1))
- `document.activeElement` reads the mount container when nothing has focus ([d5970d07](https://github.com/tom96da/incajs/commit/d5970d07))
- reversing and clearing a list of 1000 items takes less than half the time ([c8001eb1](https://github.com/tom96da/incajs/commit/c8001eb1))

### Fixed

- Vue finds the nodes a script inserted into `document` beside the mount container ([c8001eb1](https://github.com/tom96da/incajs/commit/c8001eb1))

## [0.0.32] - 2026-11-14

### Added

- elements have `className` and `classList` ([b9e7bb7d](https://github.com/tom96da/incajs/commit/b9e7bb7d))
- elements have `style` ([389b4561](https://github.com/tom96da/incajs/commit/389b4561))
- elements have `dataset` ([05d96e98](https://github.com/tom96da/incajs/commit/05d96e98))
- a string bound to `:style` applies as the whole inline style ([b77f91e0](https://github.com/tom96da/incajs/commit/b77f91e0))
- `document.createElementNS()` creates elements with a namespace, and elements report it ([3732085f](https://github.com/tom96da/incajs/commit/3732085f))

### Changed

- the style attribute of an element lists the declarations in the order they were set ([315a810b](https://github.com/tom96da/incajs/commit/315a810b))
- `setAttribute()` throws for an invalid attribute name in the renderer too ([6cd3adaf](https://github.com/tom96da/incajs/commit/6cd3adaf))
- an opacity that is not a finite number is ignored ([19fc126e](https://github.com/tom96da/incajs/commit/19fc126e))
- `tagName` is read-only ([3732085f](https://github.com/tom96da/incajs/commit/3732085f))

### Fixed

- `console` prints the fields of a URL and the pairs of its search parameters ([91bbf219](https://github.com/tom96da/incajs/commit/91bbf219))
- `innerHTML` keeps the namespace of svg and math content and names such as `viewBox` ([1dceaae1](https://github.com/tom96da/incajs/commit/1dceaae1))
- an SVG element is not taken for an HTML element of the same name ([296fb525](https://github.com/tom96da/incajs/commit/296fb525))
- an HTML element finds an attribute in `attributes` under a name with capitals ([3732085f](https://github.com/tom96da/incajs/commit/3732085f))

## [0.0.31] - 2026-11-09

### Added

- `performance` has `timeOrigin` and `toJSON()` ([6a3cf09](https://github.com/tom96da/incajs/commit/6a3cf09))
- `performance` has `mark()`, `measure()` and the entry methods ([605f715](https://github.com/tom96da/incajs/commit/605f715))
- `document` has the node members, `querySelector()` and `querySelectorAll()` ([6e1e440](https://github.com/tom96da/incajs/commit/6e1e440))
- `document` is the parent of the mount container and receives its events ([6e1e440](https://github.com/tom96da/incajs/commit/6e1e440))
- `document.createElement()` throws `InvalidCharacterError` for an invalid name ([6e1e440](https://github.com/tom96da/incajs/commit/6e1e440))
- `incajs/globals` declares `Document`, `ShadowRoot` and `DOMException` ([8d0ffc7](https://github.com/tom96da/incajs/commit/8d0ffc7))

### Changed

- `document` needs no import ([8d0ffc7](https://github.com/tom96da/incajs/commit/8d0ffc7))
- the window draws nothing while the mount container is out of `document` ([6e1e440](https://github.com/tom96da/incajs/commit/6e1e440))

## [0.0.30] - 2026-11-08

### Added

- `<template>` elements have a `content` fragment ([4eade56](https://github.com/tom96da/incajs/commit/4eade56), [c30722f](https://github.com/tom96da/incajs/commit/c30722f), [fba57a4](https://github.com/tom96da/incajs/commit/fba57a4), [62c8a21](https://github.com/tom96da/incajs/commit/62c8a21))
- elements have `innerHTML`, `outerHTML` and `insertAdjacentHTML()` ([7c8158c](https://github.com/tom96da/incajs/commit/7c8158c), [49232ba](https://github.com/tom96da/incajs/commit/49232ba), [7f33c02](https://github.com/tom96da/incajs/commit/7f33c02), [abecf4d](https://github.com/tom96da/incajs/commit/abecf4d), [3e70046](https://github.com/tom96da/incajs/commit/3e70046))
- `incajs/globals` declares the types of every built-in global ([971b85f](https://github.com/tom96da/incajs/commit/971b85f))

### Changed

- the types of the timers and `requestAnimationFrame()` come from `incajs/globals` ([971b85f](https://github.com/tom96da/incajs/commit/971b85f))
- setting `textContent` keeps the listeners of the nodes it replaces ([3e70046](https://github.com/tom96da/incajs/commit/3e70046))

### Fixed

- `attributes` and `getAttributeNames()` list names in insertion order ([a389dc7](https://github.com/tom96da/incajs/commit/a389dc7))
- `console` and the event constructors stay out of `Object.keys(globalThis)` ([f7fda53](https://github.com/tom96da/incajs/commit/f7fda53), [c00d4c1](https://github.com/tom96da/incajs/commit/c00d4c1))
- `performance` is an accessor that an assignment replaces ([f7fda53](https://github.com/tom96da/incajs/commit/f7fda53))
- `inca dev` stops at once when cancelled and prints no failure ([2f5febe](https://github.com/tom96da/incajs/commit/2f5febe))

## [0.0.29] - 2026-11-08

### Added

- nodes have `appendChild()`, `insertBefore()`, `removeChild()` and `replaceChild()` ([c9fec6f](https://github.com/tom96da/incajs/commit/c9fec6f), [35c8af1](https://github.com/tom96da/incajs/commit/35c8af1))
- `document.createDocumentFragment()` is available ([c9fec6f](https://github.com/tom96da/incajs/commit/c9fec6f))
- nodes have `cloneNode()` ([b09c413](https://github.com/tom96da/incajs/commit/b09c413), [1b15c99](https://github.com/tom96da/incajs/commit/1b15c99))
- nodes have `contains()`, `compareDocumentPosition()`, `isSameNode()` and `isEqualNode()` ([b09c413](https://github.com/tom96da/incajs/commit/b09c413), [1b15c99](https://github.com/tom96da/incajs/commit/1b15c99))
- a `<style>` block, a `scoped` style and a CSS import apply in the app ([6e960a0](https://github.com/tom96da/incajs/commit/6e960a0))
- an edit of a style block keeps the state of the components under experimental HMR ([6e960a0](https://github.com/tom96da/incajs/commit/6e960a0))
- `:hover`, `:active`, `:focus` and `:focus-within` apply to the rules of a style element ([001bf7b](https://github.com/tom96da/incajs/commit/001bf7b), [d985bd8](https://github.com/tom96da/incajs/commit/d985bd8))
- `URL` and `URLSearchParams` are available ([c3405ab](https://github.com/tom96da/incajs/commit/c3405ab))

### Fixed

- a text node or comment that was removed stays usable after the next frame ([4eb41ff](https://github.com/tom96da/incajs/commit/4eb41ff))

## [0.0.28] - 2026-11-03

### Added

- `requestAnimationFrame()` and `cancelAnimationFrame()` are available ([b0dd363](https://github.com/tom96da/incajs/commit/b0dd363))
- `performance.now()` is available, on the same clock as the event `timeStamp` ([1ce1cac](https://github.com/tom96da/incajs/commit/1ce1cac))
- nodes have `parentNode`, `childNodes`, the sibling links and the identity members ([18e70c8](https://github.com/tom96da/incajs/commit/18e70c8))
- text nodes have `textContent`, `splitText()` and the character data members ([48356ab](https://github.com/tom96da/incajs/commit/48356ab))
- a `<style>` element the app renders applies its rules ([e13d65a](https://github.com/tom96da/incajs/commit/e13d65a), [c4f2d98](https://github.com/tom96da/incajs/commit/c4f2d98))

### Changed

- the timer functions exist before the first line of an app runs ([7139c15](https://github.com/tom96da/incajs/commit/7139c15))
- the event `timeStamp` counts from the start of each load of the app ([1ce1cac](https://github.com/tom96da/incajs/commit/1ce1cac))
- `performance` has only `now()`, and `timeOrigin` is removed ([1ce1cac](https://github.com/tom96da/incajs/commit/1ce1cac))

### Fixed

- `querySelector()` and `closest()` return `null` when nothing matches ([d00527e](https://github.com/tom96da/incajs/commit/d00527e))

## [0.0.27] - 2026-11-03

### Added

- `TextEncoder` and `TextDecoder` are available ([cda29e1](https://github.com/tom96da/incajs/commit/cda29e1))
- `querySelector()` and `querySelectorAll()` on a ref ([5d03fff](https://github.com/tom96da/incajs/commit/5d03fff))
- a packaged app writes its errors and panics to a log file for each run, and keeps the last 10 files ([0aaabf9](https://github.com/tom96da/incajs/commit/0aaabf9))

### Changed

- `children` on a ref is a live collection of elements, and `Array.from` gives the array methods ([50d355c](https://github.com/tom96da/incajs/commit/50d355c))
- `attributes` on a ref is a live `NamedNodeMap` of `Attr` objects ([29d313b](https://github.com/tom96da/incajs/commit/29d313b))
- the platform packages list every other license of their libraries in `NOTICE` and `license` ([4577ba4](https://github.com/tom96da/incajs/commit/4577ba4), [8b1dccd](https://github.com/tom96da/incajs/commit/8b1dccd))

### Fixed

- `matches()` and `closest()` throw a `SyntaxError` for an invalid selector on a removed element ([b1eef1d](https://github.com/tom96da/incajs/commit/b1eef1d))

## [0.0.26] - 2026-11-01

### Added

- the npm packages ship the license texts, the runtime ones a `NOTICE` and MPL-2.0 in `license` ([5588db5](https://github.com/tom96da/incajs/commit/5588db5))
- `inca package` copies the license files into the app ([025de79](https://github.com/tom96da/incajs/commit/025de79))
- the attribute methods and `attributes` on a ref ([5be7d74](https://github.com/tom96da/incajs/commit/5be7d74))
- `tagName` on a ref ([ed2126c](https://github.com/tom96da/incajs/commit/ed2126c))
- `parentElement`, the element sibling members and the element child members on a ref ([2786a6e](https://github.com/tom96da/incajs/commit/2786a6e))
- `closest()` and `matches()` on a ref ([a11e2f5](https://github.com/tom96da/incajs/commit/a11e2f5))

### Fixed

- a removed element keeps its `id`, `tabIndex` and `value` readable ([f24fb79](https://github.com/tom96da/incajs/commit/f24fb79))
- `inca dev` builds in its own directory and leaves a packaged app under `outDir` alone ([423e853](https://github.com/tom96da/incajs/commit/423e853))
- a packaged app contains the files of `public/` ([4c2e9ee](https://github.com/tom96da/incajs/commit/4c2e9ee))
- style keyword values accept any letter case ([90cabda](https://github.com/tom96da/incajs/commit/90cabda))
- a stack names the source of a map whose reference is percent-encoded ([a8201ab](https://github.com/tom96da/incajs/commit/a8201ab))
- a failed first load reports the errors of the jobs behind it ([e20266b](https://github.com/tom96da/incajs/commit/e20266b))

## [0.0.25] - 2026-10-31

### Added

- style colors accept `transparent`, `rgb()`, `rgba()`, `#rgba` and `#rrggbbaa` ([acae8e3](https://github.com/tom96da/incajs/commit/acae8e3))
- `keypress` fires between `keydown` and `beforeinput` for a key that types a character ([bdc5417](https://github.com/tom96da/incajs/commit/bdc5417))
- the host limits a script to 1 GiB of heap and 6 MiB of stack ([9e6e8e2](https://github.com/tom96da/incajs/commit/9e6e8e2), [38ca355](https://github.com/tom96da/incajs/commit/38ca355))
- a packaged app writes the panic of the host to `panic.log` in the log directory ([7648a32](https://github.com/tom96da/incajs/commit/7648a32))
- the CLI unpacks the compressed host binary on first use, and `INCA_CACHE_DIR` sets the directory ([e110a1a](https://github.com/tom96da/incajs/commit/e110a1a), [bfb8af9](https://github.com/tom96da/incajs/commit/bfb8af9))
- `inca info` prints the version, the host package and the host binary ([d623749](https://github.com/tom96da/incajs/commit/d623749))

### Fixed

- a style warning prints once for each element and message ([80778f8](https://github.com/tom96da/incajs/commit/80778f8))
- a tree cycle throws a `DOMException` named `HierarchyRequestError` ([d990690](https://github.com/tom96da/incajs/commit/d990690))
- `inca dev` prints a host panic once ([3aef079](https://github.com/tom96da/incajs/commit/3aef079))

## [0.0.24] - 2026-10-27

### Added

- `:style` takes the CSS names, `"flex-start"`, `"10px"` and `"0.5"` ([b449c99](https://github.com/tom96da/incajs/commit/b449c99), [b02879b](https://github.com/tom96da/incajs/commit/b02879b))
- the timer functions are available, with their types ([ccf370c](https://github.com/tom96da/incajs/commit/ccf370c))

### Changed

- the CLI reports a missing peer dependency by name ([c26694f](https://github.com/tom96da/incajs/commit/c26694f))

### Fixed

- the style types list only the CSS names ([2790d19](https://github.com/tom96da/incajs/commit/2790d19))

## [0.0.23] - 2026-10-25

### Added

- `<input>` edits one line of text with a caret, a selection, the clipboard and an input method ([32db192](https://github.com/tom96da/incajs/commit/32db192))
- `value` on the ref of an `<input>`, and `:value` on the element ([d25d8e5](https://github.com/tom96da/incajs/commit/d25d8e5))
- `beforeinput`, `input`, `change` and the composition events, with their constructors ([cb4ef05](https://github.com/tom96da/incajs/commit/cb4ef05))
- `isComposing` on key events while an input method composes ([cb4ef05](https://github.com/tom96da/incajs/commit/cb4ef05))
- `v-model` on an `<input>` ([6a00d25](https://github.com/tom96da/incajs/commit/6a00d25))
- `getRootNode()` on element refs, and the `Document` and `ShadowRoot` globals ([6a00d25](https://github.com/tom96da/incajs/commit/6a00d25))
- `dev.stackPaths` picks root-relative or full file names in stacks during development ([148c950](https://github.com/tom96da/incajs/commit/148c950))

### Changed

- stacks name source files from the app's root by default ([9ffcebd](https://github.com/tom96da/incajs/commit/9ffcebd), [148c950](https://github.com/tom96da/incajs/commit/148c950))

### Fixed

- Ctrl+click on macOS fires `contextmenu` with `button` 0 and `ctrlKey` ([2846d35](https://github.com/tom96da/incajs/commit/2846d35))
- the Menu key of a Mac keyboard reports `ContextMenu` and fires `contextmenu` ([2846d35](https://github.com/tom96da/incajs/commit/2846d35))
- a stack under experimental HMR names a module's file by its path ([065897c](https://github.com/tom96da/incajs/commit/065897c))
- `inca dev`, `inca build` and `inca package` refuse a setting the host cannot use ([b40db10](https://github.com/tom96da/incajs/commit/b40db10))
- `inca config` refuses a blank name, identifier or title and a size no window can use ([3b1db0d](https://github.com/tom96da/incajs/commit/3b1db0d))
- the development window opens after a broken config is fixed under Bun ([19914bf](https://github.com/tom96da/incajs/commit/19914bf))

## [0.0.22] - 2026-10-24

### Added

- pointer events and `setPointerCapture()` on elements ([404158a](https://github.com/tom96da/incajs/commit/404158a))
- `document` between the elements and `window` in every event path, imported from `incajs` ([c1f21f6](https://github.com/tom96da/incajs/commit/c1f21f6))
- `window` and `document` have handler properties such as `onkeydown` ([c1f21f6](https://github.com/tom96da/incajs/commit/c1f21f6))
- `window` receives `focus` and `blur` when the window is activated or deactivated ([c1f21f6](https://github.com/tom96da/incajs/commit/c1f21f6))
- `contextmenu` from the Menu key, and from Shift+F10 outside macOS ([404158a](https://github.com/tom96da/incajs/commit/404158a))

### Changed

- the mount container is an event target, and `composedPath()` ends with `document` and `window` ([c1f21f6](https://github.com/tom96da/incajs/commit/c1f21f6))
- a `wheel` listener on the mount container is passive unless `passive: false` is given ([c1f21f6](https://github.com/tom96da/incajs/commit/c1f21f6))
- `click`, `auxclick` and `contextmenu` report `isPrimary` false and `pressure` 0 ([404158a](https://github.com/tom96da/incajs/commit/404158a))
- the `stack` an error carries names a recompiled module with a `?t=` query ([04fe222](https://github.com/tom96da/incajs/commit/04fe222))

### Fixed

- a function of an earlier compile keeps its source locations after a recompile ([04fe222](https://github.com/tom96da/incajs/commit/04fe222))
- `inca dev` reloads the window when its automatically selected entry is added or deleted ([e224a27](https://github.com/tom96da/incajs/commit/e224a27), [04ec539](https://github.com/tom96da/incajs/commit/04ec539), [addf498](https://github.com/tom96da/incajs/commit/addf498))
- a panic no longer hangs the host while `inca dev` stops reading its output ([465a02d](https://github.com/tom96da/incajs/commit/465a02d))

## [0.0.21] - 2026-10-21

### Added

- `MouseEvent`, `KeyboardEvent` and the other event classes can be built and dispatched ([2f531d5](https://github.com/tom96da/incajs/commit/2f531d5))
- key events carry `keyCode`, `which` and `charCode`, and UI events `detail` and `view` ([aa0d2ea](https://github.com/tom96da/incajs/commit/aa0d2ea))
- listener and handler parameters are typed by the event name, and `this` by the target ([630382d](https://github.com/tom96da/incajs/commit/630382d))
- `console` prints the state of a promise and the elements of a typed array ([5f2745c](https://github.com/tom96da/incajs/commit/5f2745c))

### Fixed

- Tab after a click or a blur continues from that element, also after it leaves the tree ([4648d47](https://github.com/tom96da/incajs/commit/4648d47))
- the host exits 1 with a message when `DISPLAY` or `WAYLAND_DISPLAY` names no running server ([04b8c8c](https://github.com/tom96da/incajs/commit/04b8c8c))
- the experimental HMR update line names an edited file relative to `src` without a main file ([b6030c0](https://github.com/tom96da/incajs/commit/b6030c0))
- `.env` and `public` are read from the app's root directory ([e157133](https://github.com/tom96da/incajs/commit/e157133))

## [0.0.20] - 2026-10-20

### Added

- `inca config` prints the settings the host applies to your app ([466594b](https://github.com/tom96da/incajs/commit/466594b))

### Changed

- an event's fields are getters on its prototype, so `Object.keys(event)` lists only `isTrusted` ([e9ff4dc](https://github.com/tom96da/incajs/commit/e9ff4dc))

### Fixed

- event fields are read-only, and a frozen event can be dispatched again ([e9ff4dc](https://github.com/tom96da/incajs/commit/e9ff4dc))
- `Reflect.construct` with a non-object prototype builds an event that inherits from `Event` ([e9ff4dc](https://github.com/tom96da/incajs/commit/e9ff4dc))
- `stopPropagation()` before `dispatchEvent()` keeps every listener from running ([138a56a](https://github.com/tom96da/incajs/commit/138a56a))
- a boolean attribute bound to `0` or `NaN` is removed, like `false` ([373f34e](https://github.com/tom96da/incajs/commit/373f34e))
- a bordered scroll container scrolls to the end of its padding ([74fd986](https://github.com/tom96da/incajs/commit/74fd986))

## [0.0.19] - 2026-10-18

### Added

- the host prints a warning for a style value it does not support ([d04964f](https://github.com/tom96da/incajs/commit/d04964f))

### Changed

- a negative size, `gap`, `borderWidth`, `cornerRadius` or `textSize` is ignored ([d04964f](https://github.com/tom96da/incajs/commit/d04964f))

### Fixed

- `inca dev` with the experimental HMR prints a `reload` line when an edit reloads the app ([8c2e32e](https://github.com/tom96da/incajs/commit/8c2e32e))
- assigning to a host global leaves events, the development window and rejection reports working ([44acb24](https://github.com/tom96da/incajs/commit/44acb24))
- after `inca dev` retries a failed load, event targets name the app's current elements ([44acb24](https://github.com/tom96da/incajs/commit/44acb24))

## [0.0.18] - 2026-10-18

### Added

- `overflow` takes `clip` and a two-value form such as `hidden scroll` ([2df75fd](https://github.com/tom96da/incajs/commit/2df75fd))
- `onclick` and the other event handler properties on elements ([7c56342](https://github.com/tom96da/incajs/commit/7c56342))
- listener and handler parameters are typed `IncaEvent`, which is exported ([6e8c142](https://github.com/tom96da/incajs/commit/6e8c142))

### Changed

- beside a scrolling axis, `overflow` computes `clip` as `hidden` and an unset axis as `scroll` ([2df75fd](https://github.com/tom96da/incajs/commit/2df75fd))

### Fixed

- an event prop keeps a listener for any value Vue keeps, and `onUpdate:` binds nothing ([cee23c5](https://github.com/tom96da/incajs/commit/cee23c5))
- `inca dev --experimental-hmr` gives the app its `define` values and drops Vue's flag warning ([be6477b](https://github.com/tom96da/incajs/commit/be6477b))

## [0.0.17] - 2026-10-18

### Added

- `contains()` on template refs ([0724fd1](https://github.com/tom96da/incajs/commit/0724fd1))
- `%c` in `console` colors the text after it with a basic `color` ([492ec04](https://github.com/tom96da/incajs/commit/492ec04))

### Changed

- the `id` of a template ref is its `id` attribute, and a text node has no `id` ([8b639b5](https://github.com/tom96da/incajs/commit/8b639b5))
- event `target`, `currentTarget`, `relatedTarget` and `composedPath()` are elements or `window` ([4b3f82a](https://github.com/tom96da/incajs/commit/4b3f82a)) ([57ccbad](https://github.com/tom96da/incajs/commit/57ccbad))
- a listener function runs with the current target as `this` ([5518650](https://github.com/tom96da/incajs/commit/5518650))
- the error of `CustomEvent(...)` called without `new` names `CustomEvent` ([ea5d186](https://github.com/tom96da/incajs/commit/ea5d186))
- the host frees a detached node that nothing holds at the next frame ([37c45fa](https://github.com/tom96da/incajs/commit/37c45fa))
- `inca dev` error messages call the program "the host" ([8ad701b](https://github.com/tom96da/incajs/commit/8ad701b))
- `console` format specifiers are not read again from a substituted value ([492ec04](https://github.com/tom96da/incajs/commit/492ec04))
- the wheel step goes to the first container that can move after the `wheel` listeners ran ([b57a90d](https://github.com/tom96da/incajs/commit/b57a90d))

### Fixed

- events and `activeElement()` find the elements of a mounted app that nothing else references ([86c7421](https://github.com/tom96da/incajs/commit/86c7421))
- `reactive()` keeps `window` from `incajs` as it is ([57ccbad](https://github.com/tom96da/incajs/commit/57ccbad))
- a removed or moved node loses focus at once, and a detached node cannot take it ([ef08420](https://github.com/tom96da/incajs/commit/ef08420))
- the host frees the nodes of a component whose setup threw ([37c45fa](https://github.com/tom96da/incajs/commit/37c45fa))
- a listener prop on a removed element is ignored ([89e61dc](https://github.com/tom96da/incajs/commit/89e61dc))
- `inca dev` reports an entry file the host cannot read like any other start failure ([19daf5e](https://github.com/tom96da/incajs/commit/19daf5e))
- the type declarations of `@incajs/cli` resolve again from the paths `package.json` names ([3a00f91](https://github.com/tom96da/incajs/commit/3a00f91))
- space release clicks a button under a held mouse press, and other keys keep a pending Space press ([bc31fb4](https://github.com/tom96da/incajs/commit/bc31fb4))
- the app hears about a dev message receiver that throws ([b8fa5d0](https://github.com/tom96da/incajs/commit/b8fa5d0))
- a script's scroll write stays through a wheel event ([85541ec](https://github.com/tom96da/incajs/commit/85541ec))

## [0.0.16] - 2026-10-13

### Added

- the CLI prints help, its version and a usage for each command ([169758d](https://github.com/tom96da/incajs/commit/169758d))
- `inca dev` warns that it ignores the source map options ([169758d](https://github.com/tom96da/incajs/commit/169758d))

### Changed

- when the CLI gets opposite options together, the negative one takes precedence ([169758d](https://github.com/tom96da/incajs/commit/169758d))
- CLI error messages are plain sentences ([b2a9869](https://github.com/tom96da/incajs/commit/b2a9869))
- event error messages are easier to understand ([2cde8da](https://github.com/tom96da/incajs/commit/2cde8da))
- `activeElement()` and the element types moved from `incajs/vue` to `incajs` ([2048804](https://github.com/tom96da/incajs/commit/2048804)) ([f2f54b1](https://github.com/tom96da/incajs/commit/f2f54b1))
- `IncaCore` became an internal type ([50fc3ad](https://github.com/tom96da/incajs/commit/50fc3ad))

### Fixed

- with experimental HMR, a retried load after an error keeps window listeners on their own handlers ([5cc65ad](https://github.com/tom96da/incajs/commit/5cc65ad))
- an error stack maps to the original source when a function name contains a parenthesis ([b8db569](https://github.com/tom96da/incajs/commit/b8db569))
- on macOS the development window delivers its last reply to the CLI before it quits ([c43bd85](https://github.com/tom96da/incajs/commit/c43bd85))

## [0.0.15] - 2026-10-12

### Added

- mouse and wheel events carry `offsetX` and `offsetY` ([4b2825d](https://github.com/tom96da/incajs/commit/4b2825d))
- a template `ref` reads its box with `getBoundingClientRect()`, `offset*` and `client*` ([ab57a35](https://github.com/tom96da/incajs/commit/ab57a35))
- a template `ref` scrolls with `scrollTop`, `scrollLeft`, `scrollTo()` and `scrollBy()` ([10bb7b7](https://github.com/tom96da/incajs/commit/10bb7b7))
- the `scroll` event fires when a container scrolls ([be6ecde](https://github.com/tom96da/incajs/commit/be6ecde))
- `focus()` and Tab scroll the node into view, and a ref has `scrollIntoView()` ([22e125e](https://github.com/tom96da/incajs/commit/22e125e))
- `activeElement()` from `incajs/vue` returns the focused element ([42f3df0](https://github.com/tom96da/incajs/commit/42f3df0)) ([dea95b7](https://github.com/tom96da/incajs/commit/dea95b7))
- errors name the `.vue` or `.ts` file, line and column ([759a994](https://github.com/tom96da/incajs/commit/759a994))
- `inca build` and `inca package` write a source map with `sourcemap` or `--sourcemap` ([aeaa9af](https://github.com/tom96da/incajs/commit/aeaa9af))

### Fixed

- `el.tabIndex` reads the `tabindex` attribute of the template ([81ce80f](https://github.com/tom96da/incajs/commit/81ce80f))
- a ref of a removed element accepts listener and `tabIndex` calls ([81ce80f](https://github.com/tom96da/incajs/commit/81ce80f))

## [0.0.14] - 2026-10-11

### Added

- the `.capture` and `.passive` modifiers register capture and passive listeners ([966f0b8](https://github.com/tom96da/incajs/commit/966f0b8))
- `Event`, `CustomEvent`, `dispatchEvent()` and a ref's `click()` fire events from a script ([54a3089](https://github.com/tom96da/incajs/commit/54a3089))
- `window` from `incajs` listens at the root, and a ref has the three listener methods ([17aad54](https://github.com/tom96da/incajs/commit/17aad54))

### Changed

- the stack frames of a module under `--experimental-hmr` name the module ([2d893a8](https://github.com/tom96da/incajs/commit/2d893a8)) ([e562275](https://github.com/tom96da/incajs/commit/e562275))

### Fixed

- `mousedown`, `mouseup` and `click` fire in the order a pointer produces them ([68e79bd](https://github.com/tom96da/incajs/commit/68e79bd))
- `click` fires on the common ancestor of a press and the release of the same button ([68e79bd](https://github.com/tom96da/incajs/commit/68e79bd))
- `click` and `dblclick` skip a disabled `button` ([68e79bd](https://github.com/tom96da/incajs/commit/68e79bd))
- a click after a drag has `detail` 1 on macOS ([5121705](https://github.com/tom96da/incajs/commit/5121705))
- one event object reaches every listener on the path, so a stop or a property holds for the rest ([67b0af3](https://github.com/tom96da/incajs/commit/67b0af3))
- a canceled `mousedown` keeps the focus and a canceled key counts as handled ([67b0af3](https://github.com/tom96da/incajs/commit/67b0af3))
- `buttons` on a move after a release lists only the buttons still held ([67b0af3](https://github.com/tom96da/incajs/commit/67b0af3))
- template event names follow Vue: `@my-event` listens for `my-event` ([b28a142](https://github.com/tom96da/incajs/commit/b28a142))

## [0.0.13] - 2026-10-10

### Added

- style keys allow camelCase, kebab-case and snake_case ([acb8bbf](https://github.com/tom96da/incajs/commit/acb8bbf)) ([ac38fea](https://github.com/tom96da/incajs/commit/ac38fea))

### Fixed

- the development window opens at the app's content size under `--experimental-hmr` ([f73df37](https://github.com/tom96da/incajs/commit/f73df37)) ([3501563](https://github.com/tom96da/incajs/commit/3501563))
- `--experimental-hmr` recovers when the app starts on a broken file ([dfc20f6](https://github.com/tom96da/incajs/commit/dfc20f6))
- the shell's arrow keys keep working after Ctrl+C under `pnpm run` ([39c745a](https://github.com/tom96da/incajs/commit/39c745a))

## [0.0.12] - 2026-10-08

### Added

- events carry the standard base fields, and the event object has `composedPath()` ([e398454](https://github.com/tom96da/incajs/commit/e398454)) ([e880159](https://github.com/tom96da/incajs/commit/e880159))
- `button` element: default `tabindex` 0, `disabled`, and `click` from Enter and Space ([79556f0](https://github.com/tom96da/incajs/commit/79556f0))
- `tabindex` makes a node focusable, `el.tabIndex` sets it, and Tab and Shift+Tab move focus ([9f63f4a](https://github.com/tom96da/incajs/commit/9f63f4a)) ([3e946fa](https://github.com/tom96da/incajs/commit/3e946fa))
- `hidden` and `inert` attributes: `hidden` is `display: none`, `inert` ignores mouse and wheel ([02fa193](https://github.com/tom96da/incajs/commit/02fa193)) ([9fd5b5e](https://github.com/tom96da/incajs/commit/9fd5b5e))
- a focused node that becomes `hidden`, `inert` or `display: none` loses focus ([02fa193](https://github.com/tom96da/incajs/commit/02fa193))
- `focusin` and `focusout` events, and `relatedTarget` on the four focus events ([b4a6d39](https://github.com/tom96da/incajs/commit/b4a6d39))
- the focused node gets `blur` and `focusout` when the window loses focus, and `focus` on return ([9fd5b5e](https://github.com/tom96da/incajs/commit/9fd5b5e)) ([5a5c638](https://github.com/tom96da/incajs/commit/5a5c638))
- `keydown` and `keyup` carry `location`, `isComposing` and `getModifierState()` ([fab78ed](https://github.com/tom96da/incajs/commit/fab78ed))
- pressing or releasing `Shift`, `Control`, `Alt` or `Meta` alone fires `keydown` or `keyup` ([9fd5b5e](https://github.com/tom96da/incajs/commit/9fd5b5e))
- `click` carries `PointerEvent` fields, so `@click.ctrl`, `@click.left` and `.exact` work ([f8f4174](https://github.com/tom96da/incajs/commit/f8f4174))
- `dblclick`, `auxclick`, `contextmenu`, `mouseover` and `mouseout` events ([f8f4174](https://github.com/tom96da/incajs/commit/f8f4174)) ([849cf76](https://github.com/tom96da/incajs/commit/849cf76))
- mouse events carry `x`, `y`, `screenX`, `screenY`, `relatedTarget` and `getModifierState()` ([f8f4174](https://github.com/tom96da/incajs/commit/f8f4174)) ([849cf76](https://github.com/tom96da/incajs/commit/849cf76)) ([9fd5b5e](https://github.com/tom96da/incajs/commit/9fd5b5e))

### Changed

- `event.target` is the node the event started on, so `.self` and delegation work ([e880159](https://github.com/tom96da/incajs/commit/e880159))
- `keydown` and `keyup` fire on the root node when nothing is focused ([fab78ed](https://github.com/tom96da/incajs/commit/fab78ed))
- `key` is `"Unidentified"` when the platform reports none, and shifted letters keep their case ([fab78ed](https://github.com/tom96da/incajs/commit/fab78ed))
- `focus()` ignores nodes without `tabindex`, and a click outside every `tabindex` node blurs ([9f63f4a](https://github.com/tom96da/incajs/commit/9f63f4a))
- `mouseenter` and `mouseleave` fire on every entered or left ancestor ([849cf76](https://github.com/tom96da/incajs/commit/849cf76))
- `movementX` and `movementY` are set on `mousemove` only and are 0 on other events ([9fd5b5e](https://github.com/tom96da/incajs/commit/9fd5b5e))
- `console` prints a class instance with its class name ([d4a53bc](https://github.com/tom96da/incajs/commit/d4a53bc))
- `console` `%o` shows hidden keys and nests to depth 4 ([d4a53bc](https://github.com/tom96da/incajs/commit/d4a53bc))

### Fixed

- with `--experimental-hmr`, the last of two saves made within 50 ms of each other is applied ([9df1cce](https://github.com/tom96da/incajs/commit/9df1cce))
- `inca dev` rebuilds once when an editor saves a file by replacing it ([d3a4b74](https://github.com/tom96da/incajs/commit/d3a4b74))
- hovered nodes stay hovered while a key is pressed ([ea1829a](https://github.com/tom96da/incajs/commit/ea1829a))

## [0.0.11] - 2026-10-06

### Added

- `src/main.ts` and `src/main.js` work as app entries after `src/main.mts` ([c488257](https://github.com/tom96da/incajs/commit/c488257))
- the host prints a warning line when a style sets an unknown key or an invalid color ([255e580](https://github.com/tom96da/incajs/commit/255e580))
- templates accept event and key modifiers such as `.stop` and `.enter`, with some limits for now ([a0cb74d](https://github.com/tom96da/incajs/commit/a0cb74d))

### Changed

- `@vue/runtime-dom` becomes a peer dependency of `incajs` ([a0cb74d](https://github.com/tom96da/incajs/commit/a0cb74d))
- `console` prints the first 100 entries of an array, `Map` or `Set` and counts the rest ([2ba40c3](https://github.com/tom96da/incajs/commit/2ba40c3))

### Fixed

- a root that sets only a width or only a height sizes that axis of the window ([e2ec650](https://github.com/tom96da/incajs/commit/e2ec650))
- a signed hex color and a number outside `0` to `0xffffff` are rejected ([255e580](https://github.com/tom96da/incajs/commit/255e580))
- `inca dev` uses only the settings the current config declares ([0ab33ad](https://github.com/tom96da/incajs/commit/0ab33ad))
- a malformed `package.json` fails with an error that names the file ([769d777](https://github.com/tom96da/incajs/commit/769d777))
- a prop that turns `null` or `undefined`, or leaves the template, is removed from the element ([a944795](https://github.com/tom96da/incajs/commit/a944795))
- `v-model` on an element registers listeners only for the events the template names ([4df3e50](https://github.com/tom96da/incajs/commit/4df3e50))
- `defineConfig` provides the types of the config keys, which the package had lost ([53ce7de](https://github.com/tom96da/incajs/commit/53ce7de))

## [0.0.10] - 2026-10-05

### Changed

- the host binary is about 40% smaller ([28c6b3c](https://github.com/tom96da/incajs/commit/28c6b3c), [6b5b423](https://github.com/tom96da/incajs/commit/6b5b423))
- an `onErrorCaptured` hook that returns `false` keeps a handler error out of the host's error report ([20fc77a](https://github.com/tom96da/incajs/commit/20fc77a))

### Fixed

- every failing handler of one event reaches the host's error report ([20fc77a](https://github.com/tom96da/incajs/commit/20fc77a))
- a listener added while an event is being handled first runs for the next event ([f83f2dd](https://github.com/tom96da/incajs/commit/f83f2dd))
- a `<slot/>` or any fragment in a container adds no blank line above its content ([5f4c214](https://github.com/tom96da/incajs/commit/5f4c214))
- a failed HMR update prints the same message and error code as a failed rebuild ([d998c2a](https://github.com/tom96da/incajs/commit/d998c2a))
- `console` prints a getter or setter as `[Getter]` or `[Setter]` and a `Proxy` as its target, with their code left idle ([2df1df1](https://github.com/tom96da/incajs/commit/2df1df1))
- `console` prints array holes as `<1 empty item>` and arrays of any length ([2df1df1](https://github.com/tom96da/incajs/commit/2df1df1))
- `console` quotes a key that is not an identifier and keeps the sign of `-0` under `%d` and `%s` ([2df1df1](https://github.com/tom96da/incajs/commit/2df1df1))
- `movementX`/`movementY` are measured from the last pointer move, and a `mouseenter` or `mouseleave` that no move caused reports 0 ([aa9567c](https://github.com/tom96da/incajs/commit/aa9567c))
- `inca dev` keeps running when the config or the entry fails before the first build, prints the error, and retries on the next save ([bfd2282](https://github.com/tom96da/incajs/commit/bfd2282))

## [0.0.9] - 2026-10-03

### Added

- `console` has every standard method, the `%` format specifiers, more value types and colour on a terminal ([fd8c2a9](https://github.com/tom96da/incajs/commit/fd8c2a9), [6d47dc9](https://github.com/tom96da/incajs/commit/6d47dc9), [d4b4a08](https://github.com/tom96da/incajs/commit/d4b4a08), [e3ec293](https://github.com/tom96da/incajs/commit/e3ec293))
- the `@incajs/host-darwin-x64` package is published, so the host runs on Intel Macs ([9ddc458](https://github.com/tom96da/incajs/commit/9ddc458))

### Changed

- the documentation site moved to https://incajs.tom96da.com/ ([e391c46](https://github.com/tom96da/incajs/commit/e391c46))

### Fixed

- a `click.once` handler removes only itself and no longer removes the `click` handlers on the same element ([5d5a29b](https://github.com/tom96da/incajs/commit/5d5a29b))
- `stopImmediatePropagation()` on a `click` event stops the later handlers on the same element ([5d5a29b](https://github.com/tom96da/incajs/commit/5d5a29b))
- the entry bundle runs once even when another file imports it by a different path ([b163ebb](https://github.com/tom96da/incajs/commit/b163ebb))

## [0.0.8] - 2026-09-30

### Added

- `overflow`/`overflow_x`/`overflow_y` accept `visible`, `hidden`, `scroll` and `auto`; scroll containers scroll with the wheel, `stopPropagation()` on `wheel` does not stop the scroll, `preventDefault()` cancels it, and scrollbars are not supported ([a811daa](https://github.com/tom96da/incajs/commit/a811daa), [cc992f7](https://github.com/tom96da/incajs/commit/cc992f7))
- box style keys: `padding`, `margin`, `flex_grow`, `flex_shrink`, `opacity` and `min_*`/`max_*` sizes ([09ddef4](https://github.com/tom96da/incajs/commit/09ddef4))

### Fixed

- a template with many static elements mounts without crashing ([826f187](https://github.com/tom96da/incajs/commit/826f187))
- `inca dev` and `inca build` refuse an `outDir` that reaches the app's files through a symlink ([5951eff](https://github.com/tom96da/incajs/commit/5951eff))
- `inca dev` reports a missing host binary as an error and stops before building ([5a4b287](https://github.com/tom96da/incajs/commit/5a4b287), [033cacf](https://github.com/tom96da/incajs/commit/033cacf))
- `inca dev` exits with an error when the host crashes after it was ready ([0cbbd0b](https://github.com/tom96da/incajs/commit/0cbbd0b))
- a job that throws while a module awaits at the top level is reported ([68ff9d2](https://github.com/tom96da/incajs/commit/68ff9d2))
- `mouseenter` and `mouseleave` report the same `movementX`/`movementY` as `mousemove` for one pointer move ([aa31166](https://github.com/tom96da/incajs/commit/aa31166))
- text inside a `<text>` element's children is rendered ([2c7ea9a](https://github.com/tom96da/incajs/commit/2c7ea9a))

## [0.0.7] - 2026-09-29

### Added

- `inca dev` and `inca build` refuse an `outDir` that holds the app's own files ([8dfe80a](https://github.com/tom96da/incajs/commit/8dfe80a))
- `inca dev` exits with an error when the host exits before it is ready ([1fe4f0f](https://github.com/tom96da/incajs/commit/1fe4f0f))
- `inca package` refuses a `productName` that collides with a build output entry ([0e5e518](https://github.com/tom96da/incajs/commit/0e5e518))

### Changed

- wheel `deltaX`/`deltaY` are positive when scrolling down or right, as in the DOM (previously the opposite) ([249c2d6](https://github.com/tom96da/incajs/commit/249c2d6))

### Fixed

- a host startup failure exits with code 1 and prints its queued output ([c730808](https://github.com/tom96da/incajs/commit/c730808))
- an error thrown while the host loads the app is reported ([1fe4f0f](https://github.com/tom96da/incajs/commit/1fe4f0f))
- inserting an element before itself no longer moves it ([249c2d6](https://github.com/tom96da/incajs/commit/249c2d6))
- `el.blur()` no longer removes focus from a different element ([71e9f39](https://github.com/tom96da/incajs/commit/71e9f39))
- `movementX`/`movementY` are no longer 0 for the second listener a pointer event bubbles to ([71e9f39](https://github.com/tom96da/incajs/commit/71e9f39))
- errors from `@event` handlers go through Vue's error handling and are still reported to the host ([874f120](https://github.com/tom96da/incajs/commit/874f120))
- errors thrown in a promise callback and unhandled promise rejections are reported as application errors ([24ff686](https://github.com/tom96da/incajs/commit/24ff686))
- a style key removed from a `:style` binding reverts to its default ([923860c](https://github.com/tom96da/incajs/commit/923860c))

## [0.0.6] - 2026-09-28

### Added

- experimental HMR (hot module reloading) became available behind `inca dev --experimental-hmr` ([0f54d9c](https://github.com/tom96da/incajs/commit/0f54d9c))

### Fixed

- right and middle mouse buttons report the correct DOM `buttons` bitmask ([b7803bb](https://github.com/tom96da/incajs/commit/b7803bb))
- a module reached by two different relative import paths evaluates once instead of twice ([acf8042](https://github.com/tom96da/incajs/commit/acf8042))
- a resizable window's size no longer snaps back to content size on reload ([d556bc2](https://github.com/tom96da/incajs/commit/d556bc2))
- `.once` event modifiers really unbind after firing, instead of registering a dead listener ([23a63eb](https://github.com/tom96da/incajs/commit/23a63eb))
- `.passive`/`.capture` event modifiers no longer break the listener ([23a63eb](https://github.com/tom96da/incajs/commit/23a63eb))

## [0.0.5] - 2026-09-26

### Added

- DOM-shaped `pageX`/`pageY`/`movementX`/`movementY` payloads became available on pointer events ([4548c9f](https://github.com/tom96da/incajs/commit/4548c9f))
- a template `ref`'s element carries `.focus()`/`.blur()` directly ([0258564](https://github.com/tom96da/incajs/commit/0258564))

### Removed

- `incajs`'s tree/event/focus functions are no longer exported from its root; use a template `ref`'s `.focus()`/`.blur()` instead ([fa36a6a](https://github.com/tom96da/incajs/commit/fa36a6a))
- `@incajs/cli`'s unused bundler-adapter type exports were dropped from its root ([ca5da96](https://github.com/tom96da/incajs/commit/ca5da96))

### Fixed

- `inca dev` no longer hangs on Ctrl-C when a reload is waiting on a wedged host ([a8f2bdf](https://github.com/tom96da/incajs/commit/a8f2bdf))
- `console.log` prints `Infinity`/`-Infinity` the way JS spells them, not Rust's `inf`/`-inf` ([c589fe2](https://github.com/tom96da/incajs/commit/c589fe2))

## [0.0.4] - 2026-09-25

### Added

- `inca dev` runs the app under the `productName`, `icon` and `identifier` from `inca.config.ts` ([b78d43a](https://github.com/tom96da/incajs/commit/b78d43a))
- `inca.config.ts` takes a `window` block: `width`, `height`, `title`, `resizable`, `minWidth` and `minHeight` ([c35e6ea](https://github.com/tom96da/incajs/commit/c35e6ea), [4b6978e](https://github.com/tom96da/incajs/commit/4b6978e))
- the window's title bar carries `window.title`, or the app's `productName` ([c35e6ea](https://github.com/tom96da/incajs/commit/c35e6ea))
- an app's `identifier` becomes its Wayland `app_id` and X11 `WM_CLASS` ([c35e6ea](https://github.com/tom96da/incajs/commit/c35e6ea))
- a `productName` that can't name a directory fails with `ERR_INCA_PRODUCT_NAME_INVALID` ([fb8fe0f](https://github.com/tom96da/incajs/commit/fb8fe0f))
- every app gets an application menu with a `Quit` item, on `⌘Q` on macOS and `Ctrl+Q` on Linux ([7db49c8](https://github.com/tom96da/incajs/commit/7db49c8))
- DOM-shaped `"mousedown"`/`"mouseup"`/`"mousemove"` payloads became available (position, button, modifiers) ([4247c00](https://github.com/tom96da/incajs/commit/4247c00), [6364e86](https://github.com/tom96da/incajs/commit/6364e86))
- DOM-shaped `"wheel"`/`"mouseenter"`/`"mouseleave"` payloads became available ([29b111c](https://github.com/tom96da/incajs/commit/29b111c), [6dce804](https://github.com/tom96da/incajs/commit/6dce804))
- `stopPropagation()`/`stopImmediatePropagation()`/`preventDefault()` became available on every event ([6364e86](https://github.com/tom96da/incajs/commit/6364e86))
- `focusNode`/`blurNode` and `"focus"`/`"blur"` became available ([c088112](https://github.com/tom96da/incajs/commit/c088112))
- `"keydown"`/`"keyup"` fire on the focused node and bubble to its ancestors, DOM-`KeyboardEvent`-shaped ([b94c74b](https://github.com/tom96da/incajs/commit/b94c74b))

### Changed

- a window is not resizable unless `window.resizable` is `true` ([4b6978e](https://github.com/tom96da/incajs/commit/4b6978e))

### Fixed

- `inca package` no longer deletes the build output for an app whose name has no ASCII letters or digits ([be3a423](https://github.com/tom96da/incajs/commit/be3a423))
- `inca dev` no longer reports itself as already running after a failed start ([be3a423](https://github.com/tom96da/incajs/commit/be3a423))

## [0.0.3] - 2026-09-20

### Added

- every failure carries an `ERR_INCA_*` code, listed in the new [error reference](https://incajs.tom96da.com/reference/errors) ([7a2e6e4](https://github.com/tom96da/incajs/commit/7a2e6e4))
- a failed build is reported once, with the bundler's own excerpt ([e5a177d](https://github.com/tom96da/incajs/commit/e5a177d))
- a `<style>` block or stylesheet import fails the build instead of being ignored ([ecabe7b](https://github.com/tom96da/incajs/commit/ecabe7b))
- `inca dev`, `build` and `package` show the bundler's own build output ([bafa985](https://github.com/tom96da/incajs/commit/bafa985))
- `inca dev` names the file behind each reload, and how long it took ([c808782](https://github.com/tom96da/incajs/commit/c808782))
- `inca dev` refuses to start when one is already open for the app ([e416bdb](https://github.com/tom96da/incajs/commit/e416bdb))

### Changed

- the Linux host binaries are built against glibc 2.35, so Ubuntu 22.04 and Debian 12 can run them ([a7a468a](https://github.com/tom96da/incajs/commit/a7a468a), [6512bbb](https://github.com/tom96da/incajs/commit/6512bbb))

### Fixed

- `inca dev` no longer crashes when the host exits mid-shutdown (`EPIPE`) ([fb93059](https://github.com/tom96da/incajs/commit/fb93059))
- closing the last window quits the app and exits `inca dev` ([ad1d800](https://github.com/tom96da/incajs/commit/ad1d800), [4763659](https://github.com/tom96da/incajs/commit/4763659))

## [0.0.2] - 2026-09-20

### Added

- `inca.config.ts` for app metadata and build settings, with a `defineConfig` helper from `@incajs/cli/config` ([9e74511](https://github.com/tom96da/incajs/commit/9e74511))

### Changed

- Node.js 22.18 or newer is now required ([9e74511](https://github.com/tom96da/incajs/commit/9e74511))
- updated GPUI and QuickJS to their latest releases ([efb37af](https://github.com/tom96da/incajs/commit/efb37af))

### Deprecated

- `package.json`'s `"inca"` key, superseded by `inca.config.ts` ([9e74511](https://github.com/tom96da/incajs/commit/9e74511))

## [0.0.1] - 2026-09-18

### Features

- GPU-native rendering via [GPUI](https://www.gpui.rs/), no Chromium or webview
- embedded QuickJS runtime ([`rquickjs`](https://github.com/DelSkayn/rquickjs)) for sub-second startup
- first-class Vue 3 support via the `incajs/vue` custom renderer
- `inca` CLI: `dev` (live reload), `build`, and `package` (a distributable `.app` on macOS, a plain directory on Linux)
- prebuilt `inca-host` binaries for linux-x64, linux-arm64, and darwin-arm64, resolved automatically per platform
- click event dispatch from the native tree back into JS

[Unreleased]: https://github.com/tom96da/incajs/compare/v0.0.41...HEAD
[0.0.41]: https://github.com/tom96da/incajs/releases/tag/v0.0.41
[0.0.40]: https://github.com/tom96da/incajs/releases/tag/v0.0.40
[0.0.39]: https://github.com/tom96da/incajs/releases/tag/v0.0.39
[0.0.38]: https://github.com/tom96da/incajs/releases/tag/v0.0.38
[0.0.37]: https://github.com/tom96da/incajs/releases/tag/v0.0.37
[0.0.36]: https://github.com/tom96da/incajs/releases/tag/v0.0.36
[0.0.35]: https://github.com/tom96da/incajs/releases/tag/v0.0.35
[0.0.34]: https://github.com/tom96da/incajs/releases/tag/v0.0.34
[0.0.33]: https://github.com/tom96da/incajs/releases/tag/v0.0.33
[0.0.32]: https://github.com/tom96da/incajs/releases/tag/v0.0.32
[0.0.31]: https://github.com/tom96da/incajs/releases/tag/v0.0.31
[0.0.30]: https://github.com/tom96da/incajs/releases/tag/v0.0.30
[0.0.29]: https://github.com/tom96da/incajs/releases/tag/v0.0.29
[0.0.28]: https://github.com/tom96da/incajs/releases/tag/v0.0.28
[0.0.27]: https://github.com/tom96da/incajs/releases/tag/v0.0.27
[0.0.26]: https://github.com/tom96da/incajs/releases/tag/v0.0.26
[0.0.25]: https://github.com/tom96da/incajs/releases/tag/v0.0.25
[0.0.24]: https://github.com/tom96da/incajs/releases/tag/v0.0.24
[0.0.23]: https://github.com/tom96da/incajs/releases/tag/v0.0.23
[0.0.22]: https://github.com/tom96da/incajs/releases/tag/v0.0.22
[0.0.21]: https://github.com/tom96da/incajs/releases/tag/v0.0.21
[0.0.20]: https://github.com/tom96da/incajs/releases/tag/v0.0.20
[0.0.19]: https://github.com/tom96da/incajs/releases/tag/v0.0.19
[0.0.18]: https://github.com/tom96da/incajs/releases/tag/v0.0.18
[0.0.17]: https://github.com/tom96da/incajs/releases/tag/v0.0.17
[0.0.16]: https://github.com/tom96da/incajs/releases/tag/v0.0.16
[0.0.15]: https://github.com/tom96da/incajs/releases/tag/v0.0.15
[0.0.14]: https://github.com/tom96da/incajs/releases/tag/v0.0.14
[0.0.13]: https://github.com/tom96da/incajs/releases/tag/v0.0.13
[0.0.12]: https://github.com/tom96da/incajs/releases/tag/v0.0.12
[0.0.11]: https://github.com/tom96da/incajs/releases/tag/v0.0.11
[0.0.10]: https://github.com/tom96da/incajs/releases/tag/v0.0.10
[0.0.9]: https://github.com/tom96da/incajs/releases/tag/v0.0.9
[0.0.8]: https://github.com/tom96da/incajs/releases/tag/v0.0.8
[0.0.7]: https://github.com/tom96da/incajs/releases/tag/v0.0.7
[0.0.6]: https://github.com/tom96da/incajs/releases/tag/v0.0.6
[0.0.5]: https://github.com/tom96da/incajs/releases/tag/v0.0.5
[0.0.4]: https://github.com/tom96da/incajs/releases/tag/v0.0.4
[0.0.3]: https://github.com/tom96da/incajs/releases/tag/v0.0.3
[0.0.2]: https://github.com/tom96da/incajs/releases/tag/v0.0.2
[0.0.1]: https://github.com/tom96da/incajs/releases/tag/v0.0.1
