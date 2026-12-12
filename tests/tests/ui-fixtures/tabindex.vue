<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { ref } from "vue";

const probe = ref(null);
const readback = ref("");
</script>

<template>
  <div :style="{ width: 300, height: 400 }">
    <div id="probe" ref="probe" tabindex="3" :style="{ width: 100, height: 40 }" />
    <div
      id="read-tabindex"
      :style="{ width: 100, height: 40 }"
      @mousedown.prevent
      @click="readback = String(probe.tabIndex)"
    />
    <div id="readback">{{ readback }}</div>
  </div>
</template>
