<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<script setup>
import { ref } from "vue";

const single = ref(true);
const multi = ref(true);
const singleHolder = ref(null);
const multiHolder = ref(null);
const editSingle = () => {
  singleHolder.value.children[0].children[0].children[0].textContent = "changed";
};
const editMulti = () => {
  multiHolder.value.children[0].textContent = "changed";
};
</script>

<template>
  <div :style="{ display: 'flex', flex_direction: 'column' }">
    <div id="edit-single" :style="{ width: 100, height: 30 }" @click="editSingle">Edit</div>
    <div id="toggle-single" :style="{ width: 100, height: 30 }" @click="single = !single">
      Toggle
    </div>
    <div id="edit-multi" :style="{ width: 100, height: 30 }" @click="editMulti">Edit</div>
    <div id="toggle-multi" :style="{ width: 100, height: 30 }" @click="multi = !multi">Toggle</div>
    <div id="single-holder" ref="singleHolder">
      <div v-if="single">
        <div id="block">
          <p>1</p>
          <p>2</p>
          <p>3</p>
          <p>4</p>
          <p>5</p>
          <p>6</p>
          <p>7</p>
          <p>8</p>
          <p>9</p>
          <p>10</p>
          <p>11</p>
          <p>12</p>
          <p>13</p>
          <p>14</p>
          <p>15</p>
          <p>16</p>
          <p>17</p>
          <p>18</p>
          <p>19</p>
          <p>20</p>
        </div>
      </div>
    </div>
    <div id="multi-holder" ref="multiHolder">
      <template v-if="multi">
        <p>1</p>
        <p>2</p>
        <p>3</p>
        <p>4</p>
        <p>5</p>
        <p>6</p>
        <p>7</p>
        <p>8</p>
        <p>9</p>
        <p>10</p>
        <p>11</p>
        <p>12</p>
        <p>13</p>
        <p>14</p>
        <p>15</p>
        <p>16</p>
        <p>17</p>
        <p>18</p>
        <p>19</p>
        <p>20</p>
      </template>
    </div>
  </div>
</template>
