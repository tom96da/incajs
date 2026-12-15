<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { onMounted, reactive, ref } from "vue";

import { document, window } from "incajs";

const log = ref("");
const outer = ref(null);
const inner = ref(null);
const holder = reactive({ el: null });

const name = (node) => {
  if (node === window) return "window";
  if (node === document) return "document";
  if (node === null) return "null";
  return node.id || node.localName;
};
const note = (key, e) => {
  const path = e.composedPath().map(name).join(",");
  log.value += `${key}:${name(e.target)}>${name(e.currentTarget)}[${path}] `;
};

onMounted(() => {
  outer.value.addEventListener("click", function (e) {
    note("click", e);
    holder.el = e.target;
    log.value +=
      `this:${this === e.currentTarget} ref:${e.target === inner.value} ` +
      `reactive:${holder.el === inner.value} `;
  });
});
</script>

<template>
  <div id="app" :style="{ width: 300, height: 400 }">
    <div id="outer" ref="outer" :style="{ width: 200, height: 80 }">
      <div id="inner" ref="inner" tabindex="0" :style="{ width: 100, height: 40 }" />
    </div>
    <div id="fire" :style="{ width: 100, height: 20 }" @click="inner.click()" />
    <div id="log">{{ log }}</div>
  </div>
</template>
