<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

<template>
  <div id="content" :style="{ width: 100, height: 40 }">
    <Teleport to="body">
      <div id="teleported" :style="{ width: 60, height: 20 }">Teleported</div>
    </Teleport>
  </div>
</template>
