<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { onMounted, ref } from "vue";

const log = ref("");

onMounted(() => {
  document.addEventListener("scroll", () => {
    log.value = `scroll:${window.scrollY}`;
  });
});
</script>

<template>
  <div id="log" :style="{ height: 20 }">{{ log }}</div>
  <div id="tall" :style="{ height: 3000 }" />
</template>
