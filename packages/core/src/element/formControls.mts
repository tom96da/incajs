// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import type { HTMLCollectionOf, HTMLElement, NodeListOf } from "./types.mts";

/**
 * The validity states of a form control, read live from the control. A flag is the state of the
 * control even when the control is barred from constraint validation, except where the flag says
 * otherwise.
 */
export interface ValidityState {
  /**
   * A required control has no value or selection. It is `false` for a disabled or read-only text
   * control.
   */
  readonly valueMissing: boolean;
  /** The value is not of the `type` of the input. */
  readonly typeMismatch: boolean;
  /** The value does not match the `pattern`. */
  readonly patternMismatch: boolean;
  /** A value the user edited is longer than `maxlength`. */
  readonly tooLong: boolean;
  /** A value the user edited is shorter than `minlength`. */
  readonly tooShort: boolean;
  /** The value is below `min`. */
  readonly rangeUnderflow: boolean;
  /** The value is above `max`. */
  readonly rangeOverflow: boolean;
  /** The value is not on the `step` grid. */
  readonly stepMismatch: boolean;
  /** The text of the control cannot be read as a value. */
  readonly badInput: boolean;
  /** A message set by `setCustomValidity()` is not empty. */
  readonly customError: boolean;
  /** `true` when every other flag is `false`. */
  readonly valid: boolean;
}

/** The handle of an `<input>`. */
export interface HTMLInputElement extends HTMLElement {
  /**
   * The value of the input. Assigning sets the value as a string, and `null` as `""`. The `type`
   * decides what it reads and writes:
   *
   * - a text, number, date, time, Range or Color input holds its text. Line breaks are dropped and
   *   a changed text puts the caret at its end. The `type` sanitizes the value: a Number or date
   *   value that does not parse reads `""`, an Email or URL value is trimmed, and a Color value
   *   becomes `#rrggbb`;
   * - a hidden, submit, image, reset or button input reads and writes the `value` attribute, `""`
   *   without it;
   * - a checkbox or radio input reads and writes the `value` attribute, `"on"` without it;
   * - a file input reads `""`, and assigning any other text throws a `DOMException` named
   *   `InvalidStateError`.
   */
  value: string;
  /** The `value` attribute, `""` without it. Assigning sets the attribute. */
  defaultValue: string;
  /**
   * Whether the input is checked. Only a checkbox or radio input shows it. Assigning fires no
   * event.
   */
  checked: boolean;
  /** Whether the `checked` attribute is present. Assigning adds or removes the attribute. */
  defaultChecked: boolean;
  /**
   * Whether a checkbox is in the indeterminate state. It does not change `checked`, and assigning
   * fires no event.
   */
  indeterminate: boolean;
  /**
   * The `type` attribute in lower case, `"text"` when it is missing or unknown. Assigning sets the
   * attribute.
   */
  type: string;
  /**
   * The offset in UTF-16 code units where the selection starts, or `null` when the `type` of the
   * input has no selection. Assigning moves the start, and pushes the end up to it when the end
   * lies before. The assignment throws a `DOMException` named `InvalidStateError` when the `type`
   * has no selection.
   */
  selectionStart: number | null;
  /**
   * The offset in UTF-16 code units where the selection ends, or `null` when the `type` of the
   * input has no selection. An assignment past the length of the value sets the length, and throws
   * a `DOMException` named `InvalidStateError` when the `type` has no selection.
   */
  selectionEnd: number | null;
  /**
   * The direction of the selection, or `null` when the `type` of the input has no selection. The
   * assignment throws a `DOMException` named `InvalidStateError` when the `type` has no selection.
   */
  selectionDirection: "forward" | "backward" | "none" | null;
  /**
   * Selects the text between two offsets. An `end` at or before `start` puts the caret at `end`,
   * and an offset past the length of the value is the length.
   * @param start - The offset of the first selected code unit.
   * @param end - The offset after the last selected code unit.
   * @param direction - `"forward"`, `"backward"` or `"none"`; any other string sets `"none"`.
   * @throws DOMException named `InvalidStateError` when the `type` of the input has no selection.
   */
  setSelectionRange(start: number, end: number, direction?: string): void;
  /** Selects the whole text. It does nothing when the `type` of the input has no text to select. */
  select(): void;
  /**
   * Replaces the selected text and keeps the selection as `"preserve"` does. It fires no `input`
   * event.
   * @param replacement - The text to insert.
   * @throws DOMException named `InvalidStateError` when the `type` of the input has no selection.
   */
  setRangeText(replacement: string): void;
  /**
   * Replaces the text between two offsets and moves the selection as `selectionMode` says. It
   * fires no `input` event.
   * @param replacement - The text to insert.
   * @param start - The offset where the replaced text starts.
   * @param end - The offset where the replaced text ends.
   * @param selectionMode - Where the selection goes after the replacement. Defaults to
   *   `"preserve"`.
   * @throws DOMException named `IndexSizeError` when `start` is greater than `end`.
   * @throws DOMException named `InvalidStateError` when the `type` of the input has no selection.
   */
  setRangeText(
    replacement: string,
    start: number,
    end: number,
    selectionMode?: SelectionMode,
  ): void;
  /** The validity states of the input. Every read returns the same object. */
  readonly validity: ValidityState;
  /** Whether the input is a candidate for constraint validation. */
  readonly willValidate: boolean;
  /**
   * The custom message when one is set, else an English sentence for the first broken constraint.
   * It is `""` when the input is valid or is no candidate for constraint validation.
   */
  readonly validationMessage: string;
  /**
   * Fires `invalid` at the input when it is a candidate that breaks a constraint.
   * @returns `false` when it is a candidate that breaks a constraint, else `true`.
   */
  checkValidity(): boolean;
  /**
   * Checks as `checkValidity()` does, then focuses the input when it is connected and `invalid`
   * is not canceled. It draws no message bubble.
   * @returns What `checkValidity()` returns.
   */
  reportValidity(): boolean;
  /**
   * Sets a message that makes the input invalid.
   * @param error - The message, or `""` to clear it.
   */
  setCustomValidity(error: string): void;
  /**
   * Raises the value of a number, range, date or time input to a higher step. It fires no `input`
   * or `change`.
   * @param n - The number of steps. Defaults to `1`.
   * @throws DOMException named `InvalidStateError` when the `type` of the input has no step, or
   *   `step` is `any`.
   */
  stepUp(n?: number): void;
  /**
   * Lowers the value of a number, range, date or time input to a lower step. It fires no `input`
   * or `change`.
   * @param n - The number of steps. Defaults to `1`.
   * @throws DOMException named `InvalidStateError` when the `type` of the input has no step, or
   *   `step` is `any`.
   */
  stepDown(n?: number): void;
}

