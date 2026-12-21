<script setup lang="ts">
// One operation row in the browser (spec 8.2). Ported from the mockup's BrowserItem.vue. The row
// shows real data from the session. Selection and visibility are UI state (browser.ts). Edit
// opens the operation card (M1b step 4). Rename and Duplicate are greyed: they need the undoable commands for them, which are not
// wired yet. Move up and Move down swap with the neighbour in the same setup (one undo step). Delete is wired: one undo step (D-69).
import { computed, ref } from "vue";
import { deleteOperation, moveOperation, notify, session, type OperationStatus } from "../session";
import { useBrowserStore } from "../browser";
import iPocket from "../assets/ribbon-icons/14-pocket-placeholder.svg";
import iContour from "../assets/ribbon-icons/13-contour-placeholder.svg";
import iDrill from "../assets/ribbon-icons/03-drill-operations.svg";
import iFacing from "../assets/ribbon-icons/05-facing.svg";
import iOps from "../assets/ribbon-icons/01-2d-operations.svg";
import stValid from "../assets/icons/st-valid.svg";
import stError from "../assets/icons/st-error.svg";
import eyeOn from "../assets/icons/eye-on.svg";
import eyeOff from "../assets/icons/eye-off.svg";
import more from "../assets/icons/more.svg";
import chev from "../assets/icons/chev.svg";

const browser = useBrowserStore();

const props = defineProps<{
  op: OperationStatus;
  indent?: boolean;
}>();

const TOOL_KIND: Record<string, string> = {
  flat_endmill: "Flat endmill",
  ball_endmill: "Ball endmill",
  drill: "Drill",
};

// Move targets are program-order indices (the backend inserts at `to` after removal), so each move
// goes to the neighbour's global index. Neighbours are taken within the same setup.
const programOrder = computed(() => session.summary?.operations ?? []);
const sameSetup = computed(() => programOrder.value.filter((o) => o.setupId === props.op.setupId));
const sibling = computed(() => sameSetup.value.findIndex((o) => o.id === props.op.id));
const upTarget = computed(() => (sibling.value > 0 ? programOrder.value.findIndex((o) => o.id === sameSetup.value[sibling.value - 1].id) : -1));
const downTarget = computed(() =>
  sibling.value >= 0 && sibling.value < sameSetup.value.length - 1
    ? programOrder.value.findIndex((o) => o.id === sameSetup.value[sibling.value + 1].id)
    : -1,
);

const expanded = ref(false);
const menu = ref<{ x: number; y: number } | null>(null);

const selected = computed(() => browser.selectedId === props.op.id);
const shown = computed(() => browser.isVisible(props.op.id));
const kindIcon = computed(() => {
  if (props.op.strategy.startsWith("pocket")) return iPocket;
  if (props.op.strategy.startsWith("drill")) return iDrill;
  if (props.op.strategy.startsWith("contour")) return iContour;
  if (props.op.strategy.startsWith("face")) return iFacing;
  return iOps;
});
const statusIcon = computed(() => (props.op.valid ? stValid : stError));
const statusTitle = computed(() =>
  props.op.valid ? "Valid against the model" : props.op.failedChecks.join("; ") || "Invalid against the model",
);

function closeMenu() {
  menu.value = null;
  window.removeEventListener("click", closeMenu);
  window.removeEventListener("keydown", onKey);
}
function onKey(e: KeyboardEvent) {
  if (e.key === "Escape") closeMenu();
}
// Reorder runs at once, with no dialog: Undo puts the operation back (UX rule, D-69).
async function moveTo(to: number) {
  closeMenu();
  const refusal = await moveOperation(props.op.id, to);
  if (refusal) notify(refusal);
}
// Delete runs at once, with no dialog: Undo restores the operation at its position (UX rule, D-69).
async function removeOperation() {
  closeMenu();
  const refusal = await deleteOperation(props.op.id);
  if (refusal) {
    notify(refusal);
    return;
  }
  if (browser.selectedId === props.op.id) browser.selectedId = null;
  notify(`Deleted ${props.op.id}. Undo restores it.`);
}
function openMenu(e: MouseEvent) {
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
  browser.selectOperation(props.op.id);
  menu.value = { x: Math.min(r.left, window.innerWidth - 180), y: Math.min(r.bottom + 2, window.innerHeight - 260) };
  setTimeout(() => {
    window.addEventListener("click", closeMenu);
    window.addEventListener("keydown", onKey);
  });
}
</script>

<template>
  <div class="bitem" :class="{ sel: selected, off: !shown, indent }">
    <div
      class="brow"
      :title="`${op.id} ${op.name}`"
      @click="browser.selectOperation(op.id)"
      @dblclick="browser.openEditor(op.id)"
    >
      <button
        class="ibtn chev"
        :class="{ open: expanded }"
        :title="expanded ? 'Hide the tool' : 'Show the tool'"
        :aria-expanded="expanded"
        @click.stop="expanded = !expanded"
      >
        <img :src="chev" alt="" width="16" height="16" />
      </button>
      <img class="kind" :src="kindIcon" alt="" width="16" height="16" :title="op.strategy" />
      <img class="stat" :src="statusIcon" alt="" width="16" height="16" :title="statusTitle" />
      <span class="oid">{{ op.id }}</span>
      <span class="oname">{{ op.name }}</span>
      <span class="tnum" :title="op.tool ? `Tool ${op.tool.name}` : 'No tool assigned'">{{ op.tool ? `T${op.tool.number}` : "—" }}</span>
      <span class="cyc" title="The cycle time estimate is not computed yet">—</span>
      <button
        class="ibtn"
        :title="shown ? 'Hide this toolpath' : 'Show this toolpath'"
        :aria-pressed="shown"
        @click.stop="browser.toggleVisible(op.id)"
      >
        <img :src="shown ? eyeOn : eyeOff" alt="" width="16" height="16" />
      </button>
      <button class="ibtn" title="Operation menu" aria-haspopup="menu" @click.stop="openMenu($event)">
        <img :src="more" alt="" width="16" height="16" />
      </button>
    </div>

    <div v-if="expanded" class="bdetail">
      <template v-if="op.tool">
        <b>T{{ op.tool.number }}</b> {{ op.tool.name }}
        <span class="muted">· {{ TOOL_KIND[op.tool.kind] ?? op.tool.kind }} · Ø{{ op.tool.diameter }} mm</span>
      </template>
      <span v-else class="muted">No tool assigned</span>
    </div>

    <Teleport to="body">
      <div v-if="menu" class="ctx" role="menu" :style="{ left: menu.x + 'px', top: menu.y + 'px' }" @click.stop>
        <button role="menuitem" @click="closeMenu(); browser.openEditor(op.id)">Edit…</button>
        <button role="menuitem" disabled title="Rename is an undoable command; not wired yet">Rename</button>
        <button role="menuitem" disabled title="Duplicate is an undoable command; not wired yet">Duplicate</button>
        <hr />
        <button role="menuitem" :disabled="upTarget < 0" @click="moveTo(upTarget)">Move up</button>
        <button role="menuitem" :disabled="downTarget < 0" @click="moveTo(downTarget)">Move down</button>
        <hr />
        <button role="menuitem" class="danger" @click="removeOperation()">Delete</button>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.brow .tnum { width: 30px; text-align: right; color: var(--muted); font-family: ui-monospace, Menlo, monospace; font-size: 11px; }
.brow .cyc { width: 34px; text-align: right; color: var(--dis); font-size: 11px; }
</style>
