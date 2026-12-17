<script setup lang="ts">
// Playback and DRO bar in the viewport column (spec 8.2, M1b step 5). Ported from the mockup's
// PlaybackBar.vue. The cursor and the timing come from playback.ts; the paths from toolpaths.ts.
import { computed, onBeforeUnmount } from "vue";
import { useBrowserStore } from "../browser";
import { session } from "../session";
import {
  SPEEDS,
  cursor,
  currentTime,
  endPos,
  nextBlock,
  pause,
  play,
  prevBlock,
  seek,
  toEnd,
  toStart,
  toggle,
  totalTime,
} from "../playback";
import { selectedToolpath, selectedToolpathError } from "../toolpaths";

const browser = useBrowserStore();

const selectedOp = computed(() => session.summary?.operations.find((o) => o.id === browser.selectedId) ?? null);

const mmss = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
const num = (v: number) => v.toFixed(3).padStart(8);

// The label names the operation and the block under the cursor, or why there is no path. The
// full operation name is the tooltip, so the label stays short.
const label = computed(() => {
  if (!browser.selectedId) return "No operation selected";
  const id = browser.selectedId;
  if (!selectedToolpath.value) return selectedToolpathError.value ? `${id}: no toolpath` : `${id}: loading`;
  const c = cursor.value;
  return c ? `${id} · block ${c.block} / ${c.blockCount}` : id;
});
const labelTip = computed(() => {
  const op = selectedOp.value;
  return op ? `${op.id} ${op.name}` : selectedToolpathError.value;
});

onBeforeUnmount(pause);
</script>

<template>
  <div class="playback">
    <button class="pb" title="Back to the start of the operation" :disabled="!selectedToolpath" @click="toStart">«</button>
    <button class="pb" title="Back to the previous G-code block end" :disabled="!selectedToolpath" @click="prevBlock">‹</button>
    <button
      class="pb primary"
      :title="play.playing ? 'Pause' : 'Play'"
      :disabled="!selectedToolpath"
      @click="toggle"
    >
      {{ play.playing ? '⏸' : '▶' }}
    </button>
    <button class="pb" title="Forward to the next G-code block end" :disabled="!selectedToolpath" @click="nextBlock">›</button>
    <button class="pb" title="Forward to the end of the operation" :disabled="!selectedToolpath" @click="toEnd">»</button>
    <input
      class="scrub"
      type="range"
      min="0"
      :max="endPos"
      step="any"
      :value="play.pos"
      :disabled="!selectedToolpath"
      @input="seek(Number(($event.target as HTMLInputElement).value))"
    />
    <span class="time">{{ mmss(currentTime) }} / {{ mmss(totalTime) }}</span>
    <select v-model.number="play.speed" class="speed" title="Playback speed, as a multiple of the estimated machining time">
      <option v-for="s in SPEEDS" :key="s" :value="s">{{ s }}×</option>
    </select>
    <span class="dro" title="Position of the cursor (DRO)">
      <template v-if="cursor">
        <b>X</b>{{ num(cursor.x) }}
        <b>Y</b>{{ num(cursor.y) }}
        <b>Z</b>{{ num(cursor.z) }}
        <span class="mode" :class="{ rapid: cursor.rapid }">{{ cursor.rapid ? 'G0' : 'G1' }}</span>
      </template>
    </span>
    <span class="pos-label" :title="labelTip">{{ label }}</span>
  </div>
</template>
