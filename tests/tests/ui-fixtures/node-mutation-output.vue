<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { ref } from "vue";

const form = ref(null);
const output = ref(null);
const child = ref(null);
const result = ref("");
let kept = null;

function reset() {
  kept = child.value;
  form.value.reset();
}

function reuse() {
  try {
    output.value.appendChild(kept);
    result.value = kept.textContent;
  } catch (error) {
    result.value = `threw:${error.name}`;
  }
}
</script>

<template>
  <div :style="{ width: 300, height: 400 }">
    <form ref="form">
      <output ref="output"><span ref="child">kept</span></output>
    </form>
    <div id="reset" :style="{ width: 100, height: 40 }" @click="reset" />
    <div id="reuse" :style="{ width: 100, height: 40 }" @click="reuse" />
    <div id="result">{{ result }}</div>
  </div>
</template>
