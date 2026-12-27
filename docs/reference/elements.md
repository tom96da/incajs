---
description: Every style key Incarnative.js renders, how elements and `class` work, and which Vue features this renderer doesn't support yet.
---

<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Elements & Styles

> [!TIP]
> This page describes today's surface. Closing the gap with Vue and DOM web
> standards is an ongoing direction for the project.

## Elements are just boxes

These tags draw a control of their own, described below:

- `"input"`: a text field, a checkbox, a radio button or a range
- `"textarea"`: a multi-line text field
- `"select"`: a box with a popup of options

Every other tag (`<div>`, `<span>`, `<button>`, anything) renders as a generic styled container.
The only default styles are a 1px `auto` outline on an element whose focus is indicated, the
overflow of a `textarea`, the looks of a checkbox, a radio button and a range with their margins
and the look of a `select`, so a `<button>` starts as the same plain box as a `<div>` and `:style`
sets everything.

### `button`

A `button` is a box that also takes keyboard focus.

- Its `tabindex` is 0 by default, so it takes focus on its own. An explicit
  `tabindex` overrides that.
- `Enter` and `Space` click it from the keyboard.

```vue
<template>
  <button
    :style="{ width: 80, height: 32, backgroundColor: '#2266ff' }"
    :disabled="saving"
    @click="save"
  >
    Save
  </button>
</template>
```

### `input`

An `input` is a one-line text field, or for `type` `checkbox`, `radio` and `range` a drawn control.

- Every `type` but `checkbox`, `radio` and `range` renders as a text field. Only the text types,
  `number` and the date and time types are edited as text; the other types draw their value and take
  no typed or pasted text. `type="password"` is drawn as one bullet for each UTF-16 code unit, and a
  copy or a cut does nothing.
- A date, month, week or local date and time past 275760-09-13 is no value.
- A `number` draws no spin buttons. A `range` draws no tick marks from `list` and no vertical
  slider.
- A text field and a checkbox or radio button with `appearance: "none"` have no default size.
  Without a height in `:style` a text field is one line of its `fontSize` tall, and its width comes
  from `:style`. The text line sits at the top of the box.
- A checkbox, a radio button and a range draw their control. `accentColor: "auto"` is a fixed blue.
- With `appearance: "none"` a checkbox or radio button draws only its own style, with no check mark
  and no dot. `background-image` and `url()` are not supported, so a `:checked` rule styles the box
  with colors and borders.
- An arrow key that moves to another radio button fires the `blur` and `focus` of the move after
  the `click` of that button.
- `valueAsNumber` and `valueAsDate` are missing. Read and write `value`.
- The caret is a 1px bar in the text color and does not blink. The selection
  is a fixed light blue, and the `placeholder` shows in the text color at half
  opacity.
- Cmd+Left, Cmd+Right, Cmd+Backspace, Ctrl+A and Ctrl+E on macOS, and a
  double-click word selection are unsupported.
- `maxLength` and `size` are missing.

A form submission fires `invalid` and `submit` and nothing more: it builds no `FormData`, navigates
nowhere, and `submit()` does nothing. Handle `submit` to act on it.

### `textarea`

A `textarea` is a multi-line text field.

- Its overflow is `auto` when `:style` sets none or `visible`.
- The text always wraps at the width of the box, also with `wrap="off"`.
- The box has no grip to resize it.
- The form members are missing:
  - `form`
  - `labels`

`reportValidity()` and a form submission blocked by an invalid control draw no message bubble.
`validationMessage` is English and not localized.

These elements have no validation members:

- `button`
- `fieldset`
- `output`
- `object`

### `select`

A `select` is a box with a popup of options.

- `multiple` and a `size` above 1 are read, but the `select` draws the same popup, and the user
  chooses one option.
- With `appearance: "none"` the box draws only its own style and the label, with no arrow. A press
  still opens the popup.
- These members are missing:
  - `showPicker()`
  - `new Option()`

### `label`

The control a `label` focuses takes the focus when the window next draws, after the `click` it
receives.

### `form`

- `elements`, `length` and the named access are missing.
- `method="dialog"` closes nothing.

### `details`

- A click on a `summary` does not open or close its `details`.

