<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<!--
  Vue port of crates/inca-host/examples/click_counter.rs: a clickable,
  bordered box whose label counts up — the JS-side reactivity/event-dispatch
  counterpart to hello_world's purely static tree.
-->
<script setup>
import { computed, ref } from "vue";

const clicks = ref(0);
const label = computed(() =>
  clicks.value === 0 ? "Click me!" : `Clicked ${clicks.value} time(s)`,
);

function onClick() {
  clicks.value += 1;
}
</script>

<template>
  <div
    :style="{
      display: 'flex',
      justifyContent: 'center',
      alignItems: 'center',
      width: 300,
      height: 150,
      backgroundColor: '#505050',
      borderWidth: 1,
      borderColor: '#0000ff',
      borderRadius: 8,
      color: '#ffffff',
      fontSize: 20,
    }"
    @click="onClick"
  >
    {{ label }}
  </div>
</template>

<style>
html {
  width: 300px;
  height: 150px;
}
</style>
