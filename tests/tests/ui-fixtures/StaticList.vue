<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { ref } from "vue";

const rows = ref([1, 2, 3]);
let next = 4;
const list = ref(null);
const reverse = () => rows.value.reverse();
const removeSecond = () => rows.value.splice(1, 1);
const add = () => rows.value.push(next++);
const edit = () => {
  list.value.children[0].children[1].textContent = "changed";
};
</script>

<template>
  <div :style="{ display: 'flex', flex_direction: 'column' }">
    <div id="reverse" :style="{ width: 100, height: 30 }" @click="reverse">Reverse</div>
    <div id="remove" :style="{ width: 100, height: 30 }" @click="removeSecond">Remove</div>
    <div id="add" :style="{ width: 100, height: 30 }" @click="add">Add</div>
    <div id="edit" :style="{ width: 100, height: 30 }" @click="edit">Edit</div>
    <ul id="list" ref="list">
      <li v-for="row in rows" :id="`row-${row}`" :key="row">
        <b>{{ row }}</b>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
        <i>s</i>
      </li>
    </ul>
  </div>
</template>