/** What `setRangeText` selects after it replaces the text. */
export type SelectionMode = "select" | "start" | "end" | "preserve";

/** The handle of a `<textarea>`. */
export interface HTMLTextAreaElement extends HTMLElement {
  /**
   * The text of the textarea. Assigning sets the value as a string, and `null` as `""`; line breaks
   * are normalized to LF and a changed text puts the caret at its end.
   */
  value: string;
  /**
   * The text of the child text nodes. Assigning replaces every child with one text node, or with
   * none for `""`, and a textarea that no edit changed shows the new text as its value.
   */
  defaultValue: string;
  /** The length of the value in UTF-16 code units. */
  readonly textLength: number;
  /** `"textarea"`. */
  readonly type: "textarea";
  /**
   * The offset in UTF-16 code units where the selection starts. Assigning moves the start, and
   * pushes the end up to it when the end lies before.
   */
  selectionStart: number;
  /**
   * The offset in UTF-16 code units where the selection ends. An assignment past the length of the
   * value sets the length.
   */
  selectionEnd: number;
  /** The direction of the selection. */
  selectionDirection: "forward" | "backward" | "none";
  /**
   * Selects the text between two offsets. An `end` at or before `start` puts the caret at `end`,
   * and an offset past the length of the value is the length.
   * @param start - The offset of the first selected code unit.
   * @param end - The offset after the last selected code unit.
   * @param direction - `"forward"`, `"backward"` or `"none"`; any other string sets `"none"`.
   */
  setSelectionRange(start: number, end: number, direction?: string): void;
  /** Selects the whole text. */
  select(): void;
  /**
   * Replaces the selected text and keeps the selection as `"preserve"` does. It fires no `input`
   * event.
   * @param replacement - The text to insert.
   */
  setRangeText(replacement: string): void;
  /**
   * Replaces the text between two offsets and moves the selection as `selectionMode` says. It
   * fires no `input` event.
   * @param replacement - The text to insert.
   * @param start - The offset where the replaced text starts.
   * @param end - The offset where the replaced text ends.
   * @param selectionMode - Where the selection goes after the replacement. Defaults to
   *   `"preserve"`.
   * @throws DOMException named `IndexSizeError` when `start` is greater than `end`.
   */
  setRangeText(
    replacement: string,
    start: number,
    end: number,
    selectionMode?: SelectionMode,
  ): void;
  /** The `autocomplete` attribute, as the autofill value the attribute holds, or `""`. */
  autocomplete: string;
  /** The `dirname` attribute. */
  dirName: string;
  /** The `name` attribute. */
  name: string;
  /** The `placeholder` attribute. */
  placeholder: string;
  /** The `wrap` attribute. */
  wrap: string;
  /** Whether the `disabled` attribute is present. */
  disabled: boolean;
  /** Whether the `readonly` attribute is present. */
  readOnly: boolean;
  /** Whether the `required` attribute is present. */
  required: boolean;
  /**
   * The `cols` attribute, `20` when it is missing or not a positive integer. Assigning a value
   * outside 1 to 2147483647 writes `20`.
   */
  cols: number;
  /**
   * The `rows` attribute, `2` when it is missing or not a positive integer. Assigning a value
   * outside 1 to 2147483647 writes `2`.
   */
  rows: number;
  /**
   * The `maxlength` attribute, `-1` when it is missing or not a non-negative integer. Assigning a
   * negative value throws a `DOMException` named `IndexSizeError`.
   */
  maxLength: number;
  /**
   * The `minlength` attribute, `-1` when it is missing or not a non-negative integer. Assigning a
   * negative value throws a `DOMException` named `IndexSizeError`.
   */
  minLength: number;
  /** The validity states of the textarea. Every read returns the same object. */
  readonly validity: ValidityState;
  /** Whether the textarea is a candidate for constraint validation. */
  readonly willValidate: boolean;
  /**
   * The custom message when one is set, else an English sentence for the first broken constraint.
   * It is `""` when the textarea is valid or is no candidate for constraint validation.
   */
  readonly validationMessage: string;
  /**
   * Fires `invalid` at the textarea when it is a candidate that breaks a constraint.
   * @returns `false` when it is a candidate that breaks a constraint, else `true`.
   */
  checkValidity(): boolean;
  /**
   * Checks as `checkValidity()` does, then focuses the textarea when it is connected and `invalid`
   * is not canceled. It draws no message bubble.
   * @returns What `checkValidity()` returns.
   */
  reportValidity(): boolean;
  /**
   * Sets a message that makes the textarea invalid.
   * @param error - The message, or `""` to clear it.
   */
  setCustomValidity(error: string): void;
}