### `style`

A `style` element applies its rules to every element of the app and is never
drawn. You can also render one with `h("style", css)` or `<component is="style">`.

- The declarations take the keys and values of `:style`. The host drops any
  other declaration, see [Why does a rule of my stylesheet have no
  effect?](../guide/troubleshooting#why-does-a-rule-of-my-stylesheet-have-no-effect).
- `!important` is read as a normal declaration, so an inline value still wins.
- `@media` and the other at-rules, including an `@import` that the build did not
  resolve, have no effect.
- Native CSS nesting, custom properties, `var()` and `url()` values have no
  effect.
- `v-bind()` in a `<style>` block throws `ReferenceError: MutationObserver is not defined` when
  the app mounts.
- The `media`, `type` and `disabled` attributes are ignored.
- The host draws a look for `:hover` and `:active` on a range only.
- `:hover` and `:active` change only while the app has an event listener, a
  focusable element or a rule that names them.

### Accessibility

`role` and the `aria-*` attributes reach assistive technology on macOS and Linux, and none on
Windows. `ariaNotify()` is missing.

- SVG and MathML elements take a role only from their `role` attribute. An SVG element takes no
  name from a child `title`.
- `aria-relevant` has no effect.
- In a name computed from content, an element whose `display` is block-level is set apart by a
  space, and so is an `img` that is neither hidden nor of the role `none`. An embedded control, a
  text box, combo box, list box or range, is set apart too, whatever its `display`. Any other
  element, one without a `display` included, joins its text without one.
- A `details` without a `summary` has no default summary and no name from one.
- The default names of an `input` in the Submit, Reset and Image Button states are always English.

These ARIA attributes reach no assistive technology:

- `aria-autocomplete`
- `aria-braillelabel`
- `aria-brailleroledescription`
- `aria-colcount`
- `aria-colindex`
- `aria-colindextext`
- `aria-colspan`
- `aria-controls`
- `aria-details`
- `aria-dropeffect`
- `aria-errormessage`
- `aria-flowto`
- `aria-grabbed`
- `aria-keyshortcuts`
- `aria-multiline`
- `aria-posinset`
- `aria-roledescription`
- `aria-rowcount`
- `aria-rowindex`
- `aria-rowindextext`
- `aria-rowspan`
- `aria-setsize`
- `aria-sort`

## Recognized style keys

`:style` takes an object or a string. Only the keys below are read.

An object gives each key its own accepted value shapes. A value of the wrong
shape sets the property to its default, even when the key held a valid value
before. An unrecognized key has no effect. Removing a key, or setting it to
`null` or `undefined`, restores that property to its default.

The host prints a warning line on stderr the first time an element sets an
unrecognized key or a value of a shape the host does not support. An empty
string `''` on a known key prints no warning.

A string is a list of CSS declarations, such as `"gap: 8px; color: #f00"`. Its
property names are the keys of the table in kebab-case, such as
`flex-direction`, and its values are the values of the table. The host drops
any other declaration. A string replaces every property set before. `null` or
`undefined` clears every property set before.

A px size is a number or a string such as `"10px"`. A string that reads as
zero, such as `"0"` or `"0.0"`, also works. Other units are not supported.
`opacity`, `flexGrow` and `flexShrink` also take a decimal string such as `"0.5"`. `opacity` also
takes a percentage such as `"50%"`. A key that starts with `-` is unknown, except
`-webkit-appearance`, which sets `appearance`.

| Key | Value | Notes |
| --- | --- | --- |
| `display` | `"flex"` \| `"block"` \| `"grid"` \| `"none"` | |
| `visibility` | `"visible"` \| `"hidden"` \| `"collapse"` | `"collapse"` hides like `"hidden"`, and a collapsed flex item keeps its space |
| `flexDirection` | `"row"` \| `"column"` \| `"row-reverse"` \| `"column-reverse"` | |
| `justifyContent` | `"start"` \| `"end"` \| `"flex-start"` \| `"flex-end"` \| `"center"` \| `"stretch"` | main-axis alignment |
| `alignItems` | `"start"` \| `"end"` \| `"flex-start"` \| `"flex-end"` \| `"center"` \| `"stretch"` | cross-axis alignment |
| `gap` | px size (`>= 0`) | applied on both axes |
| `width` | px size (`>= 0`) \| `"auto"` | |
| `height` | px size (`>= 0`) \| `"auto"` | |
| `borderWidth` | px size (`>= 0`) | applied to all four sides |
| `backgroundColor` | color (below) | fill |
| `borderColor` | color (below) | |
| `borderRadius` | px size (`>= 0`) | applied to all four corners |
| `color` | color (below) | cascades to descendant text leaves |
| `fontSize` | px size (`>= 0`) | cascades to descendant text leaves; a size above `2048px` applies as `2048px` |
| `overflow` / `overflowX` / `overflowY` | `"visible"` \| `"hidden"` \| `"clip"` \| `"scroll"` \| `"auto"`; `overflow` also takes two of them, x then y | `"hidden"` clips and script can scroll it; `"scroll"` and `"auto"` also scroll with the wheel; `overflowX`/`overflowY` win over `overflow` |
| `padding` / `paddingX` / `paddingY` / `paddingTop` / `paddingRight` / `paddingBottom` / `paddingLeft` | px size (`>= 0`) | a negative, `NaN` or infinite number is ignored |
| `margin` / `marginX` / `marginY` / `marginTop` / `marginRight` / `marginBottom` / `marginLeft` | px size (negative allowed) \| `"auto"` | |
| `flexGrow` / `flexShrink` | number or decimal string (`>= 0`) | |
| `opacity` | number, decimal string or percentage (`0` to `1`, `0%` to `100%`) | clamped; `NaN` and infinity are ignored; applies to descendants too |
| `appearance` | `"none"` \| `"auto"` \| `"base"` \| `"base-select"` \| `"checkbox"` \| `"radio"` \| the other compatibility keywords | read by a checkbox, a radio button, a range and a `select`; `"none"` removes the control of a checkbox or radio button, the native frame, background and arrow of a `select` and the track of a range, whose thumb stays |
| `accentColor` | `"auto"` or a color (below) | inherited; colors a checked checkbox or radio button and the filled part and thumb of a range |
| `minWidth` / `minHeight` / `maxWidth` / `maxHeight` | px size (`>= 0`) \| `"auto"` | `"auto"` is the default limit: none for the `max` keys, the content size for a flex item's `min` keys |
| `outlineStyle` | `"none"` \| `"auto"` \| `"solid"` \| `"dashed"` | |
| `outlineWidth` | px size (`>= 0`) | |
| `outlineColor` | `"auto"` or a color (below) | `auto` is the text color |
| `outlineOffset` | px size (negative allowed) | |
| `outline` | a px size, a style and a color, each optional, in any order | the three longhands win when set after it |

A length above `33554428px` and a flex factor above `1e18` apply at that value and read back as it,
as a text (`1e999px`, `99999999px`, `1e19`) or as a number: `33554428px` for a length,
`-33554428px` for a margin, `1000000000000000000` for `flexGrow` and `flexShrink`. An `opacity`
text beyond the largest number reads back `3.4028234663852886e+38`, and a JS number above it reads
back as written.

For `padding` and `margin`, a side key beats its axis key (`paddingX` for left
and right, `paddingY` for top and bottom), and an axis key beats the
shorthand. A value of the wrong shape counts as unset and the next key
applies.

`"auto"` draws its scrollbar over the content and reserves no width. The scrollbar has no arrow
buttons, and a click on the track does not scroll. An overlay scrollbar hides without a fade.
`scrollbarWidth` and `scrollbarColor` are not supported, and their keys are ignored.

`position` and `zIndex` are not supported, and their keys are ignored.

### Color format

`backgroundColor`, `borderColor`, `color` and `accentColor` each take a numeric `0xRRGGBB`
literal, e.g. `0xff0000`, or a string of the CSS
[`<color>`](https://developer.mozilla.org/en-US/docs/Web/CSS/color_value) type.

A number must lie from `0` to `0xffffff`. Other notations, such as color names,
`hsl()` and `currentcolor`, are not supported. `rgb()` does not take `none`,
`calc()` or `var()`, and percentage channels need whitespace between them.

## Template refs

A template `ref` is an element handle. Its members behave as described for
[`Element`](https://developer.mozilla.org/en-US/docs/Web/API/Element) and
[`HTMLElement`](https://developer.mozilla.org/en-US/docs/Web/API/HTMLElement),
with the differences below.

- A box read returns the box of the last drawn frame, so `onMounted` reads
  zeros.
- `offsetParent` is the parent element, or `null` when the node or its parent
  has no box.
- A scroll write is stored at once. A read clamps it to the maximum of the
  last drawn frame, so a write beyond that maximum, or one made before the
  first draw, reads smaller until the next frame.
- `scrollWidth` and `scrollHeight` of an element whose used overflow is `"visible"` or `"clip"`
  equal its client size.
- The scroll range of an element whose used overflow is `"hidden"`, `"scroll"` or `"auto"` leaves
  out the end margins of its children and content that overflows a child. `html` uses the
  overflow of the viewport, and a `body` whose overflow goes to the viewport uses `"visible"`.
- `html` has the size of the window. Its border and padding stay in place while the content
  scrolls.
- Every scroll applies at once, whatever `behavior` says.
- `focus()` and `scrollIntoView()` on a node that has no box yet scroll when
  the next frame draws it.
- Only `pointerId` 1 is accepted by `setPointerCapture()`,
  `releasePointerCapture()` and `hasPointerCapture()`.
- A node of a removed subtree, of one never inserted, of a fragment or of a copy made by
  `cloneNode()` is freed with that subtree once the script holds no reference to the top of the
  subtree. Its links then read `null`. `before()`, `after()`, `replaceWith()` and `remove()` on it
  do nothing. Inserting it, or using it as a parent, throws a `TypeError`, and using it as the
  anchor throws a `NotFoundError`.
- `append()`, `prepend()`, `before()`, `after()`, `replaceWith()` and `replaceChildren()` change
  nothing when they throw, also when they get several nodes.
- One run of the app can create 2^32 - 3 nodes in total. A template counts as two, and a removed
  node still counts. After that, every call that creates a node throws a `TypeError`.
- `classList` has no index properties. `classList[0]` is `undefined`, and no index shows up when
  you list the keys of the object or serialize it to JSON. Read a token with `item()` or iterate
  over the list.
- These iteration functions of `classList` are the host's own functions. They differ from the
  `Array.prototype` functions. Their iterators have a different prototype from the one of
  `[].values()`. The tag of such an iterator reads `Array Iterator`.
  - `values()`
  - `keys()`
  - `entries()`
  - `forEach()`
  - `[Symbol.iterator]`
- The `className` of an SVG element is a string, and assigning to it writes the `class` attribute.
- These constructors throw a `TypeError`. Create nodes with the methods of `document`.
  - `new EventTarget()`
  - `new Text()`
  - `new Comment()`
  - `new DocumentFragment()`
- An element of the HTML namespace is an instance of `HTMLElement` whatever its tag. These tags
  also have an interface of their own:
  - `input` (`HTMLInputElement`)
  - `textarea` (`HTMLTextAreaElement`)
  - `form` (`HTMLFormElement`)
  - `select` (`HTMLSelectElement`)
  - `option` (`HTMLOptionElement`)
  - `optgroup` (`HTMLOptGroupElement`)
- The interfaces of the other single tags are missing, for example:
  - `HTMLButtonElement`
  - `HTMLUnknownElement`
- An element of the SVG or MathML namespace is an instance of `Element`. These interfaces
  are missing:
  - `SVGElement`
  - `MathMLElement`
- `document` and a fragment have no `getElementById()`.
- `document.body` cannot be assigned.
- A `head` element is never drawn, whatever its style.
- The nodes of a copy of `document`, and the nodes its creation methods make, read `document` as
  their `ownerDocument`.
- The methods below store U+FFFD for each half of a surrogate pair they split:
  - `splitText()`
  - `substringData()`, `insertData()`, `deleteData()`, `replaceData()`
- A string with a lone surrogate that a member writes into the document, as text data or as an
  attribute value, throws a `TypeError`.
- The objects these members return are not instances of the standard classes,
  so `instanceof` against the class name is `false`:
  - `children` (`HTMLCollection`)
  - `childNodes` (`NodeList`)
  - `attributes` (`NamedNodeMap`)
  - the items of `attributes` (`Attr`)
  - `querySelectorAll()` (`NodeList`)
  - `selectedOptions` of a `select` (`HTMLCollection`)
  - `labels` of a `select` (`NodeList`)
- The `HTMLOptionsCollection` interface, the class of `options` on a `select`, is missing.
- The pseudo-class rules below hold for these methods:
  - `closest()`
  - `matches()`
  - `querySelector()`
  - `querySelectorAll()`

  They accept the pseudo-classes below and never match them, so `:not(:link)` matches
  every element.
  - `:target`
  - `:visited`
  - `:link`
  - `:any-link`
  - `:autofill` and `:-webkit-autofill`
  - `:-webkit-any-link`
  - `:fullscreen` and `:-webkit-full-screen`
  - `:modal`
  - `:popover-open`
  - `:picture-in-picture`

  `:lang()` and `:state()` never match. `:dir(ltr)` matches every
  element and any other `:dir()` value never matches.
- These members of `attributes` are missing:
  - `setNamedItem()` and `removeNamedItem()`
  - `getNamedItemNS()`, `setNamedItemNS()` and `removeNamedItemNS()`
- An `Attr` has no `Node` members.
- Attributes have no namespace. `xlink:href` is an attribute named `xlink:href`.
  `Attr.namespaceURI` and `Attr.prefix` read `null`, and the `NS` attribute methods
  are missing.
- An `<svg>` that a Vue template creates is an element of the HTML namespace:
  `namespaceURI` reads the HTML namespace, `tagName` reads `SVG` and attribute names
  such as `viewBox` are lower case.

### `style` and `dataset`

- `style` reads and writes the keys of [Recognized style keys](#recognized-style-keys) and these
  host-only keys:
  - `textColor`
  - `textSize`
  - `cornerRadius`
- A name that `setProperty()` does not know, and a value the host cannot read such as a number
  without a unit, print a warning and change nothing.
- `!important` is dropped. `getPropertyPriority()` returns an empty string.
- A shorthand key is stored as written. Reading a longhand does not take the shorthand's value, and
  a longhand wins over its shorthand whatever the order.
- `style` has no indexed access and is not iterable. These members read the declarations:
  - `item()`
  - `length`
- `getAttribute("style")` returns the declarations the host applied, in
  serialized form, also before any write. Declarations the host dropped are not
  in it. An attribute selector and `isEqualNode()` read that text. The attribute
  is created by the first declaration written, so `a`, `style.width`, `b` lists
  `a, style, b`.

### Parsed HTML

- A `style` attribute in parsed markup applies the declarations that
  [`:style`](#recognized-style-keys) knows and warns about the others. The
  attribute reads back the applied declarations.
- An `on*` attribute stays a plain attribute and registers no listener.

## Vue features that don't work yet

These Vue features read DOM members the host lacks and throw a `TypeError` when they run:

- **`<Transition>`** and **`<TransitionGroup>`** read `window.getComputedStyle` on each enter and
  leave, and the element keeps its transition classes. After each update `<TransitionGroup>` leaves
  a copy of an element in its list.

Event modifiers such as `.stop`, `.once` and `@keydown.enter` are documented
in [Events: Event modifiers](./events#event-modifiers).

## Bootstrapping: `src/main.ts`

Incarnative.js wraps `src/App.vue` in a synthesized entry equivalent to the
one below. Write `src/main.ts` yourself for full control over bootstrapping.
The [`entry`](./configuration#entry) setting lists the files Incarnative.js
looks for.

```ts [src/main.ts]
import { createIncaApp } from "incajs/vue";
import App from "./App.vue";

createIncaApp(App).mount();
```

`createIncaApp(rootComponent, rootProps?)` creates a Vue `App`. `mount()` with no argument mounts
into the `div` with `id="app"` that `createIncaApp` adds to `body`. `mount()` keeps the children
the container already has and sets no `data-v-app` attribute. Otherwise it behaves exactly like
Vue's own `App` (`use`, `mixin`, `component`, `directive`, `unmount`, ...).
