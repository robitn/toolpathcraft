<script setup>
import { computed, nextTick, onBeforeUnmount, ref } from 'vue';
import {
  store, selectOp, openCard, deleteOp, duplicateOp, renameOp, toggleVisible, moveOp,
  opStatus, toolById, TOOL_TYPES,
} from '../state.js';
import iPocket from '../ribbon-icons/14-pocket-placeholder.svg';
import iContour from '../ribbon-icons/13-contour-placeholder.svg';
import iDrill from '../ribbon-icons/03-drill-operations.svg';
import stValid from '../icons/st-valid.svg';
import stWarn from '../icons/st-warning.svg';
import stError from '../icons/st-error.svg';
import eyeOn from '../icons/eye-on.svg';
import eyeOff from '../icons/eye-off.svg';
import more from '../icons/more.svg';
import chev from '../icons/chev.svg';

const props = defineProps({
  op: { type: Object, required: true },
  selected: { type: Boolean, default: false },
  indent: { type: Boolean, default: false },
});

const open = ref(false);
const renaming = ref(false);
const draftName = ref('');
const nameInput = ref(null);
const menu = ref(null);   // { x, y } while the menu is open

const kindIcon = { pocket: iPocket, contour: iContour, drill: iDrill }[props.op.kind];
const status = computed(() => opStatus(props.op));
const statusIcon = computed(() => ({ valid: stValid, warning: stWarn, error: stError })[status.value.state]);
const shown = computed(() => props.op.visible !== false);
const tool = computed(() => toolById(props.op.toolId));
const index = computed(() => store.ops.findIndex((o) => o.id === props.op.id));

function startRename() {
  closeMenu();
  draftName.value = props.op.name;
  renaming.value = true;
  nextTick(() => nameInput.value?.select());
}
function commitRename() {
  if (!renaming.value) return;
  renaming.value = false;
  if (draftName.value.trim() && draftName.value.trim() !== props.op.name) renameOp(props.op.id, draftName.value);
}
function cancelRename() { renaming.value = false; }

function onAway() { closeMenu(); }
function onKey(e) { if (e.key === 'Escape') closeMenu(); }
function openMenu(e) {
  const r = e.currentTarget.getBoundingClientRect();
  selectOp(props.op.id);
  menu.value = { x: Math.min(r.left, window.innerWidth - 180), y: Math.min(r.bottom + 2, window.innerHeight - 260) };
  setTimeout(() => {
    window.addEventListener('click', onAway);
    window.addEventListener('keydown', onKey);
  });
}
function closeMenu() {
  menu.value = null;
  window.removeEventListener('click', onAway);
  window.removeEventListener('keydown', onKey);
}
onBeforeUnmount(closeMenu);

function run(fn) { closeMenu(); fn(); }
</script>

<template>
  <div class="bitem" :class="{ sel: selected, off: !shown, indent }">
    <div
      class="brow"
      :title="`${op.id} ${op.name}. Double-click to edit.`"
      @click="selectOp(op.id)"
      @dblclick="renaming || openCard(op.id)"
    >
      <button class="ibtn chev" :class="{ open }" :title="open ? 'Hide the tool' : 'Show the tool'" :aria-expanded="open" @click.stop="open = !open">
        <img :src="chev" alt="" width="16" height="16" />
      </button>
      <img class="kind" :src="kindIcon" alt="" width="16" height="16" :title="op.kind" />
      <img class="stat" :src="statusIcon" alt="" width="16" height="16" :title="status.msg" />
      <span class="oid">{{ op.id }}</span>
      <input
        v-if="renaming"
        ref="nameInput"
        v-model="draftName"
        class="rename"
        @click.stop
        @dblclick.stop
        @keydown.enter="commitRename"
        @keydown.esc.stop="cancelRename"
        @blur="commitRename"
      />
      <span v-else class="oname">{{ op.name }}</span>
      <button class="ibtn" :title="shown ? 'Hide this toolpath' : 'Show this toolpath'" :aria-pressed="shown" @click.stop="toggleVisible(op.id)">
        <img :src="shown ? eyeOn : eyeOff" alt="" width="16" height="16" />
      </button>
      <button class="ibtn" title="Operation menu" aria-haspopup="menu" @click.stop="openMenu($event)">
        <img :src="more" alt="" width="16" height="16" />
      </button>
    </div>

    <div v-if="open" class="bdetail">
      <template v-if="tool">
        <b>T{{ tool.number }}</b> {{ tool.name }}
        <span class="muted">· {{ TOOL_TYPES[tool.type] }} · Ø{{ tool.diameter }} mm</span>
      </template>
      <span v-else class="muted">No tool assigned</span>
    </div>

    <Teleport to="body">
      <div v-if="menu" class="ctx" role="menu" :style="{ left: menu.x + 'px', top: menu.y + 'px' }" @click.stop>
        <button role="menuitem" @click="run(() => openCard(op.id))">Edit…</button>
        <button role="menuitem" @click="startRename">Rename</button>
        <button role="menuitem" @click="run(() => duplicateOp(op.id))">Duplicate</button>
        <button role="menuitem" @click="run(() => toggleVisible(op.id))">{{ shown ? 'Hide' : 'Show' }} toolpath</button>
        <hr />
        <button role="menuitem" :disabled="index <= 0" @click="run(() => moveOp(index, index - 1))">Move up</button>
        <button role="menuitem" :disabled="index >= store.ops.length - 1" @click="run(() => moveOp(index, index + 1))">Move down</button>
        <hr />
        <button role="menuitem" class="danger" @click="run(() => deleteOp(op.id))">Delete</button>
      </div>
    </Teleport>
  </div>
</template>
