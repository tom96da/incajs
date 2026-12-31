// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import type {
  HTMLOptGroupElement as HTMLOptGroupElementType,
  HTMLOptionElement as HTMLOptionElementType,
  HTMLOptionsCollection as HTMLOptionsCollectionType,
  HTMLSelectElement as HTMLSelectElementType,
} from "incajs";

declare global {
  interface HTMLSelectElement extends HTMLSelectElementType {}
  interface HTMLOptionElement extends HTMLOptionElementType {}
  interface HTMLOptGroupElement extends HTMLOptGroupElementType {}
  // A script reads the collection from a `select`, and no interface object names it.
  interface HTMLOptionsCollection extends HTMLOptionsCollectionType {}

  /** The interface object of `select` elements, which a script cannot construct. */
  var HTMLSelectElement: {
    readonly prototype: (typeof HTMLElement)["prototype"] &
      Pick<
        HTMLSelectElement,
        | "type"
        | "autocomplete"
        | "disabled"
        | "multiple"
        | "name"
        | "required"
        | "size"
        | "length"
        | "selectedIndex"
        | "value"
        | "willValidate"
        | "validationMessage"
        | "checkValidity"
        | "reportValidity"
        | "setCustomValidity"
      >;
    [Symbol.hasInstance](value: unknown): value is HTMLSelectElement;
  };

  /** The interface object of `option` elements, which a script cannot construct. */
  var HTMLOptionElement: {
    readonly prototype: (typeof HTMLElement)["prototype"] &
      Pick<
        HTMLOptionElement,
        "disabled" | "label" | "defaultSelected" | "selected" | "value" | "text" | "index"
      >;
    [Symbol.hasInstance](value: unknown): value is HTMLOptionElement;
  };

  /** The interface object of `optgroup` elements, which a script cannot construct. */
  var HTMLOptGroupElement: {
    readonly prototype: (typeof HTMLElement)["prototype"] &
      Pick<HTMLOptGroupElement, "disabled" | "label">;
    [Symbol.hasInstance](value: unknown): value is HTMLOptGroupElement;
  };
}

export {};
