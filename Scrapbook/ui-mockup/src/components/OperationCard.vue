<script setup>
import { computed, onBeforeUnmount, ref } from 'vue';
import {
  store, opById, FIELDS, LABELS, COOLANT, TABS, TOOL_TYPES, tagFor, toolsFor,
  okCard, cancelCard, setDefaultForKind, restoreFactory, allKeys,
} from '../state.js';
import NumField from './NumField.vue';

const root = ref(null);
const card = computed(() => store.card);
const op = computed(() => (card.value ? opById(card.value.opId) : null));
const kind = computed(() => op.value?.kind);
const tabs = computed(() => (kind.value ? TABS.filter((t) => FIELDS[kind.value][t]) : []));
const fieldsNow = computed(() => (kind.value && card.value ? FIELDS[kind.value][card.value.tab] : []));
const tools = computed(() => (kind.value ? toolsFor(kind.value) : []));
const kindName = { pocket: 'Pocket', contour: 'Contour', drill: 'Drill' };
const dirty = computed(() => {
  if (!card.value || !op.value) return false;
  return JSON.stringify(op.value.params) !== JSON.stringify(card.value.draft) || op.value.toolId !== card.value.toolId;
});

let drag = null;
function onMove(e) {
  const vp = root.value?.parentElement?.getBoundingClientRect();
  if (!vp || !drag) return;
  const x = Math.min(Math.max(0, e.clientX - vp.left - drag.dx), vp.width - 120);
  const y = Math.min(Math.max(0, e.clientY - vp.top - drag.dy), vp.height - 60);
  store.ui.cardPos = { x: Math.round(x), y: Math.round(y) };
}
function endDrag() {
  drag = null;
  window.removeEventListener('pointermove', onMove);
  window.removeEventListener('pointerup', endDrag);
}
function startDrag(e) {
  const vp = root.value.parentElement.getBoundingClientRect();
  drag = { dx: e.clientX - vp.left - store.ui.cardPos.x, dy: e.clientY - vp.top - store.ui.cardPos.y };
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', endDrag);
}
onBeforeUnmount(endDrag);

function setDefault() {
  setDefaultForKind(kind.value, card.value.draft);
}
</script>

<template>
  <div
    v-if="card && op"
    ref="root"
    class="op-card"
    :style="{ left: store.ui.cardPos.x + 'px', top: store.ui.cardPos.y + 'px' }"
    role="dialog"
    aria-label="Operation card"
  >
    <div class="card-head" @pointerdown="startDrag" title="Drag to move">
      <strong>{{ op.id }} · {{ kindName[kind] }}</strong>
      <span class="grip">⠿</span>
    </div>

    <div class="card-tool">
      <label class="field">
        <span class="lbl">Tool</span>
        <select v-model="card.toolId">
          <option v-for="t in tools" :key="t.id" :value="t.id">
            T{{ t.number }} · {{ t.name }} ({{ TOOL_TYPES[t.type] }})
          </option>
        </select>
      </label>
    </div>

    <div class="card-tabs">
      <button
        v-for="t in tabs"
        :key="t"
        :class="{ on: card.tab === t }"
        @click="card.tab = t"
      >{{ t }}</button>
    </div>

    <div class="card-body">
      <template v-for="k in fieldsNow" :key="k">
        <label v-if="k === 'coolant'" class="field">
          <span class="lbl">{{ LABELS[k][0] }}</span>
          <select v-model="card.draft[k]">
            <option v-for="c in COOLANT" :key="c" :value="c">{{ c }}</option>
          </select>
          <span class="tag" :class="tagFor(kind, k, card.draft[k])">{{ tagFor(kind, k, card.draft[k]) }}</span>
        </label>
        <NumField
          v-else
          v-model="card.draft[k]"
          :label="LABELS[k][0]"
          :unit="LABELS[k][1]"
          :tag="tagFor(kind, k, card.draft[k])"
          :step="k === 'spindleRpm' || k.startsWith('feed') || k === 'heightFeed' ? 10 : 0.1"
        />
      </template>
    </div>

    <ul v-if="card.errors.length" class="errors">
      <li v-for="e in card.errors" :key="e">{{ e }}</li>
    </ul>

    <div class="card-defaults">
      <button class="ghost" title="Saves every field of this operation type as your default. Acts at once; not undoable." @click="setDefault">Set as default</button>
      <button class="ghost" title="Removes your saved defaults for this operation type. Acts at once; not undoable." @click="restoreFactory(kind)">Restore factory default</button>
    </div>

    <div class="card-foot">
      <span class="muted small">{{ dirty ? 'Staged. Not applied until OK.' : 'No changes.' }}</span>
      <span class="spacer"></span>
      <button @click="cancelCard">Cancel</button>
      <button class="primary" @click="okCard">OK</button>
    </div>
  </div>
</template>
