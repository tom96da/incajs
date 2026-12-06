<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { ref } from "vue";

const text = ref("");
</script>

<template>
  <div :style="{ width: 300, height: 200, display: 'flex', flex_direction: 'column' }">
    <textarea id="field" v-model="text" :style="{ width: 200, height: 60, textSize: 10 }" />
    <div id="mirror">{{ text }}</div>
    <div id="clear" :style="{ width: 40, height: 20 }" @click="text = 'x\ny'" />
  </div>
</template>
