<script setup lang="ts">
import { reactive, ref } from "vue";
import orbit from "../assets/icons/nav-orbit.svg";
import pan from "../assets/icons/nav-pan.svg";
import zoom from "../assets/icons/nav-zoom.svg";
import fit from "../assets/icons/nav-fit.svg";
import grid from "../assets/icons/disp-grid.svg";
import axes from "../assets/icons/disp-axes.svg";
import part from "../assets/icons/disp-part.svg";
import toolpath from "../assets/icons/disp-toolpath.svg";
import type { DisplayKey, NavMode } from "../viewport/scene";

// Ported from the mockup's ViewportBar.vue. The stock toggle is left out until Stock (S2).
const emit = defineEmits<{
  mode: [mode: NavMode];
  fit: [];
  display: [key: DisplayKey, on: boolean];
}>();

// Navigation: the left mouse button does one of these. Right and middle buttons and the wheel always work.
const modes: { id: NavMode; icon: string; tip: string }[] = [
  { id: "orbit", icon: orbit, tip: "Orbit: left-drag rotates the view" },
  { id: "pan", icon: pan, tip: "Pan: left-drag moves the view" },
  { id: "zoom", icon: zoom, tip: "Zoom: left-drag zooms the view" },
];
const mode = ref<NavMode>("orbit");
function setMode(id: NavMode) {
  mode.value = id;
  emit("mode", id);
}

// Display settings: show or hide parts of the workspace.
const items: { id: DisplayKey; icon: string; tip: string }[] = [
  { id: "grid", icon: grid, tip: "Grid" },
  { id: "axes", icon: axes, tip: "Axes" },
  { id: "part", icon: part, tip: "Part" },
  { id: "toolpath", icon: toolpath, tip: "Toolpath" },
];
const shown = reactive<Record<DisplayKey, boolean>>({ grid: true, axes: true, part: true, toolpath: true });
function toggle(id: DisplayKey) {
  shown[id] = !shown[id];
  emit("display", id, shown[id]);
}
</script>

<template>
  <div class="vpbar" role="toolbar" aria-label="Viewport">
    <div class="vpbar-group" role="group" aria-label="Navigation">
      <button
        v-for="m in modes"
        :key="m.id"
        class="vpbtn"
        :class="{ on: mode === m.id }"
        :title="m.tip"
        :aria-pressed="mode === m.id"
        @click="setMode(m.id)"
      ><img :src="m.icon" alt="" width="24" height="24" /></button>
      <button class="vpbtn" title="Zoom to fit" @click="emit('fit')"><img :src="fit" alt="" width="24" height="24" /></button>
    </div>
    <div class="vpbar-sep"></div>
    <div class="vpbar-group" role="group" aria-label="Display settings">
      <button
        v-for="d in items"
        :key="d.id"
        class="vpbtn"
        :class="{ on: shown[d.id] }"
        :title="d.tip + (shown[d.id] ? ': shown' : ': hidden')"
        :aria-pressed="shown[d.id]"
        @click="toggle(d.id)"
      ><img :src="d.icon" alt="" width="24" height="24" /></button>
    </div>
  </div>
</template>
