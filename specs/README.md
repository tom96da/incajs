<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# `specs/`: pinned web standards

Git submodules of the standards the framework follows for DOM behavior. They are reference
material, registered shallow.

| Path | Upstream | Pinned at | Covers |
|---|---|---|---|
| `specs/w3c/aria` | [w3c/aria](https://github.com/w3c/aria) | `90cf7d9` (2026-11-17) | `role` and the `ARIAMixin` properties. The text is `index.html`. |
| `specs/w3c/aria-practices` | [w3c/aria-practices](https://github.com/w3c/aria-practices) | `cd214bd` (2026-12-16) | The keyboard patterns of `combobox` and `listbox`. Informative, not a standard. The text is under `content/patterns`. |
| `specs/w3c/clipboard-apis` | [w3c/clipboard-apis](https://github.com/w3c/clipboard-apis) | `6201fd1` (2026-06-24) | `copy`, `cut` and `paste`. |
| `specs/w3c/csswg-drafts` | [w3c/csswg-drafts](https://github.com/w3c/csswg-drafts) | `dddf78d` (2026-10-03) | `display`, `visibility`, `overflow`, `:focus`, scrolling. One folder per spec. |
| `specs/w3c/FileAPI` | [w3c/FileAPI](https://github.com/w3c/FileAPI) | `67f1749` (2026-12-04) | `Blob`, and the Blob URL store with `URL.createObjectURL()`. The text is `index.bs`. |
| `specs/w3c/input-events` | [w3c/input-events](https://github.com/w3c/input-events) | `2ba5101` (2026-05-01) | `input` and `beforeinput`. |
| `specs/w3c/pointerevents` | [w3c/pointerevents](https://github.com/w3c/pointerevents) | `707191e` (2026-10-01) | `MouseEvent`, `WheelEvent` and pointer events. |
| `specs/w3c/pointerlock` | [w3c/pointerlock](https://github.com/w3c/pointerlock) | `c2692a6` (2026-02-25) | `movementX` and `movementY`. |
| `specs/w3c/selection-api` | [w3c/selection-api](https://github.com/w3c/selection-api) | `b475d4b` (2026-06-11) | The `Selection` interface and `selectionchange`. The text is `index.html`. |
| `specs/w3c/uievents` | [w3c/uievents](https://github.com/w3c/uievents) | `8c1b809` (2026-02-21) | `focus`, `blur`, `focusin`, `focusout`, keyboard and mouse events. |
| `specs/w3c/uievents-code` | [w3c/uievents-code](https://github.com/w3c/uievents-code) | `b201684` (2023-08-18) | The values of `code`. |
| `specs/w3c/uievents-key` | [w3c/uievents-key](https://github.com/w3c/uievents-key) | `140cae8` (2024-09-28) | The values of `key`. |
| `specs/w3c/webcrypto` | [w3c/webcrypto](https://github.com/w3c/webcrypto) | `84ce201` (2026-10-22) | `getRandomValues()`, `randomUUID()` and `subtle.digest()`. The text is `spec/Overview.html`. |
| `specs/w3c/webdriver` | [w3c/webdriver](https://github.com/w3c/webdriver) | `af8e2d9` (2026-11-26) | Sending keys to an element, the model of a typed string. The text is `index.html`. |
| `specs/whatwg/dom` | [whatwg/dom](https://github.com/whatwg/dom) | `b76da7a` (2026-10-05) | Event dispatch, propagation, `preventDefault`. The text is `dom.bs`. |
| `specs/whatwg/encoding` | [whatwg/encoding](https://github.com/whatwg/encoding) | `be17ac5` (2026-10-19) | `TextEncoder`, `TextDecoder` and the encoding labels. The text is `encoding.bs`. |
| `specs/whatwg/html` | [whatwg/html](https://github.com/whatwg/html) | `ba3400b` (2026-10-06) | Focus, `tabindex`, Tab order, the focus fixup rules, `StructuredSerializeInternal`, `StructuredSerializeWithTransfer` and `structuredClone()`. The text is `source`. |
| `specs/whatwg/infra` | [whatwg/infra](https://github.com/whatwg/infra) | `f0c9a81` (2026-11-15) | The string, list and byte algorithms that the other standards call. The text is `infra.bs`. |
| `specs/whatwg/url` | [whatwg/url](https://github.com/whatwg/url) | `845bafc` (2026-10-19) | Parsing and serializing URLs, `URL`, `URLSearchParams`. The text is `url.bs`. |
| `specs/whatwg/webidl` | [whatwg/webidl](https://github.com/whatwg/webidl) | `54a5f2d` (2026-11-14) | The conversion of arguments and the shape of interfaces. The text is `index.bs`. |

## Initializing and bumping

- Clone with submodules: `git clone --recurse-submodules <url>`. This respects the shallow settings.
- Init or update after a plain clone: `git submodule update --init --depth 1`, or one standard,
  for example `git submodule update --init --depth 1 specs/whatwg/html`.
- To bump a pin, `cd` into the submodule, run
  `git fetch --depth 1 origin <commit> && git checkout FETCH_HEAD`, then commit the updated gitlink
  from the superproject. The upstream repositories have no release tags, so a pin is a commit.

## Policy

When a standard defines a behaviour, we follow it. When no standard does, we follow Chrome.
