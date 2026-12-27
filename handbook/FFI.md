<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Host bridge (FFI) reference

The function surface exposed to JS as `globalThis.__inca_native__`, bound into the QuickJS context
by the Rust host. JS and Rust run in one process, and a call is an in-process function call with
typed arguments. No C ABI or IPC is involved.

## JS values stay in JS

Rust keeps ids and plain data. A handle kept past the call that produced it outlives the context it
belongs to, so every function and object lives on the JS side. [Registering](#registering) is the
implementation example: listener functions stay in JS and Rust holds only the callback ids.

A node handle is an instance of the host class `NodeHandle`. It holds the node id. The host defines
the members that need only the id on the interface prototypes; core defines the members that take or
return a handle. The members the host defines are the node, character data, text and element
members that read or write the node itself: the names, the attributes, `matches`, the markup
getters, the data, the layout and scroll reads, the scroll methods, `focus`, `blur`, `click` and the
pointer capture. A node the host no longer has reads the default of the member and ignores a write.

Values the host keeps for itself, such as the promise of a pending module and the event store, sit
in a per-realm vault, a null-prototype object. A read-only global function returns the vault only
while Rust calls it through a native gate, so no script reaches it. Rust holds only the keys.

The data of a native class instance is the exception. An event object is an instance of a native
class, and the JS values its fields hold, such as `target` and `detail`, belong to that instance. So
does the `searchParams` object of a `URL` object. The garbage collector traces them. They go when
the event goes or, for `searchParams`, with its `URL` object. Each class keeps them in one struct
whose trace names every field. A value left untraced makes the engine's drop abort the process.

All `unsafe` code of the Rust crates lives in the quickjs module of `inca-jsenv`, with two
exceptions. On macOS, `inca-host` makes one call that adds a focus method to the window class. The
other is the `unsafe impl` that the `JsLifetime` derive expands to. It gives a Rust value on a JS
object its lifetime marker. These types derive it:

| Type | Crate | What it holds | JS values it holds |
| --- | --- | --- | --- |
| `IncaEvent` | `inca-bridge` | An event object | Through `Held`, traced |
| `Held` | `inca-bridge` | The JS values of an event | `target`, `path`, `related` and `detail`, traced |
| `State` | `inca-bridge` | The plain fields of an event | None |
| `NodeHandle` | `inca-bridge` | The id, kind and space of a node handle | None |
| `WindowInstance` | `inca-bridge` | The window object | None |
| `TokenList` | `inca-bridge` | A `classList` object | None |
| `TokenListIterator` | `inca-bridge` | A `classList` iterator | None |
| `ValidityInstance` | `inca-bridge` | A `ValidityState` object | None |
| `IncaStyle` | `inca-bridge` | A `CSSStyleDeclaration` object | None |
| `IncaSignal` | `inca-bridge` | An `AbortSignal` object | Its reason, traced |
| `IncaController` | `inca-bridge` | An `AbortController` object | Its signal, traced |
| `UrlInstance` | `inca-jsenv` | A `URL` object | Its `searchParams` object, traced |
| `ParamsInstance` | `inca-jsenv` | A `URLSearchParams` object | None |
| `ParamsIterator` | `inca-jsenv` | A `URLSearchParams` iterator | None |
| `PerformanceInstance` | `inca-jsenv` | The `performance` object | None |
| `EntryInstance` | `inca-jsenv` | A `PerformanceMark` or `PerformanceMeasure` object | None |
| `CryptoInstance` | `inca-jsenv` | The `crypto` object | None |
| `SubtleInstance` | `inca-jsenv` | The `crypto.subtle` object | None |
| `Encoder` | `inca-jsenv` | A `TextEncoder` object | None |
| `Decoder` | `inca-jsenv` | A `TextDecoder` object | None |
| `BlobInstance` | `inca-jsenv` | A `Blob` object | None |
| `BlobUrls` | `inca-jsenv` | The object URL store of a runtime | None |
| `SourceMaps` | `inca-jsenv` | The source maps of a runtime | None |

## Retained virtual tree

The host keeps a retained tree of nodes. JS names each node by a `u32` id.

- A node has at most one parent. A `#fragment` has none.
- The text children of a connected `style` element hold rules. Layout and the scroll and focus
  checks read a node's style props after the matching rules apply, and the style props win over
  every rule. The host prints each dropped rule, at-rule and declaration through the warning sink
  as `ignoring … in <style>`.
- `appendChild`, `insertBefore`, `replaceChild` and `insertNodes` detach each node first, so they
  also move a node. A `#fragment` moves its children in order and stays empty. `appendChild`,
  `insertBefore`, `replaceChild` and `insertNodes` also return `Placed`, `[top, ids]`. `top` is `null`
  when the parent is connected and otherwise the id of the top of its tree. `ids` lists the nodes
  whose handles change keeper: every node of each inserted subtree in pre-order, the content of a
  template left out. A subtree that was connected and stays connected adds none, and a fragment
  stands for its children.
- `removeChild`, `replaceChild`, `insertNodes`, `setInnerHtml`, `setOuterHtml` and `replaceWithText`
  return the removed subtrees: one array for each node the call left without a parent, with the ids
  of its subtree in pre-order and the node first, the content of a template left out. A node that
  the call inserts is never listed, and neither is a descendant it moves out of a removed node.
- Detaching, moving, replacing or destroying a node drops the focus its subtree
  holds at the call. Detaching, moving or replacing a node sets the scroll offsets of its subtree
  to 0.
- `removeChild`, `replaceChild` and `insertNodes` keep the listeners of the nodes they detach.
- `setInnerHtml` and `setOuterHtml` fire `blur` and then `focusout` at the focused node, before
  the tree changes, when it sits in the subtrees they remove. The other calls that drop focus
  fire nothing.
- A `nodeId` that is not a finite whole number in the `u32` range throws a
  `TypeError`.
- `destroyNode`, a native for tests only, frees a node and its subtree at once. It frees nothing for
  the content of a template. At the start of each frame the host also frees every node that has no
  parent and is neither the document, held with `holdNode` nor the content of a template, with its
  subtree. The content of a template goes with the template. The document stays, detached, with
  everything below it.

### Tag vocabulary

The host knows ten kinds of node:

| Tag | Maps to |
| --- | --- |
| `"#text"` | The tag core gives to text content. Its content is its data. Its children are not rendered. |
| `"button"` | A styled container. The host reads its `tabindex` with a default of 0. [Elements](../docs/reference/elements.md#button) covers its key clicks. |
| `"input"` | A one-line text field in a styled container, or for `type` `checkbox`, `radio` and `range` a drawn control. `appearance: "none"` drops the box, check mark and dot of a checkbox or radio button and the track of a range. The host keeps its text, which `value` of `HTMLInputElement` reads and writes in the types of the value mode and which the selection members of `HTMLInputElement` select. In Hidden, Submit, Image, Reset, Button, Checkbox and Radio `value` reads and writes the `value` attribute, and in File it reads `""`. Its children are not rendered. [Elements](../docs/reference/elements.md#input) covers the rest. |
| `"textarea"` | Rows of editable text in a styled container. The host keeps its text behind `value` of `HTMLTextAreaElement`, which also holds the selection members. Its children are not rendered. [Elements](../docs/reference/elements.md#textarea) covers the rest. |
| `"select"` | A box with the shown label and an arrow unless `appearance` is `"none"`, with a popup of its options. Its children are not laid out in the page. [Elements](../docs/reference/elements.md#select) covers the rest. |
| `"#document"` | The top of the tree. The host starts it as `#document > html > (head, body)`. It has no parent and holds at most one element and any number of comments. It is never laid out, painted or matched. |
| `"#comment"` | A node that holds data, has no children and is never laid out, painted or matched. |
| `"#fragment"` | A node that holds children and never has a parent. It is never connected, so layout, paint and focus skip it. Selector matching treats it as no element. The content of a template is a fragment that the template owns. |
| `"template"` | A node that is never laid out or painted, with its children. It owns a `#fragment` as its content, created with it. `templateContent` returns its id. The content has no parent and never counts as connected. |
| anything else | A generic styled container. |

### Style prop vocabulary

An unrecognized key, an invalid color and a value of a shape the host does not support each print
one warning line on stderr, once for each node and warning line, and the value reads as unset. An
empty string `''` on a known key prints no warning. The table lists every key the host reads.
`setStyle` and `removeStyle` take the camelCase, kebab-case and snake_case spelling of a key and its
CSS name, and all share one slot. A key with an uppercase initial, a mixed-case kebab key and a key
that starts with `-` are unknown, except the legacy names of `appearance`.

A px value is a number or a string: a decimal with optional sign and exponent,
then `px` in any case (`"10px"`), or a string that reads as zero (`"0"`).
Surrounding whitespace is ignored. A decimal value is a number or a string
holding one decimal (`"0.5"`). Only `opacity` takes a `%` string (`"50%"`). A text above the
largest value (`1e999px`) applies at the largest value. Each key keeps its range;
`opacity` clamps, any other value outside its range warns.

The text that a style declaration reads back, through `getPropertyValue()`,
`cssText`, the `style` attribute and `outerHTML`, is computed from the stored
value:

- A px value or an `auto` value reads as its number in px, with `auto` in lower
  case.
- A number reads as its JS number text.
- An `opacity` reads as the number as written and a percentage reads as its fraction (`50%` reads
  `0.5`), without clamping. A text that overflows reads as the largest number (`1e999` reads
  `3.4028234663852886e+38`).
- A keyword reads as its entry in the keyword list that matches it, ignoring
  ASCII case.
- A keyword pair reads as both keywords, or as one keyword when they are equal.
- A color reads as `transparent` for that keyword, otherwise as `rgb()`, and as
  `rgba()` when the alpha is below 255. The alpha is the shortest decimal that
  rounds back to the same byte.
- A value the reader rejects, and a boolean value, have no text and no
  declaration.
- The declarations read back in the order they were set.

| Key | Value | Rules |
| --- | --- | --- |
| `display` | `"flex"`\|`"block"`\|`"grid"`\|`"none"` | |
| `visibility` | `"visible"`\|`"hidden"`\|`"collapse"` | `collapse` acts as `hidden`. |
| `flex_direction` | `"row"`\|`"column"`\|`"row-reverse"`\|`"column-reverse"`\|`"row_reverse"`\|`"column_reverse"` | |
| `justify_content` / `align_items` | `"start"`\|`"end"`\|`"flex-start"`\|`"flex-end"`\|`"center"`\|`"stretch"` | |
| `gap` | px value (`>= 0`) | One gap for both axes. |
| `width` / `height` | px value (`>= 0`) or `"auto"` | |
| `border_width` | px value (`>= 0`) | One width for all four sides. |
| `background` / `border_color` / `text_color` | number from `0` to `0xffffff`, or string (`"#rgb"`, `"#rgba"`, `"#rrggbb"`, `"#rrggbbaa"`, `"transparent"`, `rgb()`, `rgba()`); any other value except `''` warns | |
| `corner_radius` | px value (`>= 0`) | One radius for all four corners. |
| `text_size` | px value (`>= 0`, limited to `2048`) | |
| `overflow` / `overflow_x` / `overflow_y` | `"visible"`\|`"hidden"`\|`"clip"`\|`"scroll"`\|`"auto"`; `overflow` also takes `"<x> <y>"` | `overflow` sets both axes and an axis key beats it. Beside a `hidden`, `scroll` or `auto` axis, an unset or `visible` axis becomes `auto` and `clip` becomes `hidden`. `hidden` clips and takes script scrolling, `clip` clips without scrolling, and `scroll` and `auto` take the wheel. |
| `padding` (+ `_x`/`_y`/`_top`/`_right`/`_bottom`/`_left`) | px value (`>= 0`) | `padding` sets the four sides, `_x` the left and right, `_y` the top and bottom. A side beats an axis and an axis beats `padding`. A value of the wrong type falls through to the next key. |
| `margin` (+ the same suffixes) | px value (negatives allowed) or `"auto"` | The sides and precedence of `padding`. |
| `flex_grow` / `flex_shrink` | decimal value `>= 0` | |
| `opacity` | decimal value or percentage, clamped to `0..=1` (`NaN` ignored) | |
| `appearance` | `"none"`\|`"auto"`\|`"base"`\|`"base-select"`\|`"textfield"`\|`"menulist-button"`\|a compat-auto keyword | `_webkit_appearance` and `webkit_appearance` name it too. Read by a checkbox, a radio button, a range and a `select`. |
| `accent_color` | `"auto"` or a color as `background` takes it | Inherited. |
| `min_width` / `min_height` / `max_width` / `max_height` | px value (`>= 0`) or `"auto"` | |
| `outline_style` | `"none"`\|`"auto"`\|`"solid"`\|`"dashed"` | |
| `outline_width` | px value (`>= 0`) | |
| `outline_color` | `"auto"` or a color as `background` takes it | `auto` is the text color. |
| `outline_offset` | px value (negatives allowed) | |
| `outline` | one to three parts in any order, at most one of each: a px width, a style and a color | The three longhands win when set after it. |

A color string ignores surrounding ASCII whitespace. `rgb()` and `rgba()` take
three channels and an optional alpha, in the comma syntax (all numbers or all
percentages) or the space syntax (`rgb(1 2 3 / 0.5)`, numbers and percentages
may mix). A channel and the alpha saturate at their limits and round half up.
The alpha has 256 steps.

`text_color` and `text_size` apply to containers. A text leaf takes them from
the nearest ancestor container.

## Binding functions

The functions live on `globalThis.__inca_native__`, a read-only,
non-configurable global. A parameter marked `?` may be left out, and
`undefined` or `null` there means its default. A parameter typed `| null` must
be passed, and `undefined` there counts as `null`. A function marked "Test support only" exists
only with the `test-support` feature of `inca-bridge`.

| Function | Signature | Purpose |
| --- | --- | --- |
| `documentNodeId` | `() => number` | The id of the document node. |
| `headElement` | `(documentId: number) => number \| null` | The id of the first `head` child of the `html` element of a document node, the live one or a copy. `null` for a node that is no document or a document without one. Throws a `TypeError` for an unknown node. |
| `bodyElement` | `(documentId: number) => number \| null` | The id of the body element of a document node: the first `body` or `frameset` child of its `html` element. `null` for a node that is no document or a document without one. Throws a `TypeError` for an unknown node. |
| `interfacePrototypes` | `() => Record<string, object>` | A new object with no prototype at each call, holding the prototypes of the interfaces that the host defines under the keys `EventTarget`, `Window`, `Node`, `CharacterData`, `Text`, `Comment`, `Element`, `HTMLElement`, `HTMLFormElement`, `HTMLInputElement`, `HTMLTextAreaElement`, `HTMLSelectElement`, `HTMLOptionElement`, `HTMLOptGroupElement`, `ForeignElement`, `DocumentFragment`, `Document` and `HTMLDocument`. `ForeignElement` is the prototype of an SVG or MathML element; it inherits `Element.prototype`, and no global names it. Core builds its handles on these objects and reads no global. |
| `windowTargetId` | `() => string` | The target that names the window in `addEventListener`, `removeEventListener`, `dispatchEvent` and `__inca_targets__`. |
| `signalId` | `(value: unknown) => number \| null` | The id of an `AbortSignal` object, `null` for any other value. It takes one value and throws nothing for it. |
| `createNode` | `(tag: string, data?: string) => [object, number \| null, "template" \| null]` | Allocate a node and return the handle of the new node, as `nodeHandle` gives it. The tags `#text`, `#comment`, `#document` and `#fragment` make a node of that kind and any other tag makes an element of the HTML namespace. `data` is absent, `undefined`, `null` or a string, and a string becomes the data of a `#text` or `#comment` node. Throws for a tag that starts with `#` and is none of the four, and once every id has been used. Throws a `TypeError` for `data` with any other tag. A call that throws makes no node. Freed at the next frame unless inserted or held, see [Retained virtual tree](#retained-virtual-tree). |
| `createElement` | `(localName: string) => [object, number \| null, "template" \| null]` | Allocate an element of the HTML namespace for `localName`, lowered in ASCII, and return the handle of the new node, as `nodeHandle` gives it. Freed at the next frame unless inserted or held, see [Retained virtual tree](#retained-virtual-tree). Throws `InvalidCharacterError` for a name that is no valid element local name. |
| `createElementNS` | `(namespace: string \| null, qualifiedName: string) => [object, number \| null, "template" \| null]` | Allocate an element of `namespace` for `qualifiedName` and return the handle of the new node, as `nodeHandle` gives it. An empty or `null` namespace gives no namespace. The name keeps its case. Freed at the next frame unless inserted or held, see [Retained virtual tree](#retained-virtual-tree). Throws `InvalidCharacterError` for a bad name and `NamespaceError` for a prefix the namespace does not allow. |
| `attributeKey` | `(nodeId: number, name: string) => string` | The key an attribute called `name` has on `nodeId`: ASCII lower case for an HTML element and `name` as given for any other node. Throws a `TypeError` for an unknown node. |
| `appendChild` | `(parentId: number, nodeId: number) => [number \| null, number[]]` | Attach a node at the end of `parentId`'s children. Same as `insertBefore` with no reference. Returns `Placed`. |
| `insertBefore` | `(parentId: number, nodeId: number, refId: number \| null) => [number \| null, number[]]` | Attach a node before `refId`, or at the end if `null` or `undefined`. Returns `Placed`. |
| `removeChild` | `(parentId: number, childId: number) => number[][]` | Detach a child node and return the removed subtrees. An unknown `childId` changes nothing and returns none. Throws `NotFoundError` for a known node that is not a child. Freed at the next frame unless re-inserted or held, see [Retained virtual tree](#retained-virtual-tree). |
| `replaceChild` | `(parentId: number, nodeId: number, childId: number) => [[number \| null, number[]], number[][]]` | Put a node where `childId` was and detach `childId`. Returns `Placed` and the removed subtrees, none when `nodeId` is `childId`. |
| `replaceWithText` | `(nodeId: number, text: string) => [number \| null, number[][]]` | Replace all children of `nodeId` with one new `#text` node holding `text`, or with none for an empty `text`. Returns the id of the new node, or `null` for none, and the removed subtrees. Throws a `TypeError` for a `text` with a lone surrogate and changes nothing. |
| `insertNodes` | `(nodeId: number, place: "append" \| "prepend" \| "before" \| "after" \| "replaceWith" \| "replaceChildren", nodes: (number \| string)[]) => [number[], number[][], [number \| null, number[]]] \| null` | Insert `nodes` at `place` of `nodeId`: `append` and `prepend` into `nodeId`, `before`, `after` and `replaceWith` next to it, `replaceChildren` as its only children. A number names a node, and a string makes a new `#text` node with the string as its data. `before`, `after` and `replaceWith` take the parent of `nodeId` and return `null` without a change for a node without one. Returns the ids of the new text nodes in order, the removed subtrees and `Placed`. A removed node is freed at the next frame unless re-inserted or held, see [Retained virtual tree](#retained-virtual-tree). Throws the errors of the list below the table, and a failure changes nothing and creates no node. |
| `linkedNode` | `(nodeId: number, link: "parent" \| "first" \| "last" \| "previous" \| "next", elementOnly?: boolean) => number \| null` | The id of the parent, first child, last child, previous sibling or next sibling of `nodeId`, or `null` when there is none. With `elementOnly` true, the nearest element in that direction: the parent when it is an element, the first or last element child, the nearest element sibling. Throws a `TypeError` for an unknown node or another `link`. |
| `nodeHandle` | `(nodeId: number) => [object, number \| null, "template" \| null] \| null` | Make the handle of a node: a new instance of the host class `NodeHandle`, or for an HTML `select` of the class whose [options are own indexed properties](#options-of-a-select), on the stored prototype of the interface of the node (`HTMLInputElement` for an HTML `input`, `HTMLTextAreaElement` for an HTML `textarea`, `HTMLFormElement` for an HTML `form`, `HTMLSelectElement` for an HTML `select`, `HTMLOptionElement` for an HTML `option`, `HTMLOptGroupElement` for an HTML `optgroup`, `HTMLElement` for any other HTML element, the foreign element prototype for an SVG or MathML element, `Element` for any other element, `Text`, `Comment`, `DocumentFragment`, `HTMLDocument`), with the own property `__node_id`, which is read-only, hidden and fixed. Returns the handle, the top of the node's tree and `"template"` for an HTML `template`, `null` otherwise. The top is `null` for a connected node, otherwise the id of the top of its tree, the node itself when it has no parent. Makes no entry and no hold. `null` for an unknown node. The natives that make a node (`createNode`, `createElement`, `createElementNS`, `cloneNode` and `splitText`) build the handle of the new node the same way. |
| `windowHandle` | `() => object` | Make the handle of the window: a new instance of the host class `WindowInstance` on the stored prototype of `Window`, with no own property. Makes no entry. |
| `childNodeIds` | `(nodeId: number, elementOnly?: boolean) => number[]` | The ids of the children of `nodeId` in order. With `elementOnly` true, only the element children. Throws a `TypeError` for an unknown node. |
| `childCount` | `(nodeId: number, elementOnly: boolean) => number` | The number of children of `nodeId`. With `elementOnly` true, only the elements. `0` for an unknown node. |
| `childAt` | `(nodeId: number, index: number, elementOnly: boolean) => number \| null` | The id of the child of `nodeId` at `index`. With `elementOnly` true, the index counts only the elements. `null` past the last child and for an unknown node. |
| `namedChild` | `(nodeId: number, name: string) => number \| null` | The id of the first element child of `nodeId` in tree order that has the id `name`, or that is an HTML element with a `name` attribute of `name`. `null` for `""`, for no match and for an unknown node. |
| `childNames` | `(nodeId: number) => string[]` | The supported property names of the element children of `nodeId`: for each child in tree order its id, then its `name` attribute when it is an HTML element, each value once and never `""`. `[]` for an unknown node. |
| `cloneNode` | `(nodeId: number, deep: boolean) => [object, number \| null, "template" \| null]` | Copy a node with its name, attributes, style props and data, and its descendants when `deep` is truthy. A falsy `deep` clones only the node. Returns the handle of the copy of `nodeId`, as `nodeHandle` gives it. The copy of a template has a copy of its content, with the content descendants when `deep` is truthy. The copies have no listeners, focus or scroll offset, and the root copy has no parent. An HTML `input` or `textarea` copy has the typed text of its original. Throws a `TypeError` for an unknown node. |
| `setInnerHtml` | `(nodeId: number, html: string) => number[][]` | Parse `html` in the context of `nodeId` and replace all its children, or the children of its content for a template. Returns the removed subtrees. The old children stay in the host as orphans with their listeners. Throws a `TypeError` for an unknown node. |
| `setOuterHtml` | `(nodeId: number, html: string) => number[][]` | Parse `html` in the context of the parent of `nodeId` and replace the node with the result. Returns the removed subtrees, and none with no change for a node without a parent. Throws `NoModificationAllowedError` for a node whose parent is a document and a `TypeError` for an unknown node. |
| `insertAdjacentHtml` | `(nodeId: number, position: string, html: string) => undefined` | Parse `html` and insert the nodes at `position` (`beforebegin`, `afterbegin`, `beforeend` or `afterend`, matched ignoring ASCII case) of `nodeId`. The context is the container the nodes enter, and `body` for an `html` element. Throws `SyntaxError` for another position, `NoModificationAllowedError` for `beforebegin` or `afterend` on a node without a parent or a node whose parent is a document, and a `TypeError` for an unknown node. |
| `insertMarkup` | `(parentId: number, refId: number \| null, markup: string, namespace: "svg" \| "mathml" \| null) => [number, number] \| null` | Parse `markup` as the content of `namespace` (`null` for HTML) and insert the nodes into `parentId` before `refId`, or last for `null`. Returns the ids of the first and the last inserted node, or `null` when the markup holds no node. Throws `NotFoundError` for a `refId` that is no child of `parentId`, `HierarchyRequestError` for a parent that cannot have children, a `TypeError` for an unknown parent and for another namespace string. |
| `insertCopies` | `(parentId: number, refId: number \| null, firstId: number, lastId: number) => [number, number] \| null` | Insert deep copies of the siblings from `firstId` along the next siblings to `lastId` into `parentId` before `refId`, or last for `null`. The walk stops at the last sibling when it does not reach `lastId`. Returns the ids of the first and the last copy, or `null` with no change when `firstId` is gone or has no next sibling and is not `lastId`. The copies keep the typed text of an `input` or `textarea`. Throws `NotFoundError` for a `refId` that is no child of `parentId`, `HierarchyRequestError` for a parent that cannot have children and a `TypeError` for an unknown parent. |
| `compareNodePosition` | `(nodeId: number, otherId: number) => number` | The position of `otherId` relative to `nodeId` as a bit mask: `1` disconnected, `2` preceding, `4` following, `8` contains, `16` contained by, `32` implementation specific. Equal ids give `0`. Nodes of different trees give `1 \| 32` plus `2` or `4`. Throws a `TypeError` for an unknown node. |
| `rootOf` | `(nodeId: number) => number` | The top of the parent chain of `nodeId`. A connected node gives the document. Throws a `TypeError` for an unknown node. |
| `isEqualNode` | `(nodeId: number, otherId: number) => boolean` | Whether the two subtrees have the same namespace, prefix, local name, data, attributes, style props and children. The typed text of an `input` or `textarea` is not compared. Throws a `TypeError` for an unknown node. |
| `textContent` | `(nodeId: number) => string` | The data of a `#text` or `#comment` node. For any other node, the data of every descendant `#text` node in tree order. Throws a `TypeError` for an unknown node. |
| `setCharacterData` | `(nodeId: number, data: string) => void` | Replace the data of a `#text` or `#comment` node. Throws a `TypeError` for a `data` that is not a string, for an unknown node and for a node that holds no data. |
| `splitText` | `(nodeId: number, offset: number) => [object, number \| null, "template" \| null]` | Cut the data at `offset`: `nodeId` keeps the head and a new `#text` node holds the tail. The new node follows `nodeId` when `nodeId` has a parent, and has none otherwise, so it is freed at the next frame unless held. Returns the handle of the new node, as `nodeHandle` gives it. `offset` converts to an unsigned 32-bit integer. Throws an `IndexSizeError` `DOMException` when `offset` is beyond the data and a `TypeError` for an unknown node and for a node that is no `#text` node. |
| `holdNode` | `(nodeId: number) => void` | Keep `nodeId` and its subtree alive while it has no parent. |
| `releaseNode` | `(nodeId: number) => void` | End the hold. |
| `setAttribute` | `(nodeId: number, key: string, value: string \| number \| boolean) => void` | Set an attribute prop. The `style` key applies the text as declarations, and the stored `style` text derives from the style props. An HTML element folds the name to ASCII lower case and any other node keeps it, as `attributeKey` gives. Throws `InvalidCharacterError` for a name that is empty or holds NUL, ASCII whitespace, `/`, `=` or `>`. |
| `getAttribute` | `(nodeId: number, key: string) => string \| number \| boolean \| null` | Read an attribute prop as stored, or `null` when the key is unset. The `style` text derives from the style props. The name folds as in `setAttribute`. |
| `removeAttribute` | `(nodeId: number, key: string) => void` | Remove an attribute prop. Removing `style` clears the style props. Removing a key that isn't set does nothing. The name folds as in `setAttribute`. |
| `attributeNames` | `(nodeId: number) => string[]` | The keys of the attributes of `nodeId`, in the order they were set. |
| `classList` | `(nodeId: number) => DOMTokenList` | The `DOMTokenList` over the `class` attribute of `nodeId`. |
| `validityState` | `(nodeId: number) => ValidityState` | Create a `ValidityState` over the validity states of `nodeId`, read at each call. A freed node reads `valid`. |
| `selectOptions` | `(selectId: number) => number[]` | The ids of the options of a `select` in list order. `[]` for a freed node. This native and the other natives of a `select` throw a `TypeError` for a node that is no `select`. |
| `selectedOptions` | `(selectId: number) => number[]` | The ids of the selected options of a `select` in list order. `[]` for a freed node. |
| `selectedOptionCount` | `(selectId: number) => number` | How many options of a `select` are selected. 0 for a freed node. |
| `selectedOptionAt` | `(selectId: number, index: number) => number \| null` | The id of the selected option of a `select` at `index` among the selected ones, `null` past the last one and for a freed node. |
| `optionAt` | `(selectId: number, index: number) => number \| null` | The id of the option of a `select` at `index`, `null` past the last one and for a freed node. |
| `namedOption` | `(selectId: number, name: string) => number \| null` | The id of the first option of a `select` whose `id` or `name` is `name`. `null` for `""`, for no match and for a freed node. |
| `setOptionsLength` | `(selectId: number, length: number) => [[number \| null, number[]] \| null, number[][]]` | Append empty options to a `select`, or remove its last ones, until it has `length` options. A `length` above 100000 that would lengthen the list changes nothing and sends a warning. Returns `Placed`, `null` when nothing is inserted, and the removed subtrees. A freed `select` returns `[null, []]`. |
| `setOptionAt` | `(selectId: number, index: number, optionId: number \| null) => [[number \| null, number[]] \| null, number[][]]` | Put an `option` at `index` of the options of a `select`, or remove the option there for `null`. An index past the end pads with empty options first, and at 100000 or more changes nothing and sends a warning. Returns as `setOptionsLength` does. Throws a `TypeError` for another element and `HierarchyRequestError` for an ancestor of the node it would go into. |
| `addOption` | `(selectId: number, elementId: number, before: object \| number \| null) => [[number \| null, number[]] \| null, number[][]]` | Insert an `option` or `optgroup` into a `select` before the element of the handle `before`, before the option at the index `before`, or last for `null`, `undefined` and an index with no option. Returns as `setOptionsLength` does. Throws a `TypeError` for another element, `HierarchyRequestError` for an ancestor of the node it would go into and `NotFoundError` for a `before` element outside the `select`. |
| `removeOptionAt` | `(selectId: number, index: number) => [null, number[][]]` | Remove the option of a `select` at `index`. An index out of range changes nothing. Returns `null` and the removed subtrees. |
| `selectForm` | `(selectId: number) => number \| null` | The id of the form owner of a `select`, `null` without one and for a freed node. |
| `selectLabels` | `(selectId: number) => number[]` | The ids of the `label` elements of a `select`. `[]` for a freed node. |
| `optionForm` | `(optionId: number) => number \| null` | The id of the form owner of the `select` of an `option`, `null` without one and for a freed node. Throws a `TypeError` for a node that is no `option`. |
| `setStyle` | `(nodeId: number, key: string, value: string \| number \| boolean) => void` | Set a style prop. The `style` attribute is derived again. |
| `removeStyle` | `(nodeId: number, key: string) => void` | Remove a style prop so it renders as if never set. Removing a key that isn't set does nothing. The `style` attribute is derived again. |
| `styleOf` | `(nodeId: number) => CSSStyleDeclaration` | Create a `CSSStyleDeclaration` object over the style props of `nodeId`. The element keeps one object for its lifetime. |
| `datasetGet` | `(nodeId: number, key: string) => string \| undefined` | The `data-*` attribute of `key` as text, or `undefined` when the attribute is absent or the key has no attribute name. Never throws for a key. |
| `datasetSet` | `(nodeId: number, key: string, value: string) => void` | Set the `data-*` attribute of `key`. Throws `SyntaxError` for a dash before a lower case letter in `key` and `InvalidCharacterError` for an attribute name that is not valid. |
| `datasetDelete` | `(nodeId: number, key: string) => boolean` | Remove the `data-*` attribute of `key`. Returns `true`, also when nothing was removed. |
| `datasetKeys` | `(nodeId: number) => string[]` | The keys of the `data-*` attributes of `nodeId` in attribute order. An attribute with an upper case letter in its name has no key and is left out. |
| `datasetTarget` | `() => object` | A new plain object whose prototype is `DOMStringMap.prototype`, the target of the `dataset` proxy. |
| `ariaElements` | `(nodeId: number, attribute: string) => number[] \| null` | The ids of the elements that the ARIA attribute `attribute` of `nodeId` refers to, in order. Elements set from script resolve to the descendants of the root of the node and to nothing while the node has no parent. Without them the attribute value names the elements by `id` inside that root. Returns `null` for an absent attribute and a freed node. Throws a `TypeError` for an attribute that refers to no element. |
| `setAriaElements` | `(nodeId: number, attribute: string, ids: number[] \| null) => void` | Keep `ids` as the elements that `attribute` refers to and set the attribute to an empty string, or remove the attribute for `null`. A write to the attribute through `setAttribute` or `removeAttribute` drops the ids. A freed node ignores the call. Throws a `TypeError` for an attribute that refers to no element and for an id that is not a node id. |
| `addEventListener` | `(target: number \| "$window" \| object, event: string, callback: Function, capture?: boolean, passive?: boolean, signal?: object) => number \| null` | Register `callback` for an event and return its id, or `null` when `signal` is an aborted signal, which registers nothing and leaves no table entry. Its id is spent. A node target keeps `callback` weakly, so the caller keeps it alive for as long as the registration should run. A signal object is a valid target, and `signal` removes the registration when it aborts. See [Registering](#registering) and [Tagged targets](#tagged-targets). A `callback` that is not a function throws a `TypeError`. `capture` defaults to `false`. `passive` left out is `true` for `wheel`, `mousewheel`, `touchstart` and `touchmove` on `window`, a document, and the document element and the body element of the target's document, and `false` otherwise. |
| `removeEventListener` | `(target: number \| "$window" \| object, event: string, callbackId: number) => boolean` | Drop one registration and its table entry, and return whether it was there. An unknown node returns `false`. |
| `dispatchEvent` | `(target: number \| "$window" \| object, event: Event) => boolean` | Walk a script-built event over the path of `target` and return `false` when a listener canceled it, see [Dispatching from script](#dispatching-from-script) and [Tagged targets](#tagged-targets). |
| `click` | `(nodeId: number) => void` | Walk an untrusted `click` at `nodeId`, see [Dispatching from script](#dispatching-from-script). |
| `setPointerCapture` | `(nodeId: number, pointerId: number) => void` | Test support only. Make `nodeId` the pending pointer capture while a button is held, see [Pointer events](#pointer-events). Throws `NotFoundError` for a `pointerId` other than 1 and `InvalidStateError` for a node outside the mounted tree or that names no node. |
| `templateContent` | `(nodeId: number) => number \| null` | The id of the content fragment of the template `nodeId`, the same id on every call. `null` for a node that is no template. Throws a `TypeError` for an unknown node. |
| `destroyNode` | `(nodeId: number) => number[]` | Test support only. Free `nodeId` and its subtree, and the content of a template, release the table entries of every `callbackId` registered in it and return the ids. An unknown id returns `[]`. Destroying the document throws. Also drops the hold and the waiting `scrollIntoViewNode` calls of the destroyed nodes. |
| `removeNode` | `(nodeId: number) => number[]` | Detach `nodeId` from its parent (see `removeChild`), hold it (see `holdNode`) and return the ids of `nodeId` and every node below it in pre-order, the content of a template left out. The listeners stay. The nodes stay readable until the host frees them. An unknown id returns `[]`. |
| `closest` | `(nodeId: number, selector: string) => number \| null` | The id of the nearest element at or above `nodeId` that matches. A `#text` node starts at its nearest element ancestor and a `#comment` start gives `null`. Throws a `SyntaxError` for an invalid selector, checked first. An unknown node gives `null`. |
| `querySelector` | `(nodeId: number, selector: string) => number \| null` | The id of the first descendant of `nodeId` that matches the selector list, in document order. `nodeId` is never a result. `:scope` and a top-level `&` are `nodeId`, and the whole tree takes part in the match. The document has no scope element, so `:scope` selects the element of the document. A `#fragment` start finds its descendants, and `:scope` selects no element there, so a selector that starts with `:scope` finds nothing. Text and `#comment` nodes are never results, and a `#text` or `#comment` start finds nothing. Throws a `SyntaxError` for an invalid selector, also for a `#text` or `#comment` start, an unknown node gives `null` after the selector check. |
| `querySelectorAll` | `(nodeId: number, selector: string) => number[]` | The ids of every descendant of `nodeId` that matches, each once, in document order. Follows the rules of `querySelector`; an unknown node gives `[]` after the selector check. |
| `focusNode` | `(nodeId: number, preventScroll?: boolean) => void` | Test support only. Request focus for `nodeId`, next frame. A connected, visible node with a `tabindex` that is not hidden and is no actually disabled element takes it. A link (an `a` with `href`, or an SVG `a` with `href` or `xlink:href`), an `area` with `href`, a `button`, a `select`, a `textarea`, an `iframe`, an `input` that is not hidden and the first `summary` of a `details` default to `0`. Unless `preventScroll` is `true`, the scroll containers above the node then scroll it into view: a node that shows stays put, a node outside the client rectangle of a container centres, and a node that shows partly moves the least vertically and stays put horizontally. A node with no box yet is retried next frame. |
| `activeElement` | `(documentId: number) => number \| null` | The id of the active element of a document node: the focused node of the live document, else its body element, else its document element. A copy has no focused node. `null` for a node that is no document or a document with none of the three. Throws a `TypeError` for an unknown node. |
| `blurNode` | `(nodeId: number) => void` | Test support only. Request that `nodeId` lose focus. Takes effect next frame, and does nothing if `nodeId` is not the focused node by then. |
| `layoutOf` | `(nodeId: number) => [x, y, width, height, border, scrollX, scrollY, gutterWidth, gutterHeight] \| null` | Read the border box of `nodeId` in window pixels as the last drawn frame placed it, with `border` the uniform border width. `scrollX` and `scrollY` are the positive scroll offset the parent applied to that box. `gutterWidth` and `gutterHeight` are the strips the vertical and the horizontal scrollbar reserve inside the border. `null` for a node with no recorded box, for a node that is not connected, whatever the last frame recorded, and for an id that names no node. |
| `scrollOf` | `(nodeId: number) => [left, top, maxLeft, maxTop] \| null` | Read the scroll offset (positive) and its maximum as of the last drawn frame, with the offset clamped to that maximum. `null` for a node whose used `overflow` is `visible` or `clip` on both axes: the document element takes the overflow of the viewport, and a `body` whose overflow goes to the viewport counts as `visible`. Also `null` for a node other than the document element that has `display: none` itself or on an ancestor. |
| `scrollIntoViewNode` | `(nodeId: number, block: string, inline: string) => void` | Scroll every scroll container above `nodeId` until the node shows in its client rectangle, innermost first. `block` is the vertical and `inline` the horizontal alignment: `"start"`, `"center"`, `"end"` or `"nearest"`. `"nearest"` keeps a node that shows in place. A node shorter than the client rectangle aligns the edge that lies outside it, and a longer node aligns its end when its start lies before the rectangle, and its start when its end lies after the rectangle. Uses the boxes of the last drawn frame. A node with no recorded box is retried once on the next frame. |
| `scrollNode` | `(nodeId: number, left: number \| null, top: number \| null) => void` | Set the scroll offset of the axes given, a `null` axis keeps its value. Values below 0 become 0, and the host clamps the upper end at the next frame. A node whose used `overflow` is `visible` or `clip` on both axes ignores the call, and so does a node other than the document element that has `display: none` itself or on an ancestor. |

Shared throw rules, all as a `TypeError` except where noted:

- A malformed `nodeId` or `callbackId` throws, and so
  does a `target` string other than the tag in
  [Tagged targets](#tagged-targets).
- A `capture`, `passive`, `preventScroll` or `elementOnly` that is not a boolean,
  `undefined` or `null` throws.
- `addEventListener` throws a `RangeError` after the last id.
- `setAttribute` and `setStyle` throw for a `value` that is not a string, number or boolean, and
  `setCharacterData` throws for a `data` that is not a string.
- `dispatchEvent` throws for an argument that is not an event of the host.
- A `nodeId`, `parentId`, `childId` or `refId` that names no node
  throws, except in the calls that let go of something, such as `releaseNode`. They ignore it,
  because the host can free a node before the caller lets go of it.
- `classList`, `styleOf`, `datasetGet`, `datasetSet`, `datasetDelete` and `datasetKeys` do not throw
  for a freed `nodeId`. `classList` and `styleOf` return an object that reads empty, `datasetSet`
  still throws for a key that makes an invalid name and writes nothing, and the other calls read
  nothing.
- `scrollIntoViewNode` throws for a `block` or `inline` outside the four
  alignment names.

`dispatchEvent` also throws a `DOMException` named `InvalidStateError` for an
event that is being dispatched.

`appendChild`, `insertBefore` and `replaceChild` validate in this order, and
the first failing check throws. A failure changes nothing.

1. A `parentId`, `nodeId` or reference that names no node throws a `TypeError`.
2. A `#text` or `#comment` parent throws a `HierarchyRequestError`.
3. A `nodeId` that is `parentId` or one of its ancestors throws a
   `HierarchyRequestError`. The template that owns a content is an ancestor of
   the content and of every node in it.
4. A reference (`refId`, or `childId` of `replaceChild`) that is not a child of
   `parentId` throws a `NotFoundError`.
5. A `nodeId` naming a document throws a `HierarchyRequestError`.
6. A document parent takes comments and at most one element, and throws a
   `HierarchyRequestError` for a text node, a fragment with text and a second
   element.

A `refId` equal to `nodeId` stands for the next sibling of `nodeId`.

`insertNodes` checks the whole call before it changes anything. The first failing check throws, and
a failure changes nothing and creates no node.

- `TypeError`: a string with a lone surrogate, a value that is no number or string, a malformed id,
  an unknown place, and a `nodeId` or a node argument that names no node. The first four throw
  also for a node without a parent.
- `RangeError`: fewer free ids than strings.
- `HierarchyRequestError`: a document argument, a `#text` or `#comment` parent, a group that holds
  the parent or one of its ancestors, and a document parent that would hold a text or a second
  element. `replaceChildren` keeps every child that is no argument. With several arguments, a
  fragment contributes its children, so a fragment that is the parent passes.
- `NotFoundError`: for `after`, and for `replaceWith` with the target in the group, a following
  sibling that the call moves out of the parent.

### Parsed markup

The natives `setInnerHtml`, `setOuterHtml` and `insertAdjacentHtml` return no node of the parsed
markup, and `insertMarkup` returns the first and the last. A `style` attribute applies as style
props and its warnings print through the warning sink. An `input` takes the typed text of its
`value` attribute, and a `textarea` the text of its children.

### Token lists

`classList` returns a `DOMTokenList` that holds the node id. The global `DOMTokenList` throws a
`TypeError` when called. The write methods throw a `DOMException` named `SyntaxError` for an empty
token and `InvalidCharacterError` for a token with ASCII whitespace. The host checks every token of
a call before it changes the `class` attribute. The iterators of `keys`, `values` and `entries` are
native class instances too. `forEach` reads the token count once, then reads each token from the
current list and skips a position the list no longer has, so a token that the callback adds is not
visited. The iterators read the live list at every step.

### Event dispatch

The host dispatches native input to the JS callbacks registered for an event
target and event name. A walk is one dispatch of an event along its path.
Payloads and author-facing behaviour are in
[events.md](../docs/reference/events.md).

#### Registering

- `addEventListener` stores the function in the callback table and returns the table id. The ids
  come from the one allocator of the context, see [Timers](#timers), and run from 1 to
  `2^31 - 1`. The call after the last one throws a `RangeError`. Distinct ids stack on one
  `(target, event)`, and `capture` and `passive` belong to the registration.
  An id belongs to one registration, so `removeEventListener` takes the id
  only. A native that drops ids releases their table entries. The test native `destroyNode` also
  returns the ids of a subtree, because the caller still has to free the JS half of its own
  bookkeeping.
- A walk reads each function from the table by id when it reaches the
  registration. An id with no table entry is skipped. A failed
  `addEventListener` (an unknown node, a value that is not a function or
  exhausted ids) stores nothing and takes no id. A call with an aborted `signal` returns `null` and
  leaves no table entry, and its id is spent.
- A registration with a `signal` is linked to it. The abort of the signal removes the registration,
  releases its table entry and reports its id through `__inca_released__` with an empty `nodeIds`,
  before the `abort` event runs. A registration that is removed in another way
  (`removeEventListener`, the free of its node) leaves the list of its signal. A `signal` that is
  no signal of the host throws a `TypeError`.
- A throwing callback is reported, and sibling callbacks still run.
  [FAILURES.md](./FAILURES.md#where-a-failure-is-reported) gives when it is reported.

#### Released nodes

`__inca_released__(nodeIds: number[], callbackIds: number[]) => void` is a
global that core defines read-only on each load, so the latest copy of core
answers. The host looks it up by name on each call and keeps nothing. A missing
global is skipped.

Each frame runs the `requestAnimationFrame` callbacks before its draw. The draw then starts by
running, in order, the focus requests and their transitions, the sweep of nodes with no parent that
are neither the document, held nor the content of a template, the `__inca_released__`
call, the focus reveal and the `scroll` events.

- The host calls `__inca_released__` at most once per frame for the sweep, and also when a signal
  aborts or is collected, with an empty `nodeIds`.
- `nodeIds` holds every freed node, subtrees and the content of a freed template included, and
  `callbackIds` every registration on them, and the registrations that a signal collection
  dropped, with an empty `nodeIds` then. Each id arrives once. Ids that a native
  returned as dropped never pass through it.
- A throw is reported and the frame goes on.

#### Left nodes

`__inca_left__(removedSubtrees: number[][]) => void` is a global that core defines read-only on
each load. The host calls it when a change of its own takes nodes out of
the tree and no native returns them, which the reset of a form does to the children of an
`output`. Core holds each subtree whose top has a handle, as after `removeChild`. A missing global
is skipped. A change that removes no node makes no call.

#### Event targets

`__inca_targets__(ids: (number | "$window")[]) => unknown[]` is a
global that core defines read-only on each load, like `__inca_released__`, so
the latest copy of core answers. The host looks it up by name on each walk and
keeps nothing.

- A walk that reaches a listener calls it once with the path, target first.
  Entry `i` of the result stands for `ids[i]` in `target`,
  `currentTarget` and `composedPath()`.
- An event whose payload names a related node calls it once more with that
  node, for `relatedTarget`.
- `dispatchEvent` calls it whether or not a listener hears the event, except at a signal: the
  walk at a signal does not call it, and the argument type keeps `number | "$window"`.
- When the global is not a function, these fields carry the ids.
- A throw, or a result that is not an array, is reported and the walk runs no listener.
  `dispatchEvent` throws it.
- Core gives the handle of every node the host has, building it when none is live, the `document`
  export for the document node, the `window` export for the value `windowTargetId()` returns, and
  `null` for an id the host no longer has.

#### Options of a select

The handle of an HTML `select` has an own property for each index of its list of options. An
existing index is writable, enumerable and configurable, and its own keys are listed after the
other ones.

- A read calls `__inca_targets__` with the id of the option. When that global is not a function, it
  gives the id.
- A write or a data definition of any array index calls
  `__inca_set_option__(selectId: number, index: number, value: unknown) => void`. Core defines the
  global, and the host looks it up by name on each write. A missing global is skipped, and a throw
  reaches the script.
- A definition of an array index with any other descriptor is refused.
- On a handle that is not extensible, a definition without a value is refused. `Object.freeze` and
  `Object.seal` of a `select` with an option throw a `TypeError` and call no write hook.
- A delete of an existing index is refused.

#### Tagged targets

The value `windowTargetId()` returns names the `window` export in place of a node id in
`addEventListener`, `removeEventListener`, `dispatchEvent` and `__inca_targets__`. On the wire it is
the string `"$window"`.

- Any other string throws a `TypeError`.
- A registration on the tag takes `capture` and `passive` like one on a node,
  and `window` keeps its registrations apart from the nodes'.
- A path runs from the target node through its ancestors to the document,
  then `"$window"`. A node outside the document reaches no `"$window"`. A
  script dispatch at the document reaches `"$window"`, and one at `"$window"`
  stays there.
- A cut node silences `"$window"` for that walk.
- Tags never reach the test native `destroyNode`, the sweep or `__inca_released__`. The
  registrations live in the host and end with it, and the callbacks of the
  tags end with the JS realm.

#### Signal targets

A signal object names the signal as a target in `addEventListener`, `removeEventListener` and
`dispatchEvent`. Its path is the signal alone, so `window` never hears its `abort`. `signalId` gives
its number, or `null` for a value that is no signal.

#### Event object

- A walk passes one object to every listener on the path. The host creates
  it for its own events and a script builds it for the events it dispatches.
  Its fields are getters on the prototype of its kind, and its one own
  property is the getter `isTrusted`, shared by every event.
- `target` is the target the event is fired at, except where Pointer events and
  Keyboard and focus say otherwise. `currentTarget` is the target whose
  listeners run. `target`, `currentTarget`, the entries of `composedPath()`
  and `relatedTarget` carry what [Event targets](#event-targets) gives for
  those nodes. After the walk `currentTarget` is `null`, `eventPhase` is 0,
  `composedPath()` is empty and the stop flags are clear. `defaultPrevented`
  keeps its value.
- `eventId` grows with each event and is shared by all listeners of a walk. Only an event that
  reaches a listener enters the engine, drains jobs and takes a number, and it requests a redraw
  when it changed something a frame reads. One counter serves the whole engine and restarts at 1
  with a new engine.
- `bubbles`, `cancelable` and `composed` are fixed per event name, and are `false` for a name the
  host does not fire. The `timeStamp` origin is fixed once per process.
- The object is an instance of a native class, and its fields live in Rust.
  Events of every kind inherit from `Event.prototype`, which holds
  `stopPropagation`, `stopImmediatePropagation`, `preventDefault`,
  `composedPath`, `initEvent`, the phase constants (also on `Event`), the
  getters of the base fields, `returnValue` and `cancelBubble` (settable,
  ToBoolean), `srcElement` (reads `target`) and the non-enumerable `eventId`.
  A getter or a method called on any other receiver throws a `TypeError`.
- Each kind of event inherits from a prototype of its kind that holds the
  getters of its payload fields. A UI prototype holds `view`, `detail` and
  `which`, and the focus, mouse and keyboard prototypes inherit from it.
  The pointer events, `click`, `auxclick` and `contextmenu` inherit from a
  pointer prototype and `wheel` from a wheel prototype, both children of the
  mouse one. `beforeinput` and `input` inherit from an input prototype and the
  composition events from a composition prototype, both children of the UI
  one. The mouse and keyboard prototypes hold their own `getModifierState`.
  A field getter or `getModifierState` throws a `TypeError` on an event of
  another kind.
  Scroll events and events built with `new Event` inherit from
  `Event.prototype`, events built with `new CustomEvent` from
  `CustomEvent.prototype`, which holds the `detail` getter, and events built
  with another constructor from the prototype of that class.
  - The host computes the payload once, when it creates the event. `which` is `button + 1` on
    `mousedown`, `mouseup`, `click`, `dblclick`, `auxclick` and
    `contextmenu`, the `button` + 1 on every pointer event (0 for a `button`
    of -1), the lowest held button index + 1 on the other mouse events and 0
    with none held, 0 on `wheel`, `keyCode` on key events and 0 on
    focus events. `view` is `null` and `detail` is 0 on key and focus events.
    On `keydown` and `keyup`, `keyCode` comes from the key as printed on the keyboard.
- The Command key on macOS and the Super key elsewhere set `metaKey`, and the Fn key sets no flag.
  `getModifierState` converts its argument to a string and reads `ctrlKey`, `shiftKey`, `altKey` and
  `metaKey` for `Control`, `Shift`, `Alt` and `Meta`. `Accel` reads `metaKey` on macOS and `ctrlKey`
  elsewhere. Any other name gives `false`.

#### Propagation and cancellation

- The capture pass runs the `capture` callbacks from `window` down to the
  target, with `eventPhase` 1 on ancestors and 2 on the target. The bubble
  pass runs the other callbacks from the target up while the event bubbles,
  with `eventPhase` 2 on the target and 3 on ancestors. A non-bubbling event
  runs the capture pass over the whole path and the bubble pass on the target
  only. At the target, capture callbacks run first.
- The path is fixed when the walk starts. Each pass reads a node's listeners
  when it reaches the node, so a listener removed earlier is skipped and one
  added during the node's callbacks skips that pass.
- `stopPropagation()` lets the remaining callbacks of that node in the
  current pass run and gives every later node and pass none. The target's
  capture and bubble callbacks are separate passes, so a stop in the first
  skips the second. `stopImmediatePropagation()` also stops the remaining
  callbacks of that node.
- A stop requested before a walk, through `stopPropagation()`,
  `stopImmediatePropagation()` or `cancelBubble = true`, gives that walk no
  callback. A dispatch that no listener hears clears it too.
- `preventDefault()` in a non-passive callback marks a cancelable event, and
  later listeners read `defaultPrevented` as `true`. `stopPropagation()` works
  in passive callbacks too.

#### Pointer events

- The target of `mousedown`, `mouseup`, `mousemove`, `wheel` and
  `contextmenu` is the deepest container under the pointer, or the document
  element when there is none. While a pointer capture is active, the pointer events and
  `mousedown`, `mouseup`, `mousemove` go to the capturing node.
- A press on a scrollbar (a track, or a thumb that shows) and a move or release over one target
  the scroll container. The press fires `pointerdown` and `mousedown`, the release `pointerup` and
  `mouseup`, and a right press also `contextmenu`. It moves no focus, records no press and fires
  no `click`. The corner between two scrollbars is part of the content.
- An inert node and its subtree stay outside hit testing and hover. An invisible node takes no
  pointer input either, but a visible descendant of it does. The document element keeps the viewport
  scrollbar, drawn and pressable, whatever its `visibility`.
- The host applies one scroll step for each `wheel` after its listeners ran. The step goes to the
  first container under the pointer that is live (connected, displayed, visible or the document
  element, not `hidden`, not inert, `overflow` `scroll` or `auto` on the axis) and can still move.
  It clamps at the end and the remainder goes nowhere. The viewport (the document element) takes the
  step only when no container below it could move before the listeners. A container that scrolls on
  both axes takes the larger delta, and a tie moves along y.
- A canceled `wheel` applies no step and leaves offsets as the listeners left
  them. A script's write stays, and an uncanceled step adds to it.
- Each mouse input fires its events once, and the click events fire after the `mouseup`.
- The host skips the callbacks of `mousedown`, `mouseup`, a mouse `click` and `dblclick` for a
  disabled form control (a `button`, `input`, `select` or `textarea` with `disabled`, or inside a
  `fieldset` with `disabled` outside its first `legend`) and its ancestors. Listeners below it run,
  and a key click always runs.
- `click` fires at the nearest common ancestor of the container pressed with that button and the
  release container. A release with no press of its button fires no `click`, and a press of another
  button keeps the press. Window deactivation clears every press. A release over no container uses
  the document element. The payload carries the release position and modifiers, `button` the
  released button, `buttons` 0, `detail` the click count of the press, pointer source mouse. On
  macOS a left release with Control held completes no `click`.
- `dblclick` fires at the `click` ancestor right after the `click` whose press counts 2, with the
  pointer source cleared. `auxclick` fires there for the release of any non-left button, with the
  `click` payload. The host fires `contextmenu` at the target of a right press, or on macOS a left
  press with Control, right after the `mousedown` input, with `button` 2 and `buttons` 2 (`button` 0
  and `buttons` 1 for Control), `detail` 0, pointer source mouse. It goes to the target of the
  press's `pointerdown`. On macOS a Control+left press and its release arrive as a left press and
  release with Control.
- A pointer move reports the hover at once. During a thumb drag, from the press on the thumb to its
  release, no `pointermove`, `mousemove` or hover report fires and `:hover` stays on the scroll
  container. The release reports the boundary events of the pointer's position. Any other change of
  the containers under the pointer reports once, at the end of the update. Each report compares the
  deepest container under the pointer with the previous one and fires `mouseout` at the old one,
  `mouseleave` on each container left (innermost first), `mouseover` at the new one, `mouseenter`
  on each container entered (outermost first). The `mouseover`/`mouseout` walk starts at the deepest
  container. `relatedTarget` is the new container for `mouseout` and
  `mouseleave` and the old one for `mouseover` and `mouseenter`. The document is the
  outermost container of every path, so the reports reach it. A removed old
  container is skipped and its nearest remaining ancestor counts as the old
  one. A removed root fires no event, and only connected containers count as
  hovered. Position and modifiers are read at the report. The pointer events
  `pointerout`, `pointerleave`, `pointerover` and `pointerenter` fire first, in
  the same order, and the mouse ones follow. While a capture is active the report
  takes the capturing node as the deepest container, and a change of the containers under the
  pointer fires no event. Each report also writes the path of the
  container under the pointer into the tree, and `:hover` rules read it. While a dragged range
  `input` holds the capture, the path is the one of the range.
- Each mouse input fires pointer events. The held buttons change once per `mousedown` or `mouseup`
  input, and a pointer move that reports no button clears them. The first button down fires
  `pointerdown`, the last button up fires `pointerup`, and any other change
  fires `pointermove` with the changed `button`. Each fires before the mouse
  event of the input. `pointermove` fires before `mousemove` and shares its
  movement. A canceled `pointerdown` suppresses `mousedown`, `mousemove` and
  `mouseup` until the `pointerup`, and the press does not focus.
- Pointer capture keeps a pending target and an active one. The bindings change the pending
  target. The
  next pointer input, hover report or release makes it active: it fires
  `lostpointercapture` at the old target, `document` when that node left the
  tree, then `gotpointercapture` at the new one. Both copy the event that
  caused them. The final button release fires `pointerup`, `mouseup`,
  `lostpointercapture`, `click` or `auxclick` (at the `pointerup` target), then
  the boundary events back to the node under the pointer. Deactivating the
  window fires `lostpointercapture` at the active capture target, then clears
  the held buttons, the capture and a canceled `pointerdown`.
- A left press on an enabled range `input` captures the pointer for it, unless a script holds the
  capture or a listener cancels the press. A pointer move that reports no button ends that drag: it
  fires `lostpointercapture`, then `change` when the value differs from the one at the press, then
  the boundary events and the move.

#### Mouse payload

- The payload is `clientX`, `clientY`, `screenX`, `screenY`, `offsetX`, `offsetY`, `x`, `y`,
  `pageX`, `pageY`, `movementX`, `movementY`, `button`, `buttons`, `detail`, `relatedTarget` (`null`
  except on hover events) and the four modifier flags. `x`/`y` and `pageX`/`pageY` equal
  `clientX`/`clientY`, and `screenX`/`screenY` are the window origin plus the client position.
  `offsetX`/`offsetY` are the client position minus the origin and the border of the target's box in
  the last drawn frame. A target with no recorded box gets `clientX`/`clientY`.
- A pointer event adds `pointerId`, `pointerType`, `isPrimary`, `width`, `height` and `pressure`: a
  pointer event is 1, `"mouse"`, true, 1, 1, a mouse `click`, `auxclick` and `contextmenu` is 1,
  `"mouse"`, false, 1, 1, and the click of a key is -1, `""`, false, 1, 1. `pressure` is 0.5 on a
  pointer event when `buttons` is non-zero, else 0. `button` is -1 for a pointer event about no
  button, and `detail` is 0 on every pointer event.
- `click`, `dblclick`, `auxclick` and `contextmenu` keep the `buttons` of their own payload. Other
  mouse events take the held buttons, which every `mousedown` and `mouseup` input updates.
- `movementX`/`movementY` come from raw pointer moves, recorded once per
  window. Only `mousemove` takes them, and every other event holds 0.

#### Keyboard and focus

- The target of `keydown`, `keypress` and `keyup` is the focused node, or the element of the
  document when nothing is focused, else the document.
- Every `keydown` and `keyup` walks whether or not a script listens, and then runs the default
  action of an event left uncanceled. `key` is `"Unidentified"` for an empty key, and a letter with
  Shift held is upper case when the platform gives no typed character.
- `Tab` and `Shift+Tab` move focus, and Control, Alt and Meta cancel the move. The move focuses the
  next or previous node that can take focus in tree order, or blurs at the end of the order. In a
  radio button group the stop is the checked member when it is in the Tab order, else the member
  focused last when it is in the Tab order, else every member in the Tab order. While no node is
  focused, the move starts from the node of the last mouse press or the last focus. When that node
  leaves the tree the start moves to the node before its place. From a node that no longer takes
  focus, the move goes to the nearest node after its place in tree order that can take focus, or
  with none after it to the first.
- Enter clicks a focused enabled `button`, an `input` of type `submit`, `reset`, `button`, `image`,
  `color` or `file`, or a focused link on key down. Enter on a checkbox, a radio button, a range or
  an `input` edited as text runs implicit submission of its form. Space clicks a focused enabled
  `button`, an `input` of those six types, a checkbox or a radio button on key up with any modifier.
  An Enter click, a Space key down, a Space key up or
  the clicked control losing focus clears the pending Space. A control that Space clicks also takes
  one Space click on key up while under a held mouse press. A click, the mouse
  release or that control losing focus ends the hold.
  A key click carries the payload of the click of a key, see [Mouse payload](#mouse-payload),
  and `preventDefault()` in `keydown`, the `keypress` of Enter, or `keyup` of the clicked control
  or link ends it.
- An arrow key on a focused radio button focuses the next or previous member of its group that
  takes focus and clicks it.
- The Menu key (`key` `"ContextMenu"`, also the U+0010 key of a Mac keyboard) and Shift+F10 (not on
  macOS) fire `contextmenu` on `keydown`, unless a listener canceled it. It targets the focused node
  with `clientX`/`clientY` at the center of its recorded box, or the deepest recorded box at (1, 1)
  when nothing is focused. Its payload is mouse pointer source, `button` -1 and `buttons` 0.
- A canceled `keydown`, `keypress` or `keyup` marks its key handled for the platform. A stopped or
  unlistened key stays unhandled. Keybindings run before the walk, so a bound action consumes its
  key before any walk.
- The host fires `keypress` after an uncanceled `keydown`, at the same
  target, when no Control or Meta is held, no composition runs, and the key is
  Enter without Alt or has a printable typed character. Alt may be held on macOS
  only, where Option composes a character. A canceled `keypress` cancels
  the key's default action, except for Space. Enter on a focused link fires no `keypress`.
- A modifier change bubbles `keydown` or `keyup` named `Shift`, `Control`, `Alt` or `Meta`, in that
  order, from the focused node, else the document element, else the document. The host measures the
  change against the modifiers it reads from the window on the first frame and on every activation.
- `focus()` and `blur()` queue and apply in order on the next frame, or at a window deactivation
  that comes first. A request queued by a listener of a focus change applies on the next frame. A
  focus change dispatches `blur`, `focusout`, `focus`, `focusin` in that order, and the
  `focusin`/`focusout` walk has `target` the node. A write of an attribute or of the class list
  re-checks the subtree of the node's parent. A change of `display` or `visibility` and moving or
  removing a node re-check the node's subtree, and a change of the children of a node re-checks that
  node's subtree. A change of the connected `<style>` elements or their text re-checks the document,
  and so does a change of the tree or of the interaction state while a rule with a pseudo-class sets
  `display` or `visibility`. All run before that frame's queued focus requests.
- An uncanceled `mousedown` focuses the nearest node on the target's path that can take focus, and
  blurs the window when there is none. A press on a scrollbar focuses nothing.
- A window activation change dispatches `blur` and `focusout`, or `focus` and
  `focusin`, to the focused node. While the window is inactive a later `blur`
  of that node is held back, and a node focused meanwhile receives `focus` and
  `focusin` on activation. `focus` also fires at `"$window"` before the
  focused node on activation, and `blur` after it on deactivation, whether or
  not a node is focused.

#### Text input

- While a `textarea` or an `input` edited as text is focused, the platform's text input and input
  method read and edit it in UTF-16 code units.
- The default action of an uncanceled `keydown` at a focused `textarea`, or an `input` of a text
  type, `number` or a date or time type, with no composition edits it: the arrows, Home and End
  (Shift extends), Backspace by char and Delete by grapheme, Secondary+A, C, X and V (Secondary is
  Command on macOS and Control elsewhere), the word moves and deletes with the arrows, Backspace and
  Delete (Alt on macOS, Control elsewhere), and undo with Secondary+Z and redo with
  Secondary+Shift+Z, or Control+Y outside macOS. In an input ArrowUp and ArrowDown go to the start
  and the end, except where they [step](#steps) a number. In a textarea Enter inserts a line break,
  ArrowUp, ArrowDown, PageUp and PageDown move across rows, Home and End go to the ends of the row,
  and Command+ArrowUp and ArrowDown on macOS or Control+Home and End elsewhere go to the start and
  the end. Typed characters arrive after the walk, without control characters. An `input` of any
  other type takes no edit key and no typed text. A `range` takes the [step keys](#steps).
- An uncanceled left `mousedown` on a `textarea` or an `input` edited as text puts the caret at the
  nearest stop, and Shift extends the selection. On macOS a Ctrl+click keeps a
  selection it lands in and starts no drag. A move with the left button held
  extends it until the release. Tab into an `input` edited as text selects its text. An `input` of
  another type draws no caret or selection.
- `readonly` and `disabled` stop edits. A `readonly` input still moves its
  selection and copies. With a running composition it applies a selection
  only and leaves the composition open. A script that disables a composing
  input ends it with `compositionend`, then `blur`.
- An edit fires `beforeinput`, applies when no listener canceled it and the
  listeners left the value and the node, then fires `input`. A `beforeinput`
  of `insertCompositionText` is not cancelable. Backspace or
  Delete with nothing to delete and typing into a `readonly` input fire `beforeinput` only. Enter in
  an `input` of a text type or `number` fires `beforeinput`, then the due `change` and implicit
  submission when no listener canceled it. A paste's `beforeinput` carries the clipboard text
  as read and its `input` the inserted text.
- The first mark of a composition fires `compositionstart` with the selected
  text. Each mark fires `compositionupdate`, `beforeinput` and `input`. A
  commit fires the same, then `compositionend`. An empty mark or an unmark
  ends the composition with `compositionend`. Key events carry `isComposing`
  while the focused input composes.
- Each focus transition reaches the inputs before its focus events.
  A blurred input ends its composition, then fires `change` when the user
  edited it since its focus or its last `change` and its value differs from
  the value then. A focused input records its value. Enter and window
  deactivation fire `change` the same way and move the recorded value; on
  deactivation `change` comes before the node's `blur`. A script write is no
  edit and leaves the recorded value.

#### Steps

- The default action of an uncanceled `keydown` steps a focused `number` or `range` `input`, with no
  composition.
- ArrowUp and ArrowDown step a `number` once. Alt+ArrowDown, and both arrows at a `readonly` or
  disabled one, edit the text. A step fires `beforeinput` of `insertText`, then `input`. A value
  that only jumps to a limit fires `input` alone. A listener that cancels `beforeinput` or locks
  the input stops the step. The step overwrites a value that a listener writes.
- The arrows, PageUp, PageDown, Home and End move a `range` that is not disabled, `readonly` or not,
  and fire `input` alone.
- A step that leaves the value fires nothing, and `change` follows as after an edit.

#### Scroll

- `scroll` fires at the start of the draw, in the order [Released nodes](#released-nodes) gives, for
  each container whose clamped offset changed since the last frame and whose `scroll` a listener
  reaches. A script write and a wheel step each fire once.
- A scroll of an element fires at the element and does not bubble, so a listener on the element or
  a capture listener on one of its ancestors reaches it.
- A scroll of the viewport fires at the document and bubbles, so a listener on `window` reaches it.

#### Dispatching from script

- The global constructors `Event`, `CustomEvent`, `UIEvent`, `FocusEvent`,
  `MouseEvent`, `PointerEvent`, `WheelEvent`, `KeyboardEvent`, `InputEvent` and
  `CompositionEvent` build instances of the
  same class with the prototype of their kind, `isTrusted` false and `target`
  `null`. Each needs `new`, a type, and an `init` that is an object, `null` or
  `undefined`. Any other call throws a `TypeError`. Each constructor inherits
  from the constructor of the parent prototype, and `CustomEvent.prototype` from
  `Event.prototype`. The init members convert by their WebIDL type, and a
  non-finite coordinate, delta or size throws a `TypeError`.
- `initEvent()` and `initCustomEvent()` do nothing while the event is
  dispatched. Otherwise they set the type and the two flags, clear the stop
  and cancel flags and `isTrusted`, and keep `composed` and `target`.
- `dispatchEvent` runs the walk in the caller's context, so a listener can
  call it. It sets `target` and `isTrusted`, reads `type` and the flags
  (`bubbles`, `cancelable`, `composed`) from the event and returns the negated
  canceled flag. Other default actions and the job queue belong to the caller. A `MouseEvent` of
  type `click` runs the activation steps of its target: the toggle of a checkbox or radio button and
  its `input` and `change`, the submission or reset of a form and the forwarding of a `label`. The
  walk writes no property of the event object, so a frozen event dispatches
  again.
- `click()` walks a `click` event with the payload of the click of a key and runs the activation
  steps of its target. A `click()` at a node
  whose click is running returns at once, and so does one at a disabled form control.

#### Event table

| Name | Payload |
| --- | --- |
| `click`, `auxclick`, `contextmenu` | mouse + pointer |
| `dblclick`, `mousedown`, `mouseup`, `mousemove` | mouse |
| `mouseenter`, `mouseleave`, `mouseover`, `mouseout` | mouse + `relatedTarget` |
| `pointerdown`, `pointerup`, `pointermove`, `gotpointercapture`, `lostpointercapture` | mouse + pointer |
| `pointerover`, `pointerout`, `pointerenter`, `pointerleave` | mouse + pointer + `relatedTarget` |
| `wheel` | mouse + `deltaX`, `deltaY`, `deltaZ`, `deltaMode` |
| `scroll` | none; every flag is false |
| `focus`, `blur`, `focusin`, `focusout` | `relatedTarget` |
| `keydown`, `keypress`, `keyup` | `key`, `repeat`, `isComposing`, modifier flags; `keypress` also `charCode`, `keyCode` and `which` of the typed character |
| `beforeinput`, `input` | `data`, `inputType`, `isComposing`; the `input` of a checkbox or radio button has none |
| `change` | none |
| `submit` | `submitter` |
| `reset` | none |
| `compositionstart`, `compositionupdate`, `compositionend` | `data` |

`wheel` negates the platform's `deltaX` and `deltaY`, `deltaZ` is 0 and `deltaMode` is 0 or 1.

### Timers

`setTimeout`, `setInterval`, `clearTimeout` and `clearInterval` are globals before the first line of
the bundle runs. The handler and its arguments sit in the callback table, which has one id allocator
for every registration of a context. Ids start at 1 and are never reused. A script reaches neither
the table nor the allocator.

- `AbortSignal.timeout()` starts a timer of this queue with one callback id, so the id `RangeError`
  applies to it. The nesting clamp does not, and the clear functions do not stop it.
- `setTimeout` and `setInterval` refuse a non-function handler with a
  `TypeError`, read `delay` as a 32-bit integer raised to 0 and throw the
  `RangeError` "timer ids are exhausted. restart the app" after the id
  `2^31 - 1`. The timer id is the table id.
- The clear functions are one function. They read the id as a 32-bit integer
  and release the table entry and the queue entry only for an id of a timer a
  script started, so the id of another kind of registration and of a timer
  without a handle stays.
- A due timer calls its handler with `globalThis` as `this` and the stored
  arguments. A one-shot entry leaves the table before the handler runs.
- A timer started in a callback has the callback's nesting level plus 1. A
  timer of level above 6 whose delay is under 4 ms waits 4 ms. The level
  holds while the job queue drains after the callback.
- A turn reads the clock once and runs each timer
  due at that reading in `(due, creation)` order. A repeating timer is queued
  again, at the first point of its schedule (the first due time plus whole
  periods) after that reading, before the handler runs. A timer started
  during the turn waits for the next turn.
- A reload stops the timers of the old bundle when the new bundle takes the window, so no old timer
  fires after that.
- A throw from a handler is reported, see [FAILURES.md](./FAILURES.md#where-a-failure-is-reported).

### Frame callbacks

`requestAnimationFrame` and `cancelAnimationFrame` are globals like the timers. The pending
callbacks keep their registration order. A callback sits in the callback table, so a frame callback
takes an id from the allocator of the timers and listeners.

- `requestAnimationFrame` refuses a non-function with a `TypeError` and
  returns a handle. Handles come from a counter of their own: from 1, step 1
  per request, the `RangeError` "timer ids are exhausted. restart the app"
  after `2^31 - 1`. A table that has no free id throws the same error.
- `cancelAnimationFrame` reads the handle as an unsigned 32-bit integer and
  throws a `TypeError` without an argument. It releases the table entry only
  for a pending handle, so the id of a timer stays.
- A frame moves the pending callbacks into its batch and reads `performance.now()` once. Each
  callback of the batch receives that timestamp. The entry leaves the table before the callback
  runs, and a callback canceled by an earlier one of the batch does not run. The job queue drains
  after each callback. A callback requested during the run waits for the next frame.
- The frame runs the callbacks before its draw, drains the jobs and redraws when one changed
  something a frame reads, so a write of a callback shows in the same frame. No JS runs in a frame
  without a pending callback. A session without a window runs no frame callbacks. A window without
  focus keeps its frame rate.
