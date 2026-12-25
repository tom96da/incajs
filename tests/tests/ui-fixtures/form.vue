<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { ref } from "vue";

const on = ref(false);
const picks = ref([]);
const answer = ref("no");
const choice = ref(0);
const kind = ref("checkbox");
const dynamic = ref(false);
const initial = "Ada";
const name = ref(initial);
const submits = ref(0);
const field = ref();
const shown = ref("");
const bound = ref("1234");
const boundField = ref();
const shownBound = ref("");
</script>

<template>
  <div :style="{ width: 300, height: 600, display: 'flex', flex_direction: 'column' }">
    <input id="on" v-model="on" type="checkbox" />
    <div id="on-mirror">{{ JSON.stringify(on) }}</div>
    <input id="one" v-model="picks" type="checkbox" :value="1" />
    <input id="two" v-model="picks" type="checkbox" :value="2" />
    <div id="picks-mirror">{{ JSON.stringify(picks) }}</div>
    <input id="answer" v-model="answer" type="checkbox" true-value="yes" false-value="no" />
    <div id="answer-mirror">{{ answer }}</div>
    <input id="first" v-model="choice" type="radio" name="choice" :value="1" />
    <input id="second" v-model="choice" type="radio" name="choice" :value="2" />
    <div id="choice-mirror">{{ JSON.stringify(choice) }}</div>
    <input id="dynamic" v-model="dynamic" :type="kind" />
    <div id="dynamic-mirror">{{ JSON.stringify(dynamic) }}</div>
    <form @submit.prevent="submits++">
      <input id="name" ref="field" v-model="name" :defaultValue="initial" :style="{ width: 200 }" />
      <input id="bound" ref="boundField" :value="bound" />
      <button id="send">send</button>
      <button id="reset" type="reset">reset</button>
    </form>
    <button id="read" @click="shown = field.value">read</button>
    <div id="shown">{{ shown }}</div>
    <button id="read-bound" @click="shownBound = boundField.value">read bound</button>
    <div id="shown-bound">{{ shownBound }}</div>
    <div id="submits">{{ submits }}</div>
  </div>
</template>
