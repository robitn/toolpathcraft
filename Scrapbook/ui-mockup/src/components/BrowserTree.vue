<script setup>
import { computed, ref } from 'vue';
import {
  store, locked, moveOp, toolById, TOOL_TYPES,
} from '../state.js';
import BrowserItem from './BrowserItem.vue';
import iSetup from '../ribbon-icons/08-setup-folder.svg';
import iStock from '../ribbon-icons/12-stock-placeholder.svg';
import iMachine from '../ribbon-icons/17-machine-profile-placeholder.svg';
import iHold from '../ribbon-icons/18-workholding-placeholder.svg';
import iOps from '../ribbon-icons/01-2d-operations.svg';
import iTools from '../ribbon-icons/09-tool-library.svg';
import iOrigin from '../icons/origin.svg';
import iOffset from '../icons/offset.svg';
import chev from '../icons/chev.svg';

const setupOpen = ref(true);
const opsOpen = ref(true);
const machine = computed(() => store.machines[0]);
const dragFrom = ref(null);
const dropAt = ref(null);
const byTool = computed(() => {
  const groups = new Map();
  for (const op of store.ops) {
    const t = toolById(op.toolId);
    const key = t ? t.id : 'none';
    if (!groups.has(key)) groups.set(key, { tool: t, ops: [] });
    groups.get(key).ops.push(op);
  }
  return [...groups.values()].sort((a, b) => (a.tool?.number ?? 999) - (b.tool?.number ?? 999));
});
const sequence = computed(() => store.ui.view === 'sequence');

function setView(v) {
  if (locked.value) return;
  store.ui.view = v;
}
function onDragStart(i, e) {
  if (locked.value || !sequence.value) { e.preventDefault(); return; }
  dragFrom.value = i;
}
function onDrop(i) {
  if (dragFrom.value !== null) moveOp(dragFrom.value, i);
  dragFrom.value = null;
  dropAt.value = null;
}
function openLibrary(which) {
  if (locked.value || store.dialog) return;
  store.dialog = which;
}
</script>

<template>
  <aside class="tree" :class="{ locked }" :aria-disabled="locked">
    <div class="tree-title">Browser</div>

    <!-- Root: the Setup. It contains the stock, machine, origin, and the operations. -->
    <div class="tnode">
      <div class="trow root" @click="setupOpen = !setupOpen">
        <button class="ibtn chev" :class="{ open: setupOpen }" :aria-expanded="setupOpen" title="Collapse or expand the setup" @click.stop="setupOpen = !setupOpen">
          <img :src="chev" alt="" width="16" height="16" />
        </button>
        <img :src="iSetup" alt="" width="16" height="16" />
        <span class="tname">Setup 1</span>
        <span class="muted small">Top (Z+)</span>
      </div>

      <div v-if="setupOpen" class="tchildren">
        <div class="trow" title="Stock is shown as an outline only; material removal is S2 (D-36)">
          <img :src="iStock" alt="" width="16" height="16" />
          <span class="tname">Stock</span>
          <span class="tval">Block 60 × 44 × 18 mm</span>
        </div>
        <div class="trow link" :class="{ dis: locked }" title="Open the Machine Profile Manager" @click="openLibrary('machines')">
          <img :src="iMachine" alt="" width="16" height="16" />
          <span class="tname">Machine</span>
          <span class="tval">{{ machine?.name ?? 'None' }}</span>
        </div>
        <div class="trow" title="Work coordinate system of this setup">
          <img :src="iOrigin" alt="" width="16" height="16" />
          <span class="tname">Origin</span>
          <span class="tval">WCS G54 · Z+ up</span>
        </div>
        <div class="trow dis" title="Workholding / fixture library. S2 (OD-16); not in this mockup.">
          <img :src="iHold" alt="" width="16" height="16" />
          <span class="tname">Work holding</span>
          <span class="tval">Fixture library · S2</span>
        </div>
        <div class="trow dis" title="Offset between the stock and the part. Not in this mockup.">
          <img :src="iOffset" alt="" width="16" height="16" />
          <span class="tname">Stock offset</span>
          <span class="tval">Stock to part · tbd</span>
        </div>

        <div class="trow ophead">
          <button class="ibtn chev" :class="{ open: opsOpen }" :aria-expanded="opsOpen" title="Collapse or expand the operations" @click="opsOpen = !opsOpen">
            <img :src="chev" alt="" width="16" height="16" />
          </button>
          <img :src="iOps" alt="" width="16" height="16" />
          <span class="tname">Operations <span class="muted">({{ store.ops.length }})</span></span>
          <span class="seg" role="group" aria-label="Operations view">
            <button :class="{ on: sequence }" :disabled="locked" title="Program order. Drag to reorder." @click="setView('sequence')">Sequence</button>
            <button :class="{ on: !sequence }" :disabled="locked" title="Grouped by tool. Display only." @click="setView('by-tool')">By tool</button>
          </span>
        </div>

        <div v-if="opsOpen" class="tchildren ops">
          <template v-if="sequence">
            <BrowserItem
              v-for="(op, i) in store.ops"
              :key="op.id"
              :op="op"
              :selected="op.id === store.selectedId"
              :class="{ dropping: dropAt === i }"
              draggable="true"
              @dragstart="onDragStart(i, $event)"
              @dragover.prevent="dropAt = i"
              @dragleave="dropAt = null"
              @drop.prevent="onDrop(i)"
            />
          </template>
          <template v-else>
            <div v-for="g in byTool" :key="g.tool?.id ?? 'none'" class="group">
              <div class="leaf grp">
                {{ g.tool ? `T${g.tool.number} · ${g.tool.name} (${TOOL_TYPES[g.tool.type]})` : 'No tool' }}
              </div>
              <BrowserItem v-for="op in g.ops" :key="op.id" :op="op" :selected="op.id === store.selectedId" indent />
            </div>
            <div class="leaf muted small">Display only. Reorder in Sequence view.</div>
          </template>
        </div>
      </div>
    </div>

    <!-- The tool library belongs to the user, not to a setup. -->
    <div class="tfoot">
      <div class="trow link" :class="{ dis: locked }" @click="openLibrary('tools')">
        <img :src="iTools" alt="" width="16" height="16" />
        <span class="tname">Tool Library</span>
        <span class="tval">{{ store.tools.length }} tools</span>
      </div>
    </div>
  </aside>
</template>
