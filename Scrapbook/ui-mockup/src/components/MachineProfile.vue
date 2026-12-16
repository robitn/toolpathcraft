<script setup>
import { computed, ref, watch } from 'vue';
import { store, saveMachine, duplicateMachine, deleteMachine } from '../state.js';
import NumField from './NumField.vue';

const TABS = ['Controller', 'Travel', 'Spindle', 'Rotary', 'Margins', 'Strategies'];
const tab = ref('Controller');
const selId = ref(store.machines[0]?.id ?? null);
const draft = ref(null);
const errors = ref([]);
const notice = ref('');

watch(selId, (id) => {
  const m = store.machines.find((x) => x.id === id);
  draft.value = m ? JSON.parse(JSON.stringify(m)) : null;
  errors.value = [];
  notice.value = '';
}, { immediate: true });

const dirty = computed(() => {
  if (!draft.value) return false;
  const m = store.machines.find((x) => x.id === selId.value);
  return JSON.stringify(draft.value) !== JSON.stringify(m);
});

function save() {
  errors.value = saveMachine(draft.value);
  notice.value = errors.value.length ? '' : 'Saved.';
}
function onDup() {
  const id = duplicateMachine(selId.value);
  if (id) selId.value = id;
}
function onDelete() {
  const msg = deleteMachine(selId.value);
  if (msg) { notice.value = msg; return; }
  selId.value = store.machines[0]?.id ?? null;
}
function close() { store.dialog = null; }
</script>

<template>
  <div class="modal-back" @mousedown.self="close">
    <div class="dialog" role="dialog" aria-label="Machine Profile Manager">
      <header class="dlg-head">
        <strong>Machine Profile Manager</strong>
        <span class="muted small">profiles/&lt;id&gt;.json · user folder</span>
        <span class="spacer"></span>
        <button class="ghost" aria-label="Close" @click="close">✕</button>
      </header>

      <div class="dlg-cols">
        <aside class="dlg-list">
          <div class="list">
            <button v-for="m in store.machines" :key="m.id" class="list-item" :class="{ on: m.id === selId }" @click="selId = m.id">
              <span class="tname">{{ m.name }}</span>
            </button>
          </div>
          <div class="list-actions">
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
          </div>

          <div class="card-tabs">
            <button v-for="t in TABS" :key="t" :class="{ on: tab === t, dim: t === 'Rotary' }" @click="tab = t">{{ t }}</button>
          </div>

          <div class="ed-body">
            <template v-if="tab === 'Controller'">
              <label class="field"><span class="lbl">Dialect</span>
                <select v-model="draft.dialect"><option value="centroid.rhai">centroid.rhai</option></select>
              </label>
              <label class="field"><span class="lbl">Native units</span>
                <select v-model="draft.nativeUnits"><option value="mm">mm</option><option value="in">in</option></select>
              </label>
              <label class="field"><span class="lbl">G0 interpolation</span>
                <select v-model="draft.g0Interpolation"><option value="per_axis">per_axis (conservative)</option><option value="linear">linear</option></select>
              </label>
              <label class="field"><span class="lbl">Retract style</span>
                <select v-model="draft.retractStyle"><option value="G53_G0_Z0">G53 G0 Z0</option><option value="clearance_plane">clearance plane</option></select>
              </label>
              <label class="field"><span class="lbl">Arc format</span>
                <select disabled><option>IJK only (D-29)</option></select>
              </label>
            </template>

            <template v-else-if="tab === 'Travel'">
              <NumField label="X min" unit="mm" :modelValue="draft.travel.x[0]" @update:modelValue="(v) => (draft.travel.x[0] = v)" />
              <NumField label="X max" unit="mm" :modelValue="draft.travel.x[1]" @update:modelValue="(v) => (draft.travel.x[1] = v)" />
              <NumField label="Y min" unit="mm" :modelValue="draft.travel.y[0]" @update:modelValue="(v) => (draft.travel.y[0] = v)" />
              <NumField label="Y max" unit="mm" :modelValue="draft.travel.y[1]" @update:modelValue="(v) => (draft.travel.y[1] = v)" />
              <NumField label="Z min" unit="mm" :modelValue="draft.travel.z[0]" @update:modelValue="(v) => (draft.travel.z[0] = v)" />
              <NumField label="Z max" unit="mm" :modelValue="draft.travel.z[1]" @update:modelValue="(v) => (draft.travel.z[1] = v)" />
              <NumField label="Home X" unit="mm" :modelValue="draft.home[0]" @update:modelValue="(v) => (draft.home[0] = v)" />
              <NumField label="Home Y" unit="mm" :modelValue="draft.home[1]" @update:modelValue="(v) => (draft.home[1] = v)" />
              <NumField label="Home Z" unit="mm" :modelValue="draft.home[2]" @update:modelValue="(v) => (draft.home[2] = v)" />
              <p class="muted small full">Values are placeholders until measured on the machine (spec 7.2 note).</p>
            </template>

            <template v-else-if="tab === 'Spindle'">
              <NumField label="Nose diameter" unit="mm" :modelValue="draft.spindleNose.diameter" @update:modelValue="(v) => (draft.spindleNose.diameter = v)" />
              <NumField label="Gauge length" unit="mm" :modelValue="draft.spindleNose.gauge" @update:modelValue="(v) => (draft.spindleNose.gauge = v)" />
              <NumField label="Rapid feed" unit="mm/min" step="10" :modelValue="draft.rapidFeed" @update:modelValue="(v) => (draft.rapidFeed = v)" />
              <p class="muted small full">Nose geometry is used from S2 (Section 5.5).</p>
            </template>

            <template v-else-if="tab === 'Rotary'">
              <div class="tbd full">Rotary axes are S3 (M4). Greyed in S1; nothing to edit here.</div>
              <label class="check dim"><input type="checkbox" disabled /> Rotary enabled (S3)</label>
            </template>

            <template v-else-if="tab === 'Margins'">
              <NumField label="Retract margin" unit="mm" :modelValue="draft.margins.retract" @update:modelValue="(v) => (draft.margins.retract = v)" />
              <NumField label="Flute margin" unit="mm" :modelValue="draft.margins.flute" @update:modelValue="(v) => (draft.margins.flute = v)" />
              <NumField label="Angle tolerance" unit="°" step="0.01" :modelValue="draft.margins.angleTol" @update:modelValue="(v) => (draft.margins.angleTol = v)" />
              <NumField label="Grid" unit="mm" step="0.01" :modelValue="draft.margins.grid" @update:modelValue="(v) => (draft.margins.grid = v)" />
            </template>

            <template v-else>
              <label class="check"><input v-model="draft.strategies.contour" type="checkbox" /> Contour</label>
              <label class="check"><input v-model="draft.strategies.pocketContourParallel" type="checkbox" /> Pocket: contour-parallel</label>
              <label class="check"><input v-model="draft.strategies.drillCycle" type="checkbox" /> Drill: cycle</label>
            </template>
          </div>

          <ul v-if="errors.length" class="errors">
            <li v-for="e in errors" :key="e">{{ e }}</li>
          </ul>

          <footer class="dlg-foot">
            <span class="muted small">{{ notice || (dirty ? 'Unsaved changes.' : '') }}</span>
            <span class="spacer"></span>
            <button @click="close">Close</button>
            <button class="primary" :disabled="!dirty" @click="save">Save</button>
          </footer>
        </section>
      </div>
    </div>
  </div>
</template>
