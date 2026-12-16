<script setup>
import { computed, onBeforeUnmount, watch } from 'vue';
import { store, selectedOp, selectedPath } from '../state.js';
import { pause, toggle, nextBlock, prevBlock, toStart, toEnd, seek, lastIndex, currentTime, totalTime } from '../playback.js';

const speeds = [1, 5, 10, 20, 50];
const k = computed(() => Math.max(0, Math.min(Math.floor(store.play.pos) || 0, selectedPath.value.length - 1)));
const cur = computed(() => {
  const pts = selectedPath.value;
  if (!pts.length) return { x: 0, y: 0, z: 0, rapid: true };
  const a = pts[k.value];
  const b = pts[Math.min(k.value + 1, pts.length - 1)];
  const f = store.play.pos - k.value;
  return { x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f, z: a.z + (b.z - a.z) * f, rapid: b.rapid };
});
const mmss = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;

watch(selectedPath, pause);
onBeforeUnmount(pause);
</script>

<template>
  <div class="playback">
    <button class="pb" title="Back to the start of the operation" @click="toStart">«</button>
    <button class="pb" title="Back to the previous G-code block end" @click="prevBlock">‹</button>
    <button class="pb primary" :title="store.play.playing ? 'Pause' : 'Play'" @click="toggle">
      {{ store.play.playing ? '⏸' : '▶' }}
    </button>
    <button class="pb" title="Forward to the next G-code block end" @click="nextBlock">›</button>
    <button class="pb" title="Forward to the end of the operation" @click="toEnd">»</button>
    <input
      class="scrub"
      type="range"
      min="0"
      :max="lastIndex"
      step="any"
      :value="store.play.pos"
      @input="seek(Number($event.target.value))"
    />
    <span class="time">{{ mmss(currentTime) }} / {{ mmss(totalTime) }}</span>
    <select v-model.number="store.play.speed" class="speed" title="Playback speed, as a multiple of real machining time">
      <option v-for="s in speeds" :key="s" :value="s">{{ s }}×</option>
    </select>
    <span class="dro" title="Position of the cursor (DRO)">
      <b>X</b>{{ cur.x.toFixed(3).padStart(8) }}
      <b>Y</b>{{ cur.y.toFixed(3).padStart(8) }}
      <b>Z</b>{{ cur.z.toFixed(3).padStart(8) }}
      <span class="mode" :class="{ rapid: cur.rapid }">{{ cur.rapid ? 'G0' : 'G1' }}</span>
    </span>
    <span class="pos-label">
      {{ selectedOp ? `${selectedOp.id} · block ${k + 1} / ${selectedPath.length}` : 'No operation selected' }}
    </span>
  </div>
</template>
