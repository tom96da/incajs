<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# `third_party/`: pinned upstream sources

Git submodules pinned to release tags. They are reference material. The build does not use them.
It resolves `gpui` from the git tag in the root `Cargo.toml` and every other dependency from
crates.io or npm. All but the nested `third_party/rquickjs/sys/quickjs` are registered shallow.

| Path | Upstream | Pinned at | Why it's here |
|---|---|---|---|
| `third_party/zed` | [zed-industries/zed](https://github.com/zed-industries/zed) | `v1.29.3` | Source of `gpui`. |
| `third_party/rquickjs` | [DelSkayn/rquickjs](https://github.com/DelSkayn/rquickjs) | `v0.14.0` | Rust bindings to QuickJS. |
| `third_party/rquickjs/sys/quickjs` | [quickjs-ng/quickjs](https://github.com/quickjs-ng/quickjs) | commit pinned by rquickjs `v0.14.0` | The QuickJS engine, rquickjs's nested submodule. |
| `third_party/vue` | [vuejs/core](https://github.com/vuejs/core) | `v3.5.46` | Reference for `createRenderer` and `RendererOptions`, which `incajs/vue` implements. |
| `third_party/vapor` | [vuejs/core](https://github.com/vuejs/core) | `v3.6.0-rc.16` | Reference for Vue Vapor Mode (`runtime-vapor`, `compiler-vapor`). |
| `third_party/vite` | [vitejs/vite](https://github.com/vitejs/vite) | `v8.3.8` | Reference for Vite's Runtime API (`vite/module-runner`). |

## Initializing and bumping

- Clone with submodules: `git clone --recurse-submodules <url>`. This respects the shallow settings.
- Init or update after a plain clone: `git submodule update --init --depth 1 --recursive`.
  `--recursive` is required to reach `third_party/rquickjs/sys/quickjs`, which is registered in
  rquickjs's own `.gitmodules`.
- `third_party/rquickjs/sys/quickjs/test262`, the ECMA-262 conformance test suite, is left
  uninitialized because it is very large and not needed.
- To bump a pin, `cd` into the submodule, run
  `git fetch --depth 1 origin <new-tag> && git checkout FETCH_HEAD`, then commit the updated gitlink
  from the superproject.
