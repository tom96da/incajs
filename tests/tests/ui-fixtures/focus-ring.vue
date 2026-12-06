<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { onMounted, ref } from "vue";

import { document } from "incajs";

const button = ref(null);
const input = ref(null);
const result = ref("");

onMounted(() => {
  document.addEventListener("keyup", () => {
    result.value = `${button.value.matches(":focus-visible")} ${input.value.matches(":focus-visible")}`;
  });
});
</script>

<template>
  <div :style="{ display: 'flex', flex_direction: 'column', width: 300 }">
    <button ref="button" id="button" :style="{ height: 20 }">go</button>
    <input ref="input" id="input" :style="{ height: 20 }" />
    <div id="result">{{ result }}</div>
  </div>
</template>
