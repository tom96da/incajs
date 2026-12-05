<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { ref } from "vue";

const icon = ref(null);
const result = ref("");

const probe = () => {
  const circles = icon.value.children;
  const namespaces = new Set();
  let htmlElements = 0;
  for (let i = 0; i < circles.length; i++) {
    namespaces.add(circles[i].namespaceURI);
    if (circles[i] instanceof HTMLElement) htmlElements++;
  }
  result.value = JSON.stringify({
    count: circles.length,
    namespaces: [...namespaces],
    htmlElements,
  });
};
</script>

<template>
  <div :style="{ width: 300, height: 300 }">
    <div id="probe" :style="{ width: 60, height: 20 }" @click="probe" />
    <div id="result">{{ result }}</div>
    <svg id="icon" ref="icon">
      <circle cx="1" cy="1" r="1" />
      <circle cx="2" cy="2" r="1" />
      <circle cx="3" cy="3" r="1" />
      <circle cx="4" cy="4" r="1" />
      <circle cx="5" cy="5" r="1" />
      <circle cx="6" cy="6" r="1" />
      <circle cx="7" cy="7" r="1" />
      <circle cx="8" cy="8" r="1" />
      <circle cx="9" cy="9" r="1" />
      <circle cx="10" cy="10" r="1" />
      <circle cx="11" cy="11" r="1" />
      <circle cx="12" cy="12" r="1" />
      <circle cx="13" cy="13" r="1" />
      <circle cx="14" cy="14" r="1" />
      <circle cx="15" cy="15" r="1" />
      <circle cx="16" cy="16" r="1" />
      <circle cx="17" cy="17" r="1" />
      <circle cx="18" cy="18" r="1" />
      <circle cx="19" cy="19" r="1" />
      <circle cx="20" cy="20" r="1" />
    </svg>
  </div>
</template>
