<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { ref, useTemplateRef, watch } from "vue";

const message = ref("");
const reports = ref(0);
const checks = ref(0);
const field = useTemplateRef("field");
const other = useTemplateRef("other");
watch(message, (text) => field.value.setCustomValidity(text));
</script>

<template>
  <div :style="{ width: 300, height: 300, display: 'flex', flex_direction: 'column' }">
    <input id="field" ref="field" class="field" @invalid="reports += 1" />
    <input ref="other" required :oninvalid="() => (checks += 1)" />
    <div id="block" :style="{ width: 40, height: 20 }" @click="message = 'taken'" />
    <div id="report" :style="{ width: 40, height: 20 }" @click="field.reportValidity()" />
    <div id="check" :style="{ width: 40, height: 20 }" @click="other.checkValidity()" />
    <div id="reports">{{ reports }}</div>
    <div id="checks">{{ checks }}</div>
  </div>
</template>

<style>
.field {
  width: 80px;
}

.field:invalid {
  width: 50px;
}
</style>
