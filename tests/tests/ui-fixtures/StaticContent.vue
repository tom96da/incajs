<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { ref } from "vue";

const label = ref("dynamic");
</script>

<template>
  <div id="root" :style="{ display: 'flex', flex_direction: 'column' }">
    <div id="before">{{ label }}</div>
    <p id="p1">1</p>
    <p id="p2">2</p>
    <p id="p3">3</p>
    <p id="p4">4</p>
    <p id="p5">5</p>
    <p id="p6">6</p>
    <p id="p7">7</p>
    <p id="p8">8</p>
    <p id="p9">9</p>
    <p id="p10">10</p>
    <p id="p11">11</p>
    <p id="p12">12</p>
    <p id="p13">13</p>
    <p id="p14">14</p>
    <p id="p15">15</p>
    <p id="p16">16</p>
    <p id="p17">17</p>
    <p id="p18">18</p>
    <p id="p19">19</p>
    <p id="p20">20</p>
    <div id="after">{{ label }}</div>
  </div>
</template>
