// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

// The renderer's value exports live in `rendererCore.mts`.

export { document } from "./document.mts";
export { window } from "./window.mts";
export type { DOMRect, DOMRectReadOnly } from "./element/geometry.mts";
export type {
  CharacterData,
  ChildNode,
  Node,
  NonDocumentTypeChildNode,
  ParentNode,
} from "./element/nodeTypes.mts";
export type {
  Attr,
  Comment,
  ARIAMixin,
  CSSStyleDeclaration,
  DocumentFragment,
  DOMStringMap,
  DOMTokenList,
  Element,
  HTMLCollectionOf,
  HTMLElement,
  HTMLFormElement,
  HTMLInputElement,
  HTMLTemplateElement,
  HTMLTextAreaElement,
  NamedNodeMap,
  NodeListOf,
  ScrollBehavior,
  ScrollIntoViewOptions,
  ScrollOptions,
  ScrollToOptions,
  SelectionMode,
  Text,
  ValidityState,
} from "./element/types.mts";
export type {
  AddEventListenerOptions,
  AttributeValue,
  CallbackId,
  CompositionEvent,
  CustomEvent,
  CustomEventInit,
  Document,
  Event,
  EventInit,
  EventListener,
  EventListenerObject,
  EventListenerOptions,
  EventListenerOrEventListenerObject,
  EventTarget,
  FocusEvent,
  GlobalEventHandlersEventMap,
  HTMLElementTagNameMap,
  InputEvent,
  KeyboardEvent,
  MouseEvent,
  NodeId,
  PointerEvent,
  Px,
  ScrollLogicalPosition,
  StyleProps,
  SubmitEvent,
  SubmitEventInit,
  TagName,
  UIEvent,
  WheelEvent,
  Window,
} from "./types.mts";
