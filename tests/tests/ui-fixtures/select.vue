<script setup>
import { onMounted, ref } from "vue";

const picked = ref("a");
const second = ref(null);
const secondId = ref(0);

onMounted(() => {
  secondId.value = second.value.__node_id;
});
</script>

<template>
  <div>
    <select id="pick" v-model="picked">
      <option value="a">first</option>
      <option ref="second" value="b">second</option>
    </select>
    <!-- The snapshot holds no node for an option, so the app hands its id over. -->
    <p id="second-id">{{ secondId }}</p>
    <p id="mirror">{{ picked }}</p>
  </div>
</template>
