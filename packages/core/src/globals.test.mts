// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import { describe, expectTypeOf, it } from "vitest";

import type * as incajs from "./index.mts";

// These tests pin the global names of `globals.d.mts`. The file imports no type by its bare name,
// so each bare name is the global one and `incajs.X` is the exported one. A function under test
// is never called, so the compiler checks it and `pnpm typecheck` fails on a mismatch.
describe("the global types", () => {
  it("give document the type Document", () => {
    const create = (): HTMLElement => document.createElement("div");
    expectTypeOf(create).returns.toEqualTypeOf<HTMLElement>();
    expectTypeOf<typeof document>().toEqualTypeOf<Document>();
  });

  it("give window the type Window", () => {
    expectTypeOf<typeof window>().toEqualTypeOf<Window>();
  });

  it("make the exported and the global HTMLInputElement one type", () => {
    expectTypeOf<HTMLInputElement>().toEqualTypeOf<incajs.HTMLInputElement>();
  });

  it("make the exported and the global HTMLTextAreaElement one type", () => {
    expectTypeOf<HTMLTextAreaElement>().toEqualTypeOf<incajs.HTMLTextAreaElement>();
  });

  it("make the exported and the global select interfaces one type each", () => {
    expectTypeOf<HTMLSelectElement>().toEqualTypeOf<incajs.HTMLSelectElement>();
    expectTypeOf<HTMLOptionElement>().toEqualTypeOf<incajs.HTMLOptionElement>();
    expectTypeOf<HTMLOptGroupElement>().toEqualTypeOf<incajs.HTMLOptGroupElement>();
    expectTypeOf<HTMLOptionsCollection>().toEqualTypeOf<incajs.HTMLOptionsCollection>();
  });

  it("make the exported and the global ValidityState one type", () => {
    expectTypeOf<ValidityState>().toEqualTypeOf<incajs.ValidityState>();
    expectTypeOf<typeof globalThis.ValidityState.prototype>().toEqualTypeOf<ValidityState>();
  });

  it("give createElement of textarea the type HTMLTextAreaElement", () => {
    const create = (): HTMLTextAreaElement => document.createElement("textarea");
    expectTypeOf(create).returns.toEqualTypeOf<HTMLTextAreaElement>();
  });

  it("declare the node interfaces and the mixins under their exported types", () => {
    expectTypeOf<Node>().toEqualTypeOf<incajs.Node>();
    expectTypeOf<ParentNode>().toEqualTypeOf<incajs.ParentNode>();
    expectTypeOf<ChildNode>().toEqualTypeOf<incajs.ChildNode>();
    expectTypeOf<NonDocumentTypeChildNode>().toEqualTypeOf<incajs.NonDocumentTypeChildNode>();
    expectTypeOf<CharacterData>().toEqualTypeOf<incajs.CharacterData>();
  });

  it("name the legacy HTML document the document type", () => {
    expectTypeOf<HTMLDocument>().toEqualTypeOf<Document>();
  });

  it("narrow a node to an element through instanceof", () => {
    const narrow = (node: Node) => {
      if (node instanceof Element) return node.tagName;
      return undefined;
    };
    expectTypeOf(narrow).returns.toEqualTypeOf<string | undefined>();
  });

  it("narrow a value to the window through instanceof", () => {
    const narrow = (value: unknown) => {
      if (value instanceof Window) return value;
      return undefined;
    };
    expectTypeOf(narrow).returns.toEqualTypeOf<Window | undefined>();
  });

  it("keep the constraint of the generic lists", () => {
    expectTypeOf<NodeListOf<Element>>().toHaveProperty("length");
    expectTypeOf<HTMLCollectionOf<HTMLElement>>().toHaveProperty("namedItem");
    // @ts-expect-error a list holds nodes
    expectTypeOf<NodeListOf<string>>().toBeObject();
    // @ts-expect-error a collection holds elements
    expectTypeOf<HTMLCollectionOf<string>>().toBeObject();
  });
});

describe("the Blob and object URL types", () => {
  it("type the members of a Blob", () => {
    expectTypeOf<Blob>().toHaveProperty("size").toEqualTypeOf<number>();
    expectTypeOf<Blob>().toHaveProperty("type").toEqualTypeOf<string>();
    expectTypeOf<Blob["slice"]>().toEqualTypeOf<
      (start?: number, end?: number, contentType?: string) => Blob
    >();
    expectTypeOf<Blob["text"]>().returns.toEqualTypeOf<Promise<string>>();
    expectTypeOf<Blob["arrayBuffer"]>().returns.toEqualTypeOf<Promise<ArrayBuffer>>();
    expectTypeOf<Blob["bytes"]>().returns.toEqualTypeOf<Promise<Uint8Array<ArrayBuffer>>>();
  });

  it("construct a Blob from parts and options", () => {
    expectTypeOf<typeof Blob>().constructorParameters.toEqualTypeOf<
      [blobParts?: Iterable<BlobPart>, options?: BlobPropertyBag]
    >();
    expectTypeOf<BlobPart>().toEqualTypeOf<BufferSource | Blob | string>();
    expectTypeOf<BlobPropertyBag>().toEqualTypeOf<{ type?: string; endings?: EndingType }>();
    expectTypeOf<EndingType>().toEqualTypeOf<"transparent" | "native">();
  });

  it("type the two statics of URL", () => {
    expectTypeOf<typeof URL.createObjectURL>().toEqualTypeOf<(obj: Blob) => string>();
    expectTypeOf<typeof URL.revokeObjectURL>().toEqualTypeOf<(url: string) => void>();
  });
});

describe("the parameters that take an iterable", () => {
  it("let URLSearchParams take pairs from an iterable", () => {
    expectTypeOf<typeof URLSearchParams>().constructorParameters.toEqualTypeOf<
      [init?: string | Iterable<Iterable<string>> | Record<string, string> | URLSearchParams]
    >();
  });

  it("let structuredClone transfer an iterable of buffers", () => {
    expectTypeOf<StructuredSerializeOptions["transfer"]>().toEqualTypeOf<
      Iterable<ArrayBuffer> | undefined
    >();
  });
});

describe("the exported names", () => {
  it("export no IncaElement type", () => {
    // @ts-expect-error the old name is gone
    expectTypeOf<incajs.IncaElement>().toBeObject();
  });
});
