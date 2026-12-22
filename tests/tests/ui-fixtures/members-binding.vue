<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
const markup = '<span id="made"></span>';
</script>

<template>
  <div :style="{ width: 300, height: 300 }">
    <div id="html" v-html="markup" />
    <div id="text" v-text="'hello'" />
    <input id="field" :defaultValue="'abc'" />
  </div>
</template>
