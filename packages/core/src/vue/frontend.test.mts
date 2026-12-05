// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import dedent from "ts-dedent";
import { describe, expect, it } from "vitest";

import { vue } from "./frontend.mts";

describe("vue()", () => {
  it("describes the peers, the app file, the injected names and the style module", () => {
    const { peers, appFile, inject, styleModule } = vue();

    expect({ peers, appFile, inject, styleModule }).toEqual({
      peers: ["@vue/runtime-core", "@vue/runtime-dom", "vue"],
      appFile: "App.vue",
      inject: { document: ["incajs", "document"], window: ["incajs", "window"] },
      styleModule: "incajs/style",
    });
  });

  it("writes an entry of three lines with no trailing newline", () => {
    expect(vue().entryCode('"./App.vue"')).toBe(dedent`
      import { createIncaApp } from "incajs/vue";
      import App from "./App.vue";
      createIncaApp(App).mount();
    `);
  });
});
