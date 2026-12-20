<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { ref } from "vue";

const text = ref("");
const on = ref(false);
</script>

<template>
  <div :style="{ width: 300, height: 200, display: 'flex', flex_direction: 'column' }">
    <input id="field" v-model="text" :style="{ width: 200, textSize: 10 }" />
    <div id="mirror">{{ text }}</div>
    <div id="clear" :style="{ width: 40, height: 20 }" @click="text = ''" />
    <input id="box" class="box" type="checkbox" :checked="on" />
    <div id="flip" :style="{ width: 40, height: 20 }" @click="on = !on" />
  </div>
</template>

<style>
.box {
  width: 40px;
}

.box:checked {
  width: 80px;
}
</style>
