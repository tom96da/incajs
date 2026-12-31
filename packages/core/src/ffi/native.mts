// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import type { CSSStyleDeclaration, DOMTokenList, ValidityState } from "../element/types.mts";
import type { EventLike } from "../types.mts";
import type {
  AttributeValue,
  CallbackId,
  EventTargetId,
  HookTarget,
  HostCallback,
  InsertionPlace,
  InterfacePrototypes,
  MarkupNamespace,
  NodeBox,
  NodeHandleResult,
  NodeId,
  NodeLink,
  NodeRange,
  NodeScroll,
  OptionsEdit,
  Placed,
  RemovedSubtrees,
  ScrollLogicalPosition,
  SignalTarget,
  WindowTargetId,
} from "./types.mts";

/** The host-injected object whose members the package calls. Not part of the public surface. */
interface NativeBindings {
  /**
   * Returns the id of the document node. The host allocates it with the tree and it names the same
   * node for the engine's lifetime.
   * @returns the document node's id
   */
  documentNodeId(): NodeId;
  /**
   * Returns the id of the `head` element of a document.
   * @param documentId - the id of a document node, the live one or a copy
   * @returns the id, or `null` for a node that is no document or a document without one
   * @throws TypeError when `documentId` names no node
   */
  headElement(documentId: NodeId): NodeId | null;
  /**
   * Returns the id of the body element of a document: its first `body` or `frameset` under `html`.
   * @param documentId - the id of a document node, the live one or a copy
   * @returns the id, or `null` for a node that is no document or a document without one
   * @throws TypeError when `documentId` names no node
   */
  bodyElement(documentId: NodeId): NodeId | null;
  /**
   * Returns the prototypes of the interfaces that the host defines.
   * @returns a new object at each call, with no prototype, that holds each prototype under the
   *   name of its interface
   */
  interfacePrototypes(): InterfacePrototypes;
  /**
   * Allocates a new node of kind `tag` in the native tree. The node starts out
   * detached. Attach it with
   * {@link NativeBindings.appendChild}/{@link NativeBindings.insertBefore}. The host
   * frees the node at the start of the next frame unless it is inserted or held
   * with {@link NativeBindings.holdNode} by then.
   * @param tag - the node's element kind
   * @param data - the data of a `#text` or `#comment` node
   * @returns the handle of the new node, as {@link NativeBindings.nodeHandle} gives it
   * @throws {TypeError} when `data` is given for any other tag
   */
  createNode(tag: string, data?: string): NodeHandleResult;
  /**
   * Allocates a new element in the native tree, as {@link NativeBindings.createNode} does for a
   * tag, after the host checks that `localName` is a valid element name and lowers its ASCII upper
   * case.
   * @param localName - the element name
   * @returns the handle of the new element, as {@link NativeBindings.nodeHandle} gives it
   * @throws {DOMException} `InvalidCharacterError` when `localName` is not a valid element name
   */
  createElement(localName: string): NodeHandleResult;
  /**
   * Allocates a new element in the native tree with a namespace, as
   * {@link NativeBindings.createElement} does for the HTML namespace. The host validates and splits
   * `qualifiedName`; JS converts the arguments.
   * @param namespace - the namespace, or `null` for none
   * @param qualifiedName - the element name, with an optional prefix
   * @returns the handle of the new element, as {@link NativeBindings.nodeHandle} gives it
   * @throws {DOMException} `InvalidCharacterError` when a part of the name is not valid, and
   *   `NamespaceError` when the prefix and the namespace do not fit
   */
  createElementNS(namespace: string | null, qualifiedName: string): NodeHandleResult;
  /**
   * Returns the key that the attribute `name` has on `nodeId`: the name in lower case for an HTML
   * element, and unchanged for any other element.
   * @param nodeId - the node to read
   * @param name - the attribute name
   * @returns the key
   * @throws {TypeError} when `nodeId` names no node
   */
  attributeKey(nodeId: NodeId, name: string): string;
  /**
   * Attaches `nodeId` as the last child of `parentId`. A thin wrapper over
   * {@link NativeBindings.insertBefore} with no anchor.
   * @param parentId - the container to attach to
   * @param nodeId - the node being attached, or a fragment whose children are attached
   * @returns where the nodes entered, as {@link NativeBindings.insertBefore} gives it
   * @throws {DOMException} `HierarchyRequestError` as {@link NativeBindings.insertBefore} does
   */
  appendChild(parentId: NodeId, nodeId: NodeId): Placed;
  /**
   * Attaches `nodeId` as a child of `parentId`, positioned before `refId`
   * (or at the end, if `refId` is `null`). A fragment attaches its children in order.
   * @param parentId - the container to attach to
   * @param nodeId - the node being attached, or a fragment whose children are attached
   * @param refId - the sibling to insert before, or `null` to append at the end
   * @returns where the nodes entered: `top` is `null` when `parentId` is connected and otherwise
   *   the top of its tree, and `ids` lists every node of each attached subtree whose keeper changes
   * @throws {DOMException} `HierarchyRequestError` when `parentId` is a text node or a comment,
   *   `nodeId` is `parentId` or an ancestor of it, `nodeId` is the document, or `parentId` is the
   *   document and the insertion gives it text or a second element;
   *   `NotFoundError` when `refId` is not a child of `parentId`
   * @throws {TypeError} when an id names no node
   */
  insertBefore(parentId: NodeId, nodeId: NodeId, refId: NodeId | null): Placed;
  /**
   * Detaches `childId` from `parentId`. The detached node keeps its own children and its listeners,
   * and is freed at the start of the next frame unless it is inserted or held
   * with {@link NativeBindings.holdNode} by then. An unknown `childId` does nothing.
   * @param parentId - the current container
   * @param childId - the node being detached
   * @returns the subtree of `childId`, or none for an unknown `childId`
   * @throws {DOMException} `NotFoundError` when `childId` is a node that is not a child of
   * `parentId`
   * @throws {TypeError} when `parentId` names no node
   */
  removeChild(parentId: NodeId, childId: NodeId): RemovedSubtrees;
  /**
   * Puts `nodeId` where `childId` is a child of `parentId`. `childId` leaves the tree with its
   * subtree, keeps its listeners and is freed at the start of the next frame unless it is held with
   * {@link NativeBindings.holdNode}. A fragment puts its children there in order.
   * @param parentId - the container that holds `childId`
   * @param nodeId - the node being attached, or a fragment whose children are attached
   * @param childId - the child being replaced
   * @returns where the nodes entered, as {@link NativeBindings.insertBefore} gives it, and the
   *   subtree of `childId`, or none when `nodeId` is `childId`
   * @throws {DOMException} `HierarchyRequestError` and `NotFoundError` as
   *   {@link NativeBindings.insertBefore} does, with `childId` as the node that has to be a child
   * @throws {TypeError} when an id names no node
   */
  replaceChild(
    parentId: NodeId,
    nodeId: NodeId,
    childId: NodeId,
  ): [placed: Placed, removed: RemovedSubtrees];
  /**
   * Replaces the children of `nodeId` with one text node holding `text`, or with none for an empty
   * `text`. The old children keep their listeners and are freed at the start of the next frame
   * unless held.
   * @param nodeId - the node whose children are replaced
   * @param text - the data of the new text node
   * @returns the id of the new text node, or `null` for an empty `text`, and the subtree of each
   *   removed child
   * @throws {TypeError} when `nodeId` names no node or `text` holds a lone surrogate, and changes
   *   nothing
   */
  replaceWithText(nodeId: NodeId, text: string): [textId: NodeId | null, removed: RemovedSubtrees];
  /**
   * Inserts `nodes` at `place` of `nodeId`: `"append"` and `"prepend"` into the node, `"before"`,
   * `"after"` and `"replaceWith"` next to it, and `"replaceChildren"` as its only children. A
   * number names a node, and a string makes a new text node with the string as its data. A node
   * that has a parent moves, and a fragment puts its children there in order. The nodes that leave
   * the tree keep their listeners and are freed at the start of the next frame unless they are
   * inserted or held with {@link NativeBindings.holdNode}.
   * @param nodeId - the node that names the place
   * @param place - where the nodes go
   * @param nodes - the node ids and the strings, in order
   * @returns the ids of the new text nodes in order, the subtree of each node the call removed from
   *   the tree and where the nodes entered as {@link NativeBindings.insertBefore} gives it, and
   *   `null` when `place` is next to a node that has no parent
   * @throws {DOMException} `HierarchyRequestError` when the insertion would give a text node or a
   *   comment a child, put a node inside itself, or give the document text or a second element;
   *   `NotFoundError` when the node after `"after"` left its parent in the same call
   * @throws {TypeError} when an id names no node or a string holds a lone surrogate
   * @throws {RangeError} when the ids run out
   */
  insertNodes(
    nodeId: NodeId,
    place: InsertionPlace,
    nodes: (NodeId | string)[],
  ): [textIds: NodeId[], removed: RemovedSubtrees, placed: Placed] | null;
  /**
   * Copies `nodeId` in the host tree. The copy has no parent and is freed at the start of the next
   * frame unless it is held with {@link NativeBindings.holdNode}. It keeps the tag, attributes and
   * style of the original and the typed text of an `input`, and no listeners.
   * @param nodeId - the node to copy
   * @param deep - whether the descendants are copied too
   * @returns the handle of the copy of `nodeId`, as {@link NativeBindings.nodeHandle} gives it
   * @throws {TypeError} when `nodeId` names no node
   */
  cloneNode(nodeId: NodeId, deep: boolean): NodeHandleResult;
  /**
   * Makes the handle of a node: a new instance of the host class on the prototype of the node's
   * interface, with the own property `__node_id`. The call records nothing in the host.
   * @param nodeId - the node to build the handle of
   * @returns the handle, the top of the node's tree (`null` for a connected node), and `"template"`
   *   for an HTML `template`, `null` for any other node; or `null` when `nodeId` names no node
   */
  nodeHandle(nodeId: NodeId): NodeHandleResult | null;
  /**
   * Makes the handle of the window: a new instance of the host class on the prototype of `Window`,
   * with no own property. The call records nothing in the host.
   * @returns the handle
   */
  windowHandle(): object;
  /**
   * Reads the content of a template.
   * @param nodeId - the template
   * @returns the id of the fragment that holds the content, or `null` for a node that is no
   * template
   * @throws {TypeError} when `nodeId` names no node
   */
  templateContent(nodeId: NodeId): NodeId | null;
  /**
   * Parses `html` in the context of a node and replaces its children, or the children of its
   * content for a template. The old children keep their listeners and are freed at the start of the
   * next frame unless held.
   * @param nodeId - the node whose children are replaced
   * @param html - the markup
   * @returns the subtree of each removed child
   * @throws {TypeError} when `nodeId` names no node
   */
  setInnerHtml(nodeId: NodeId, html: string): RemovedSubtrees;
  /**
   * Parses `html` in the context of the parent of a node and replaces the node with the result.
   * @param nodeId - the node to replace
   * @param html - the markup
   * @returns the subtree of the replaced node, or none and no change for a node without a parent
   * @throws {DOMException} `NoModificationAllowedError` for a node whose parent is the document
   * @throws {TypeError} when `nodeId` names no node
   */
  setOuterHtml(nodeId: NodeId, html: string): RemovedSubtrees;
  /**
   * Parses `html` and inserts the nodes next to or inside a node.
   * @param nodeId - the node the position is relative to
   * @param position - `beforebegin`, `afterbegin`, `beforeend` or `afterend`, in any ASCII case
   * @param html - the markup
   * @throws {DOMException} `SyntaxError` for another position; `NoModificationAllowedError` for
   *   `beforebegin` or `afterend` on a node without a parent or a node whose parent is the document
   * @throws {TypeError} when `nodeId` names no node
   */
  insertAdjacentHtml(nodeId: NodeId, position: string, html: string): void;
  /**
   * Parses `markup` in the context of `namespace` and inserts the nodes into `parentId` before
   * `refId`, or at the end for `null`. Nothing is parsed when the reference is not a child.
   * @param parentId - the node the nodes enter
   * @param refId - the child to insert before, or `null` to append
   * @param markup - the markup
   * @param namespace - `svg` or `mathml` to parse as the content of that element, `null` for HTML
   * @returns the first and the last inserted node, or `null` when the markup holds no node
   * @throws {DOMException} `NotFoundError` when `refId` is no child of `parentId`;
   *   `HierarchyRequestError` when `parentId` cannot have children
   * @throws {TypeError} when `parentId` names no node or `namespace` is another string
   */
  insertMarkup(
    parentId: NodeId,
    refId: NodeId | null,
    markup: string,
    namespace: MarkupNamespace | null,
  ): NodeRange | null;
  /**
   * Inserts deep copies of the siblings from `firstId` to `lastId` into `parentId` before `refId`,
   * or at the end for `null`. The originals stay.
   * @param parentId - the node the copies enter
   * @param refId - the child to insert before, or `null` to append
   * @param firstId - the first sibling to copy
   * @param lastId - the last sibling to copy. The walk stops at the last sibling when it does not
   *   reach `lastId`
   * @returns the first and the last copy, or `null` when `firstId` is gone or the run is not intact
   * @throws {DOMException} `NotFoundError` when `refId` is no child of `parentId`;
   *   `HierarchyRequestError` when `parentId` cannot have children
   * @throws {TypeError} when `parentId` names no node
   */
  insertCopies(
    parentId: NodeId,
    refId: NodeId | null,
    firstId: NodeId,
    lastId: NodeId,
  ): NodeRange | null;
  /**
   * Finds the top of the tree `nodeId` belongs to.
   * @param nodeId - the node to start from
   * @returns the id of the topmost ancestor, which is the document for a connected node, and
   *   `nodeId` itself without a parent
   * @throws {TypeError} when `nodeId` names no node
   */
  rootOf(nodeId: NodeId): NodeId;
  /**
   * Compares the tree positions of two nodes.
   * @param nodeId - the node the mask describes the other from
   * @param otherId - the node to locate
   * @returns the bit mask of `compareDocumentPosition`
   * @throws {TypeError} when an id names no node
   */
  compareNodePosition(nodeId: NodeId, otherId: NodeId): number;
  /**
   * Compares two nodes and their subtrees by tag, attributes, style and children.
   * @param nodeId - the first node
   * @param otherId - the second node
   * @returns whether the two are equal
   * @throws {TypeError} when an id names no node
   */
  isEqualNode(nodeId: NodeId, otherId: NodeId): boolean;
  /**
   * Sets an attribute/prop on `nodeId`. The key `style` applies the text as the inline style
   * declarations. See {@link NativeBindings.setStyle} for layout/paint properties.
   * @param nodeId - the node to update
   * @param key - the attribute name
   * @param value - the attribute value
   * @throws {DOMException} named `InvalidCharacterError` when `key` is not a valid attribute name
   */
  setAttribute(nodeId: NodeId, key: string, value: AttributeValue): void;
  /**
   * Returns the attribute/prop stored on `nodeId` under `key`, or `null` when unset.
   * @param nodeId - the node to read
   * @param key - the attribute name
   * @returns the stored value, or `null`
   * @throws {TypeError} when `nodeId` names no node
   */
  getAttribute(nodeId: NodeId, key: string): AttributeValue | null;
  /**
   * Removes an attribute/prop from `nodeId`. Removing an attribute
   * that isn't set does nothing.
   * @param nodeId - the node to update
   * @param key - the attribute name
   */
  removeAttribute(nodeId: NodeId, key: string): void;
  /**
   * Returns the names of the attributes stored on `nodeId` in the order they were set, in the lower
   * case the host keeps them in.
   * @param nodeId - the node to read
   * @returns the attribute names
   * @throws {TypeError} when `nodeId` names no node
   */
  attributeNames(nodeId: NodeId): string[];
  /**
   * Returns the token list of the `class` attribute of `nodeId`. A list of a freed node reads
   * empty.
   * @param nodeId - the node
   * @returns the live list
   */
  classList(nodeId: NodeId): DOMTokenList;
  /**
   * Makes the validity states of `nodeId`, which may be freed.
   * @param nodeId - the control to read
   * @returns the live states
   */
  validityState(nodeId: NodeId): ValidityState;
  /**
   * Reads the `data-*` attribute that the `dataset` key `key` names.
   * @param nodeId - the node to read
   * @param key - the camelCase dataset key
   * @returns the value as text, or `undefined` when the attribute is absent or the key names none
   */
  datasetGet(nodeId: NodeId, key: string): string | undefined;
  /**
   * Writes the `data-*` attribute that the `dataset` key `key` names. A freed node ignores the
   * write.
   * @param nodeId - the node to update
   * @param key - the camelCase dataset key
   * @param value - the attribute text
   * @throws {DOMException} named `SyntaxError` for a key with a dash before a lower case letter,
   * and named `InvalidCharacterError` for a key that makes an invalid attribute name
   */
  datasetSet(nodeId: NodeId, key: string, value: string): void;
  /**
   * Removes the `data-*` attribute that the `dataset` key `key` names.
   * @param nodeId - the node to update
   * @param key - the camelCase dataset key
   * @returns `true` in every case, also for an absent attribute
   */
  datasetDelete(nodeId: NodeId, key: string): boolean;
  /**
   * Lists the `dataset` keys of `nodeId` in attribute order.
   * @param nodeId - the node to read
   * @returns the keys, empty for a freed node
   */
  datasetKeys(nodeId: NodeId): string[];
  /**
   * Creates the target object of a `dataset` proxy. Its prototype is the `DOMStringMap` prototype.
   * @returns the target
   */
  datasetTarget(): object;
  /**
   * Reads the elements that the attribute `attribute` of `nodeId` refers to.
   * @param nodeId - the node to read
   * @param attribute - an attribute of an element member of the ARIA table, such as `aria-owns`
   * @returns the ids in order, or `null` for an absent attribute and a freed node
   * @throws {TypeError} when `attribute` refers to no element
   */
  ariaElements(nodeId: NodeId, attribute: string): NodeId[] | null;
  /**
   * Keeps `ids` as the elements that the attribute `attribute` of `nodeId` refers to and sets the
   * attribute to the empty text. `null` removes the attribute. A freed node ignores the write.
   * @param nodeId - the node to update
   * @param attribute - an attribute of an element member of the ARIA table, such as `aria-owns`
   * @param ids - the ids in order, or `null`
   * @throws {TypeError} when `attribute` refers to no element, or an id is malformed
   */
  setAriaElements(nodeId: NodeId, attribute: string, ids: NodeId[] | null): void;
  /**
   * Reads one link of a node in the host tree.
   * @param nodeId - the node to start from
   * @param link - which node to reach
   * @param elementOnly - `true` to reach the nearest element in that direction: the parent when it
   *   is an element, the first or last element child, the nearest element sibling
   * @returns the id of the parent, first child, last child, previous sibling or next sibling, or
   *   `null` when there is none
   * @throws {TypeError} when `nodeId` names no node
   */
  linkedNode(nodeId: NodeId, link: NodeLink, elementOnly?: boolean): NodeId | null;
  /**
   * Lists the children of a node in the host tree.
   * @param nodeId - the parent
   * @param elementOnly - `true` to list the element children only
   * @returns the ids of the children in order
   * @throws {TypeError} when `nodeId` names no node
   */
  childNodeIds(nodeId: NodeId, elementOnly?: boolean): NodeId[];
  /**
   * Counts the children of a node in the host tree.
   * @param nodeId - the parent
   * @param elementOnly - `true` to count the element children only
   * @returns the count, `0` for a freed node
   */
  childCount(nodeId: NodeId, elementOnly: boolean): number;
  /**
   * Reads one child of a node in the host tree.
   * @param nodeId - the parent
   * @param index - the position among the children, or among the element children with
   * `elementOnly`
   * @param elementOnly - `true` to count the element children only
   * @returns the child's id, `null` past the last child and for a freed node
   */
  childAt(nodeId: NodeId, index: number, elementOnly: boolean): NodeId | null;
  /**
   * Finds the element child that `HTMLCollection.namedItem()` returns for `name`.
   * @param nodeId - the parent
   * @param name - the `id` or `name` to look up
   * @returns the child's id, `null` for no match, for `""` and for a freed node
   */
  namedChild(nodeId: NodeId, name: string): NodeId | null;
  /**
   * Lists the supported property names of the element children of a node.
   * @param nodeId - the parent
   * @returns the names in tree order, each once, `[]` for a freed node
   */
  childNames(nodeId: NodeId): string[];
  /**
   * Reads the text of a node in the host tree: the data of a text or comment node, and the data of
   * the text descendants in tree order for an element.
   * @param nodeId - the node to read
   * @returns the text
   * @throws {TypeError} when `nodeId` names no node
   */
  textContent(nodeId: NodeId): string;
  /**
   * Replaces the data of a text node or a comment in the host tree.
   * @param nodeId - the text node or comment
   * @param data - the new data
   * @throws {TypeError} when `nodeId` names no node or a node that holds no data
   */
  setCharacterData(nodeId: NodeId, data: string): void;
  /**
   * Cuts the data of a text node. The new node holds the tail and follows `nodeId` when `nodeId`
   * has a parent. It has no parent otherwise, and the host frees it at the start of the next frame
   * unless it is inserted or held with {@link NativeBindings.holdNode} by then.
   * @param nodeId - the text node
   * @param offset - where to cut, converted to an unsigned 32-bit integer
   * @returns the handle of the new node, as {@link NativeBindings.nodeHandle} gives it
   * @throws {DOMException} named `IndexSizeError` when `offset` is beyond the data
   * @throws {TypeError} when `nodeId` names no node
   */
  splitText(nodeId: NodeId, offset: number): NodeHandleResult;
  /**
   * The ids of the options of the `select` `nodeId`, none for a freed node.
   * @param nodeId - the `select`
   */
  selectOptions(nodeId: NodeId): NodeId[];
  /**
   * The ids of the selected options of the `select` `nodeId`.
   * @param nodeId - the `select`
   */
  selectedOptions(nodeId: NodeId): NodeId[];
  /**
   * How many options of the `select` `nodeId` are selected.
   * @param nodeId - the `select`
   */
  selectedOptionCount(nodeId: NodeId): number;
  /**
   * The selected option of the `select` `nodeId` at `index` among the selected ones.
   * @param nodeId - the `select`
   * @param index - the position among the selected options
   */
  selectedOptionAt(nodeId: NodeId, index: number): NodeId | null;
  /**
   * The option of the `select` `nodeId` at `index`.
   * @param nodeId - the `select`
   * @param index - the position in the options
   */
  optionAt(nodeId: NodeId, index: number): NodeId | null;
  /**
   * The first option of the `select` `nodeId` whose `id` or `name` is `name`.
   * @param nodeId - the `select`
   * @param name - the `id` or `name`
   */
  namedOption(nodeId: NodeId, name: string): NodeId | null;
  /**
   * Appends empty options or removes the last ones until there are `length`.
   * @param nodeId - the `select`
   * @param length - the new number of options
   */
  setOptionsLength(nodeId: NodeId, length: number): OptionsEdit;
  /**
   * Puts `optionId` at `index` of the options, or removes the option there for `null`.
   * @param nodeId - the `select`
   * @param index - the position in the options
   * @param optionId - the option, or `null`
   * @throws TypeError when `optionId` is no `option`
   */
  setOptionAt(nodeId: NodeId, index: number, optionId: NodeId | null): OptionsEdit;
  /**
   * Inserts the `option` or `optgroup` `elementId` before `before`.
   * @param nodeId - the `select`
   * @param elementId - the element to insert
   * @param before - an element handle, an index, `null` or `undefined`
   * @throws TypeError when `elementId` is no `option` or `optgroup`
   * @throws DOMException named `HierarchyRequestError` or `NotFoundError`
   */
  addOption(nodeId: NodeId, elementId: NodeId, before: unknown): OptionsEdit;
  /**
   * Removes the option at `index`, nothing when there is none.
   * @param nodeId - the `select`
   * @param index - the position in the options
   */
  removeOptionAt(nodeId: NodeId, index: number): OptionsEdit;
  /**
   * The form owner of the `select` `nodeId`.
   * @param nodeId - the `select`
   */
  selectForm(nodeId: NodeId): NodeId | null;
  /**
   * The `label` elements of the `select` `nodeId` in tree order.
   * @param nodeId - the `select`
   */
  selectLabels(nodeId: NodeId): NodeId[];
  /**
   * The form owner of the `select` around the `option` `nodeId`.
   * @param nodeId - the `option`
   */
  optionForm(nodeId: NodeId): NodeId | null;
  /**
   * Finds the nearest element at or above `nodeId` that matches `selector`.
   * @param nodeId - the node to start at
   * @param selector - the selector list
   * @returns the id of the match, or `null` when none matches or `nodeId` names no node
   * @throws {DOMException} named `SyntaxError` for an invalid selector
   */
  closest(nodeId: NodeId, selector: string): NodeId | null;
  /**
   * Finds the first descendant of `nodeId` that matches `selector`, in document order.
   * @param nodeId - the node to search below
   * @param selector - the selector list
   * @returns the id of the match, or `null` when none matches or `nodeId` names no node
   * @throws {DOMException} named `SyntaxError` for an invalid selector
   */
  querySelector(nodeId: NodeId, selector: string): NodeId | null;
  /**
   * Finds every descendant of `nodeId` that matches `selector`, in document order.
   * @param nodeId - the node to search below
   * @param selector - the selector list
   * @returns the ids of the matches, empty when `nodeId` names no node
   * @throws {DOMException} named `SyntaxError` for an invalid selector
   */
  querySelectorAll(nodeId: NodeId, selector: string): NodeId[];
  /**
   * Sets a style property on `nodeId`.
   *
   * A key takes kebab-case (`flex-direction`) or camelCase (`flexDirection`).
   * Both spellings share one slot per property, and the value set most recently
   * applies.
   * @param nodeId - the node to update
   * @param key - the style property name
   * @param value - the style property value
   */
  setStyle(nodeId: NodeId, key: string, value: AttributeValue): void;
  /**
   * Removes a style property from `nodeId`, so it renders as if never set.
   * Removing a property that isn't set does nothing. The key takes any spelling
   * or CSS name {@link NativeBindings.setStyle} accepts, and removes the property
   * whichever one set it.
   * @param nodeId - the node to update
   * @param key - the style property name
   */
  removeStyle(nodeId: NodeId, key: string): void;
  /**
   * Returns the style declaration block of `nodeId`. Each call returns a new object over the node's
   * inline style. The block of a freed node reads empty and ignores writes.
   * @param nodeId - the node whose inline style the block reads and writes
   * @returns the block
   */
  styleOf(nodeId: NodeId): CSSStyleDeclaration;
  /**
   * Registers `callback` for `event` on a target.
   * @param target - the event target (a node id, the window target or a signal object)
   * @param event - the event name
   * @param callback - what the host calls with the event object
   * @param capture - whether the listener runs while the event travels down to the target
   * @param passive - whether the host ignores `preventDefault()` calls made in the callback
   * @param signal - a signal that removes the registration when it aborts
   * @returns the callback id that names the registration, or `null` when `signal` is aborted
   * already, which registers nothing
   * @throws TypeError when `target` is malformed or is an unknown target tag
   * @throws TypeError when a node target names no node
   * @throws TypeError when `signal` is no signal of the host
   * @throws RangeError when the host has issued its last callback id
   */
  addEventListener(
    target: EventTargetId,
    event: string,
    callback: HostCallback,
    capture?: boolean,
    passive?: boolean,
    signal?: SignalTarget,
  ): CallbackId | null;
  /**
   * Drops one registration of {@link NativeBindings.addEventListener}.
   * @param target - the event target the registration was made on (a node id, the window target or
   * a signal object)
   * @param event - the event name
   * @param callbackId - the callback id {@link NativeBindings.addEventListener} returned
   * @returns whether the host found the registration
   */
  removeEventListener(target: EventTargetId, event: string, callbackId: CallbackId): boolean;
  /**
   * Takes `nodeId` out of its parent and holds it. The nodes and their listeners stay in the host.
   * An unknown id does nothing.
   * @param nodeId - the root of the subtree
   * @returns the ids of `nodeId` and every node below it in pre-order, the content of a template
   *   and its nodes before the template's children
   */
  removeNode(nodeId: NodeId): NodeId[];
  /**
   * Keeps `nodeId` and its subtree alive while it has no parent. The host frees
   * a parentless node that is neither held nor inserted by the start of the next
   * frame. Holding a held or attached node changes nothing visible.
   * @param nodeId - the node to keep
   * @throws {TypeError} when `nodeId` names no node
   */
  holdNode(nodeId: NodeId): void;
  /**
   * Ends the hold of {@link NativeBindings.holdNode}. A node with no parent is
   * freed at the start of the next frame. An unknown id does nothing.
   * @param nodeId - the node to let go
   */
  releaseNode(nodeId: NodeId): void;
  /**
   * Returns the id of the active element of a document: the focused node of the live document, else
   * its body element, else its document element.
   * @param documentId - the id of a document node, the live one or a copy
   * @returns the id, or `null` for a node that is no document or a document with none of the three
   * @throws TypeError when `documentId` names no node
   */
  activeElement(documentId: NodeId): NodeId | null;
  /**
   * Returns the box `nodeId` was drawn at in the last frame, in window logical
   * pixels, or `null` if the node has no recorded box. A node that is not connected has none,
   * whatever the last frame recorded, and neither has an id that names no node.
   * @param nodeId - the node to read
   * @returns the box, or `null`
   */
  layoutOf(nodeId: NodeId): NodeBox | null;
  /**
   * Returns the scroll offset of `nodeId` in window logical pixels. A write made
   * since the last draw is included, clamped to the maximum of the last drawn
   * frame.
   * @param nodeId - the node to read
   * @returns `[left, top, maxLeft, maxTop]`, or `null` for a node whose `overflow` is
   *   `visible` or `clip` on both axes. The maxima are the largest offsets the node can take, as
   *   of the last drawn frame.
   * @throws {TypeError} when `nodeId` names no node
   */
  scrollOf(nodeId: NodeId): NodeScroll | null;
  /**
   * Sets the scroll offset of `nodeId` on one or both axes. A `null` axis keeps
   * its current offset. The host clamps each value to the scrollable range on
   * the next frame. A node whose `overflow` is `visible` or `clip` on both axes ignores the call.
   * @param nodeId - the node to scroll
   * @param left - the horizontal offset, or `null` to keep it
   * @param top - the vertical offset, or `null` to keep it
   * @throws {TypeError} when `nodeId` names no node
   */
  scrollNode(nodeId: NodeId, left: number | null, top: number | null): void;
  /**
   * Scrolls each scroll container around `nodeId` so the node shows.
   * @param nodeId - the node to bring into view
   * @param block - the vertical alignment: `"start"`, `"center"`, `"end"` or `"nearest"`
   * @param inline - the horizontal alignment: `"start"`, `"center"`, `"end"` or `"nearest"`
   * @throws {TypeError} when `nodeId` names no node
   * @throws {TypeError} when `block` or `inline` is not an alignment name
   */
  scrollIntoViewNode(
    nodeId: NodeId,
    block: ScrollLogicalPosition,
    inline: ScrollLogicalPosition,
  ): void;
  /**
   * Dispatches `event` at a target along its path. Dispatching at an element
   * reaches its ancestors, `document` and `window`. Dispatching at `document`
   * reaches `window`, and dispatching at `window` reaches only `window`. Dispatching at a signal
   * reaches only that signal.
   * @param target - the target to dispatch at (a node id, the window target or a signal object)
   * @param event - the event to dispatch
   * @returns `false` when a listener canceled a cancelable event, else `true`
   * @throws TypeError when `target` is malformed or is an unknown target tag
   * @throws TypeError when `target` is a node id that names no node
   * @throws TypeError when `event` is not an event built with an event constructor
   * @throws DOMException named `InvalidStateError` when `event` is being dispatched
   */
  dispatchEvent(target: EventTargetId, event: EventLike): boolean;
  /**
   * Returns the target that names the window.
   * @returns the window target
   */
  windowTargetId(): WindowTargetId;
  /**
   * The id the host gave an `AbortSignal` object.
   * @param value - any value
   * @returns the id, or `null` for a value that is no signal of the host
   */
  signalId(value: unknown): number | null;
  /**
   * Fires an untrusted `click` at `nodeId`. A disabled `button` or `input` and a node whose
   * own click is still running ignore the call.
   * @param nodeId - the node to click
   * @throws TypeError when `nodeId` is malformed
   * @throws TypeError when `nodeId` names no node
   */
  click(nodeId: NodeId): void;
}

declare global {
  // eslint-disable-next-line no-var
  var __inca_native__: NativeBindings;
  // eslint-disable-next-line no-var
  var __inca_left__: (removed: RemovedSubtrees) => void;
  // eslint-disable-next-line no-var
  var __inca_released__: (nodeIds: NodeId[], callbackIds: CallbackId[]) => void;
  // eslint-disable-next-line no-var
  var __inca_targets__: (targets: HookTarget[]) => unknown[];
  // eslint-disable-next-line no-var
  var __inca_set_option__: (selectId: NodeId, index: number, value: unknown) => void;
}

/**
 * The natives of the host. The return type assumes a host, so a module that also loads without one
 * compares the result with `undefined`.
 * @returns the host's object, or `undefined` when there is no host
 */
export function native(): NativeBindings {
  return globalThis.__inca_native__;
}

let windowTarget: WindowTargetId | undefined;

/**
 * The target that names the window in {@link NativeBindings.addEventListener},
 * {@link NativeBindings.removeEventListener} and {@link NativeBindings.dispatchEvent}. The host is
 * asked once.
 * @returns the window target
 */
export function windowTargetId(): WindowTargetId {
  return (windowTarget ??= native().windowTargetId());
}
