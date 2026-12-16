<script setup>
import { reactive, ref } from 'vue';
import orbit from '../icons/nav-orbit.svg';
import pan from '../icons/nav-pan.svg';
import zoom from '../icons/nav-zoom.svg';
import fit from '../icons/nav-fit.svg';
import grid from '../icons/disp-grid.svg';
import axes from '../icons/disp-axes.svg';
import stock from '../icons/disp-stock.svg';
import part from '../icons/disp-part.svg';
import toolpath from '../icons/disp-toolpath.svg';

const emit = defineEmits(['mode', 'fit', 'display']);

// Navigation: the left mouse button does one of these. Right and middle buttons and the wheel always work.
const modes = [
  { id: 'orbit', icon: orbit, tip: 'Orbit: left-drag rotates the view' },
  { id: 'pan', icon: pan, tip: 'Pan: left-drag moves the view' },
  { id: 'zoom', icon: zoom, tip: 'Zoom: left-drag zooms the view' },
];
const mode = ref('orbit');
function setMode(id) { mode.value = id; emit('mode', id); }

// Display settings: show or hide parts of the workspace.
const items = [
  { id: 'grid', icon: grid, tip: 'Grid' },
  { id: 'axes', icon: axes, tip: 'Axes' },
  { id: 'stock', icon: stock, tip: 'Stock outline' },
  { id: 'part', icon: part, tip: 'Part' },
  { id: 'toolpath', icon: toolpath, tip: 'Toolpath' },
];
const shown = reactive({ grid: true, axes: true, stock: true, part: true, toolpath: true });
function toggle(id) { shown[id] = !shown[id]; emit('display', id, shown[id]); }
</script>

<template>
  <div class="vpbar" role="toolbar" aria-label="Viewport">
    <div class="vpbar-group" role="group" aria-label="Navigation">
      <button
        v-for="m in modes" :key="m.id" class="vpbtn" :class="{ on: mode === m.id }"
        :title="m.tip" :aria-pressed="mode === m.id" @click="setMode(m.id)"
      ><img :src="m.icon" alt="" width="24" height="24" /></button>
      <button class="vpbtn" title="Zoom to fit" @click="emit('fit')"><img :src="fit" alt="" width="24" height="24" /></button>
    </div>
    <div class="vpbar-sep"></div>
    <div class="vpbar-group" role="group" aria-label="Display settings">
      <button
        v-for="d in items" :key="d.id" class="vpbtn" :class="{ on: shown[d.id] }"
        :title="d.tip + (shown[d.id] ? ': shown' : ': hidden')" :aria-pressed="shown[d.id]" @click="toggle(d.id)"
      ><img :src="d.icon" alt="" width="24" height="24" /></button>
    </div>
  </div>
</template>
