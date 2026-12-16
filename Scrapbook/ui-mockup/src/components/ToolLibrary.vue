<script setup>
import { computed, ref, watch } from 'vue';
import {
  store, TOOL_TYPES, saveTool, addTool, duplicateTool, deleteTool, toolById,
} from '../state.js';
import NumField from './NumField.vue';

const TABS = ['Cutter', 'Holder', 'Speeds'];
const filter = ref('');
const units = ref('mm');
const tab = ref('Cutter');
const selId = ref(store.tools[0]?.id ?? null);
const draft = ref(null);
const errors = ref([]);
const notice = ref('');

const list = computed(() => store.tools
  .filter((t) => `${t.number} ${t.name}`.toLowerCase().includes(filter.value.toLowerCase()))
  .slice()
  .sort((a, b) => a.number - b.number));

const dirty = computed(() => {
  if (!draft.value || !selId.value) return false;
  return JSON.stringify(draft.value) !== JSON.stringify(toolById(selId.value));
});

watch(selId, (id) => {
  const t = toolById(id);
  draft.value = t ? JSON.parse(JSON.stringify(t)) : null;
  errors.value = [];
  notice.value = '';
}, { immediate: true });

// Length fields are stored in mm. The header switch changes display only.
const step = computed(() => (units.value === 'in' ? 0.001 : 0.01));
const toD = (mm) => (units.value === 'in' ? +(mm / 25.4).toFixed(4) : mm);
const fromD = (v) => (units.value === 'in' ? v * 25.4 : v);

function save() {
  if (!draft.value) return;
  errors.value = saveTool(draft.value);
  notice.value = errors.value.length ? '' : 'Saved.';
}
function onNew() {
  const id = addTool();
  if (store.tools.some((t) => t.id === id)) selId.value = id;
}
function onDup() {
  const id = duplicateTool(selId.value);
  if (id) selId.value = id;
}
function onDelete() {
  const msg = deleteTool(selId.value);
  if (msg) { notice.value = msg; return; }
  selId.value = store.tools[0]?.id ?? null;
}
function addSegment() {
  draft.value.holder.segments.push({ height: 10, lower: 20, upper: 20 });
}
function removeSegment(i) {
  draft.value.holder.segments.splice(i, 1);
}
function close() { store.dialog = null; }
</script>

<template>
  <div class="modal-back" @mousedown.self="close">
    <div class="dialog" role="dialog" aria-label="Tool Library Manager">
      <header class="dlg-head">
        <strong>Tool Library Manager</strong>
        <span class="muted small">tool-library.json · user folder</span>
        <span class="spacer"></span>
        <button class="ghost" aria-label="Close" @click="close">✕</button>
      </header>

      <div class="dlg-cols">
        <aside class="dlg-list">
          <input v-model="filter" class="filter" placeholder="Filter tools" />
          <div class="list">
            <button
              v-for="t in list"
              :key="t.id"
              class="list-item"
              :class="{ on: t.id === selId }"
              @click="selId = t.id"
            >
              <span class="tn">T{{ t.number }}</span>
              <span class="tname">{{ t.name }}</span>
              <small class="muted">{{ TOOL_TYPES[t.type] }}</small>
            </button>
          </div>
          <div class="list-actions">
            <button @click="onNew">New</button>
            <button :disabled="!selId" @click="onDup">Duplicate</button>
            <button :disabled="!selId" @click="onDelete">Delete</button>
          </div>
        </aside>

        <section v-if="draft" class="dlg-editor">
          <div class="ed-head">
            <label class="field grow">
              <span class="lbl">Name</span>
              <input v-model="draft.name" />
            </label>
            <NumField label="T number" :modelValue="draft.number" step="1" @update:modelValue="(v) => (draft.number = v)" />
            <label class="field">
              <span class="lbl">Type</span>
              <select v-model="draft.type">
                <option v-for="(label, key) in TOOL_TYPES" :key="key" :value="key">{{ label }}</option>
              </select>
            </label>
            <div class="seg units" role="group" aria-label="Entry units">
              <button :class="{ on: units === 'mm' }" @click="units = 'mm'">mm</button>
              <button :class="{ on: units === 'in' }" @click="units = 'in'">in</button>
            </div>
          </div>

          <div class="card-tabs">
            <button v-for="t in TABS" :key="t" :class="{ on: tab === t }" @click="tab = t">{{ t }}</button>
          </div>

          <div class="ed-body">
            <template v-if="tab === 'Cutter'">
              <NumField label="Diameter" :unit="units" :step="step" :modelValue="toD(draft.diameter)" @update:modelValue="(v) => (draft.diameter = fromD(v))" />
              <NumField
                v-if="draft.type === 'flat_endmill'"
                label="Corner radius"
                :unit="units"
                :step="step"
                :modelValue="toD(draft.cornerRadius)"
                @update:modelValue="(v) => (draft.cornerRadius = fromD(v))"
              />
              <NumField label="Flute length" :unit="units" :step="step" :modelValue="toD(draft.fluteLength)" @update:modelValue="(v) => (draft.fluteLength = fromD(v))" />
              <NumField label="Overall length" :unit="units" :step="step" :modelValue="toD(draft.overallLength)" @update:modelValue="(v) => (draft.overallLength = fromD(v))" />
              <NumField label="Shank Ø" :unit="units" :step="step" :modelValue="toD(draft.shankDiameter)" @update:modelValue="(v) => (draft.shankDiameter = fromD(v))" />
            </template>

            <template v-else-if="tab === 'Holder'">
              <NumField label="Gauge length" :unit="units" :step="step" :modelValue="toD(draft.holder.gaugeLength)" @update:modelValue="(v) => (draft.holder.gaugeLength = fromD(v))" />
              <table class="seg-table">
                <thead><tr><th>Height</th><th>Lower Ø</th><th>Upper Ø</th><th></th></tr></thead>
                <tbody>
                  <tr v-for="(s, i) in draft.holder.segments" :key="i">
                    <td><input v-model.number="s.height" type="number" :step="step" /></td>
                    <td><input v-model.number="s.lower" type="number" :step="step" /></td>
                    <td><input v-model.number="s.upper" type="number" :step="step" /></td>
                    <td><button class="ghost" @click="removeSegment(i)">Remove</button></td>
                  </tr>
                  <tr v-if="!draft.holder.segments.length"><td colspan="4" class="muted small">No segments. Holder is a plain cylinder.</td></tr>
                </tbody>
              </table>
              <button @click="addSegment">Add segment</button>
            </template>

            <template v-else>
              <div class="tbd">
                Speeds fields are TBD. The owner will define them. Nothing is stored here yet.
              </div>
            </template>
          </div>

          <ul v-if="errors.length" class="errors">
            <li v-for="e in errors" :key="e">{{ e }}</li>
          </ul>

          <footer class="dlg-foot">
            <span class="muted small">{{ notice || (dirty ? 'Unsaved changes. Save commits them as one undo step.' : '') }}</span>
            <span class="spacer"></span>
            <button @click="close">Close</button>
            <button class="primary" :disabled="!dirty" @click="save">Save</button>
          </footer>
        </section>
        <section v-else class="dlg-editor muted">Pick a tool or press New.</section>
      </div>
    </div>
  </div>
</template>
