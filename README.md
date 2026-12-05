<p align="center">
  <br/>
  <a href="https://incajs.tom96da.com" target="_blank" rel="noopener noreferrer">
    <picture>
      <source media="(prefers-color-scheme: light)" srcset="docs/public/logo.svg">
      <source media="(prefers-color-scheme: dark)" srcset="docs/public/logo-dark.svg">
      <img src="docs/public/logo.svg" alt="Incarnative.js" height="60">
    </picture>
  </a>
  <br/>
  <br/>
</p>
<div align="center">

[![npm version](https://img.shields.io/npm/v/incajs)](https://npmjs.com/package/incajs)
[![node version](https://img.shields.io/node/v/incajs)](https://nodejs.org/)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#scroll-license)
[![CI](https://github.com/tom96da/incajs/actions/workflows/ci.yml/badge.svg)](https://github.com/tom96da/incajs/actions/workflows/ci.yml)

</div>

# Incarnative.js

**Incarnative.js** (`inca`) is an ultra-lightweight, Webview-free desktop application framework powered by **GPUI**, **QuickJS**, and custom renderers.

## :sparkles: Features

- :leaves: **Webview-Free Architecture**: Bypasses heavy Chromium/DOM overhead entirely.
- :zap: **Direct GPU Rendering**: Powered by Rust & GPUI for smooth, native-speed UI rendering.
- :rocket: **Micro-sized Runtime**: Employs QuickJS for sub-second startup times and minimal memory footprint.
- :art: **Frontend Agnostic**: Designed with first-class Vue 3 support, expanding to React and beyond.

## :wrench: Tech Stack

- :gear: **Engine / Core**: Rust (`gpui`)
- :yellow_heart: **JS Runtime**: QuickJS (`rquickjs`)
- :desktop_computer: **Frontend**: Vue 3 / Custom Renderer
- :package: **Bundler**: Vite, in library/build mode (not a browser dev server) — see [ARCHITECTURE.md](./handbook/ARCHITECTURE.md)

## :rocket: Getting started

```sh
$ npm install vue incajs
$ npm install -D @incajs/cli @vitejs/plugin-vue
```

Write `inca.config.ts` in the project root:

```ts [inca.config.ts]
import vite from "@incajs/cli/vite";
import vuePlugin from "@vitejs/plugin-vue";
import vue from "incajs/vue";

import { defineConfig } from "@incajs/cli";

export default defineConfig({
  frontend: vue(),
  bundler: vite({ plugins: [vuePlugin()] }),
});
```

Drop a `src/App.vue`. No entry point or bootstrapping code needed:
`inca` mounts it as the app itself.

```vue
<script setup>
import { ref } from "vue";

const clicks = ref(0);
</script>

<template>
  <div :style="{ color: '#ffffff' }" @click="clicks++">
    Clicked {{ clicks }} time(s)
  </div>
</template>
```

Run `inca dev` for a development window that applies each edit. Run `inca build` for a
one-off bundle, or `inca package` for a distributable app.

## Host binary

`inca-host`'s prebuilt binary is pulled in automatically as a
platform-specific optional dependency. Neither Cargo nor Rust are
needed to run an app.

| Platform      | Status           |
| ------------- | ---------------- |
| Linux x64     | Limited support* |
| Linux arm64   | Limited support* |
| macOS arm64   | Supported        |
| macOS x64     | Supported        |
| Windows x64   | Planned          |
| Windows arm64 | Planned          |

\* Packaged apps still need [these libraries](#linux-runtime-requirements)
on the machine that runs them — `inca package` doesn't bundle them yet.

## Linux runtime requirements

The host binary is built against glibc 2.35, so it needs Ubuntu 22.04,
Debian 12, or anything newer.

On Debian/Ubuntu, it also needs:

- `libxcb1`
- `libfontconfig1`
- `libfreetype6`
- `libxkbcommon0`
- `libxkbcommon-x11-0`
- `libvulkan1`
- a Vulkan driver package, such as `mesa-vulkan-drivers`

Other distributions use the same libraries under different package
names. They're present by default on most desktops, but a minimal or
headless install may need them added explicitly.

The list is wider than the binary needs: the binary bundles FreeType, and
`libfontconfig1` is linked on arm64 only.

The Vulkan loader and driver are dlopen'd at startup, so `ldd` does not list
them. The app still needs them to render.

## :scroll: License

Dual-licensed under [MIT](./LICENSE-MIT) or [Apache 2.0](./LICENSE-APACHE).
The native runtime contains libraries under other licenses, listed in [NOTICE](./NOTICE).