/** The handle of a `<select>`. It draws a popup to choose one option. */
export interface HTMLSelectElement extends HTMLElement {
  /**
   * The option at an index of {@link HTMLSelectElement.options}. Assigning an option puts it
   * there, and `null` removes the option.
   */
  [index: number]: HTMLOptionElement;
  /** `"select-multiple"` with the `multiple` attribute, else `"select-one"`. */
  readonly type: "select-one" | "select-multiple";
  /** The `autocomplete` attribute, as the autofill value the attribute holds, or `""`. */
  autocomplete: string;
  /** Whether the `disabled` attribute is present. */
  disabled: boolean;
  /** Whether the `multiple` attribute is present. */
  multiple: boolean;
  /** The `name` attribute. */
  name: string;
  /** Whether the `required` attribute is present. */
  required: boolean;
  /** The `size` attribute, `0` when it is missing or not a positive integer. */
  size: number;
  /** The options. Every read returns the same live object. */
  readonly options: HTMLOptionsCollection;
  /**
   * The number of options. Assigning appends empty options or removes the last ones. A value
   * above 100000 that would grow the list is ignored.
   */
  length: number;
  /** The selected options. Every read returns the same live object. */
  readonly selectedOptions: HTMLCollectionOf<HTMLOptionElement>;
  /** The index of the first selected option, `-1` with none. Assigning fires no event. */
  selectedIndex: number;
  /**
   * The value of the first selected option, `""` with none. Assigning selects the first option
   * with that value and fires no event.
   */
  value: string;
  /** The `<form>` that owns the select, or `null`. */
  readonly form: HTMLFormElement | null;
  /** The `<label>` elements of the select. Every read returns the same live object. */
  readonly labels: NodeListOf<HTMLElement>;
  /**
   * The option at `index`, or `null` beyond the list.
   * @param index - The position in the options.
   * @returns The option, or `null`.
   */
  item(index: number): HTMLOptionElement | null;
  /**
   * The first option whose `id` or `name` is `name`.
   * @param name - An `id` or `name` attribute value.
   * @returns The option, or `null`.
   */
  namedItem(name: string): HTMLOptionElement | null;
  /**
   * Inserts an option or a group of options.
   * @param element - An `<option>` or `<optgroup>`.
   * @param before - The element or the option index to insert before. Appends by default.
   * @throws TypeError when `element` is no option or group.
   * @throws DOMException named `HierarchyRequestError` when `element` contains the select.
   * @throws DOMException named `NotFoundError` when `before` is an element outside the select.
   */
  add(element: HTMLOptionElement | HTMLOptGroupElement, before?: HTMLElement | number | null): void;
  /** Removes the select from its parent. */
  remove(): void;
  /**
   * Removes the option at `index`, nothing when there is none.
   * @param index - The position in the options.
   */
  remove(index: number): void;
  /** The validity states of the select. Every read returns the same object. */
  readonly validity: ValidityState;
  /** Whether the select is a candidate for constraint validation. */
  readonly willValidate: boolean;
  /**
   * The custom message when one is set, else an English sentence for the first broken constraint.
   * It is `""` when the select is valid or is no candidate for constraint validation.
   */
  readonly validationMessage: string;
  /**
   * Fires `invalid` at the select when it is a candidate that breaks a constraint.
   * @returns `false` when it is a candidate that breaks a constraint, else `true`.
   */
  checkValidity(): boolean;
  /**
   * Checks as `checkValidity()` does, then focuses the select when it is connected and `invalid`
   * is not canceled. It draws no message bubble.
   * @returns What `checkValidity()` returns.
   */
  reportValidity(): boolean;
  /**
   * Sets a message that makes the select invalid.
   * @param error - The message, or `""` to clear it.
   */
  setCustomValidity(error: string): void;
  [Symbol.iterator](): IterableIterator<HTMLOptionElement>;
}

