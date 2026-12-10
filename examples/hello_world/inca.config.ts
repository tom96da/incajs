// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

import vite from "@incajs/cli/vite";
import vuePlugin from "@vitejs/plugin-vue";
import vue from "incajs/vue";

import { defineConfig } from "@incajs/cli";

export default defineConfig({
  frontend: vue(),
  bundler: vite({ plugins: [vuePlugin()] }),
  productName: "Hello World",
  identifier: "dev.tom96da.hello-world",
});
