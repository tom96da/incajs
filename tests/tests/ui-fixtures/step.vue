<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { ref } from "vue";

const number = ref("");
const range = ref("");
</script>

<template>
  <div :style="{ width: 300, height: 300, display: 'flex', flex_direction: 'column' }">
    <input id="number" type="number" value="1" @input="number = $event.target.value" />
    <input id="range" type="range" :style="{ width: 200 }" @input="range = $event.target.value" />
    <div id="number-value">{{ number }}</div>
    <div id="range-value">{{ range }}</div>
  </div>
</template>