/** The live list of the options of a `<select>`. */
export interface HTMLOptionsCollection extends HTMLCollectionOf<HTMLOptionElement> {
  /** The option at an index. Assigning an option puts it there, and `null` removes the option. */
  [index: number]: HTMLOptionElement;
  /**
   * The number of options. Assigning appends empty options or removes the last ones. A value
   * above 100000 that would grow the list is ignored.
   */
  length: number;
  /** The `selectedIndex` of the select. */
  selectedIndex: number;
  /**
   * Inserts an option or a group of options, as `add()` of the select does.
   * @param element - An `<option>` or `<optgroup>`.
   * @param before - The element or the option index to insert before. Appends by default.
   * @throws TypeError when `element` is no option or group.
   * @throws DOMException named `HierarchyRequestError` when `element` contains the select.
   * @throws DOMException named `NotFoundError` when `before` is an element outside the select.
   */
  add(element: HTMLOptionElement | HTMLOptGroupElement, before?: HTMLElement | number | null): void;
  /**
   * Removes the option at `index`, nothing when there is none.
   * @param index - The position in the options.
   */
  remove(index: number): void;
}

/** The handle of an `<option>`. */
export interface HTMLOptionElement extends HTMLElement {
  /** Whether the `disabled` attribute is present. */
  disabled: boolean;
  /** The `label` attribute, else the text. Assigning sets the attribute. */
  label: string;
  /** Whether the `selected` attribute is present. Assigning adds or removes the attribute. */
  defaultSelected: boolean;
  /** Whether the option is selected. Assigning fires no event. */
  selected: boolean;
  /** The `value` attribute, else the text. Assigning sets the attribute. */
  value: string;
  /** The text with white space collapsed. Assigning replaces the children with one text node. */
  text: string;
  /** The position in the options of its select, `0` outside one. */
  readonly index: number;
  /** The `<form>` that owns the select of the option, or `null`. */
  readonly form: HTMLFormElement | null;
}

/** The handle of an `<optgroup>`. */
export interface HTMLOptGroupElement extends HTMLElement {
  /** Whether the `disabled` attribute is present. */
  disabled: boolean;
  /** The `label` attribute. */
  label: string;
}

/** The handle of a `<form>`. */
export interface HTMLFormElement extends HTMLElement {
  /**
   * Submits the form. It validates, fires `invalid` at each invalid control and, when there is
   * none, `submit` at the form. A form with `novalidate`, or a `submitter` with `formnovalidate`,
   * fires `submit` without validating. Nothing else happens.
   * @param submitter - A submit button of the form. `null` and `undefined` submit from the form.
   * @throws TypeError when `submitter` is no submit button.
   * @throws DOMException named `NotFoundError` when `submitter` belongs to another form.
   */
  requestSubmit(submitter?: HTMLElement | null): void;
  /** Does nothing. */
  submit(): void;
  /**
   * Fires `reset` at the form and, when it is not canceled, returns each control of the form to its
   * default.
   */
  reset(): void;
  /**
   * Fires `invalid` at each control of the form that breaks a constraint.
   * @returns `true` when no control breaks a constraint.
   */
  checkValidity(): boolean;
  /**
   * Checks as `checkValidity()` does, then focuses the first control whose `invalid` was not
   * canceled. It draws no message bubble.
   * @returns What `checkValidity()` returns.
   */
  reportValidity(): boolean;
}
