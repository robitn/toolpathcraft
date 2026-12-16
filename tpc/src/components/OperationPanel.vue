<script setup lang="ts">
// The operation card (spec 8.4, D-43). It floats over the window and is generated from the
// strategy's parameter declarations, one tab per group. Every field opens with its built-in
// value (after any machine profile limit or project default). Speed and feed are linked: spindle
// speed, surface speed, chip load per tooth and cutting feed update one another. Edits are staged
// here. OK commits them as one undo step through the backend, which checks every value. Cancel
// discards them. While the card is open the browser tree is locked and Undo and Redo are refused.
// Not in this step: the tool picker, and the Set as default and Restore factory actions.
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { session, operationFields, editParameters } from "../session";
import type { CutterStatus, FieldStatus, ParamChange } from "../session";
import { browser, closeEditor } from "../browser";

// A staged edit: a new value, or a reset to the built-in value.
type Staged = { kind: "set"; value: unknown } | { kind: "reset" };

// Human labels for the declared keys. A key without a label shows its own name.
const LABEL: Record<string, string> = {
  feedXY: "Feed XY",
  feedZ: "Feed Z",
  spindleRpm: "Spindle",
  coolant: "Coolant",
  depthTop: "Depth top",
  depthBottom: "Depth bottom",
  zBottom: "Z bottom",
  stepdown: "Stepdown",
  stepover: "Stepover",
  stockToLeave: "Stock to leave",
  "heights.clearance": "Clearance",
  "heights.retract": "Retract",
  "heights.feed": "Feed to height",
  leadIn: "Lead-in",
  leadInLength: "Lead-in length",
  cycle: "Cycle",
  peck: "Peck",
  dwell: "Dwell",
};

const fields = ref<FieldStatus[]>([]);
const cutter = ref<CutterStatus>({ diameter: 0, flutes: 2, drill: false });
const loadError = ref("");
const staged = ref<Record<string, Staged>>({});
const tab = ref("");
const error = ref("");
const busy = ref(false);

const opId = computed(() => browser.editingId);
const op = computed(() => session.summary?.operations.find((o) => o.id === opId.value) ?? null);

// Tabs follow the order in spec 8.4, whatever order the declarations use.
const GROUP_ORDER = ["Tool & Speeds", "Geometry", "Heights", "Passes", "Linking", "Cycle"];
const groups = computed(() =>
  [...new Set(fields.value.map((f) => f.group))].sort(
    (a, b) => (GROUP_ORDER.indexOf(a) + 1 || 99) - (GROUP_ORDER.indexOf(b) + 1 || 99),
  ),
);
const stagedCount = computed(() => Object.keys(staged.value).length);

// The value a field shows: the staged value, or the stored one, or the built-in value after a reset.
function current(f: FieldStatus): unknown {
  const s = staged.value[f.key];
  if (!s) return f.value;
  return s.kind === "reset" ? f.default : s.value;
}

function valueOfKey(key: string): unknown {
  const f = fields.value.find((x) => x.key === key);
  return f ? current(f) : undefined;
}

function numberOfKey(key: string): number {
  const v = valueOfKey(key);
  return typeof v === "number" ? v : Number(v);
}

// A field is shown when its condition holds for the values as they stand, staged ones included.
function isShown(f: FieldStatus): boolean {
  const c = f.visibleIf;
  if (!c) return true;
  const equal = String(valueOfKey(c.key)) === c.value;
  return c.equal ? equal : !equal;
}

const fieldsNow = computed(() => fields.value.filter((f) => f.group === tab.value && isShown(f)));

// Linked values (spec 8.4, dialog cues). Surface speed and chip load are not stored; they follow
// from the spindle speed, the feed, the cutter diameter and its flutes.
const surfaceSpeed = computed(() => (Math.PI * cutter.value.diameter * numberOfKey("spindleRpm")) / 1000);
const chipLoad = computed(() => numberOfKey("feedXY") / (cutter.value.flutes * numberOfKey("spindleRpm")));

// Shows the derived rows after the field they follow.
const derivedAfter: Record<string, { label: string; unit: string; value: () => number; set: (e: Event) => void }> = {
  spindleRpm: { label: "Surface speed", unit: "m/min", value: () => surfaceSpeed.value, set: onSurfaceSpeed },
  feedXY: { label: "Chip load", unit: "mm/tooth", value: () => chipLoad.value, set: onChipLoad },
};

function round(v: number, decimals: number): number {
  const k = 10 ** decimals;
  return Math.round(v * k) / k;
}

// Spindle speed changes keep the chip load, so the feed follows the speed.
function setRpm(rpm: number) {
  const fz = chipLoad.value;
  stageKey("spindleRpm", rpm);
  stageKey("feedXY", round(fz * cutter.value.flutes * rpm, 1));
}

function onSurfaceSpeed(e: Event) {
  const vc = Number((e.target as HTMLInputElement).value);
  if (!Number.isFinite(vc) || vc <= 0 || cutter.value.diameter <= 0) return;
  setRpm(Math.round((vc * 1000) / (Math.PI * cutter.value.diameter)));
}

function onChipLoad(e: Event) {
  const fz = Number((e.target as HTMLInputElement).value);
  if (!Number.isFinite(fz) || fz <= 0) return;
  stageKey("feedXY", round(fz * cutter.value.flutes * numberOfKey("spindleRpm"), 1));
}

function stageKey(key: string, value: unknown) {
  staged.value = { ...staged.value, [key]: { kind: "set", value } };
  error.value = "";
}

function stage(f: FieldStatus, value: unknown) {
  if (f.key === "spindleRpm" && typeof value === "number") {
    setRpm(value);
    return;
  }
  stageKey(f.key, value);
}

// A field is reset when it differs from its built-in value. The button shows only then.
function sameAsDefault(f: FieldStatus): boolean {
  const v = current(f);
  if (typeof v === "number" && typeof f.default === "number") return Math.abs(v - f.default) < 1e-9;
  return v === f.default;
}

function canReset(f: FieldStatus): boolean {
  return f.default !== null && f.default !== undefined && !sameAsDefault(f);
}

function limitText(f: FieldStatus): string {
  const parts: string[] = [];
  if (f.default !== null && f.default !== undefined) parts.push(`built-in ${f.default}`);
  if (f.min !== null) parts.push(`${f.minExclusive ? ">" : "≥"} ${f.min}`);
  if (f.max !== null) parts.push(`${f.maxExclusive ? "<" : "≤"} ${f.max}`);
  return parts.join(", ");
}

function stepOf(f: FieldStatus): string {
  if (f.ty === "integer") return "1";
  if (f.ty === "feed" || f.ty === "speed") return "10";
  return "0.1";
}

function onNumber(f: FieldStatus, e: Event) {
  const v = (e.target as HTMLInputElement).value;
  // An empty box stays a string, so the backend refuses it and names the field. It is never
  // sent as null, which would mean a reset.
  stage(f, v === "" ? "" : Number(v));
}

function onText(f: FieldStatus, e: Event) {
  stage(f, (e.target as HTMLInputElement).value);
}

function onSelect(f: FieldStatus, e: Event) {
  stage(f, (e.target as HTMLSelectElement).value);
}

function onCheck(f: FieldStatus, e: Event) {
  stage(f, (e.target as HTMLInputElement).checked);
}

// Resets to the built-in value. A linked speed is set to its built-in value, so the feed follows it.
function reset(f: FieldStatus) {
  if (f.key === "spindleRpm" && typeof f.default === "number") {
    setRpm(f.default);
    return;
  }
  staged.value = { ...staged.value, [f.key]: { kind: "reset" } };
  error.value = "";
}

async function ok() {
  if (!opId.value) return;
  // Only changes that differ from what is stored are sent. An unchanged field makes no undo step.
  const changes: ParamChange[] = [];
  for (const [key, s] of Object.entries(staged.value)) {
    const f = fields.value.find((x) => x.key === key);
    if (!f) continue;
    if (s.kind === "reset") {
      if (f.value !== f.default) changes.push({ key, value: null });
    } else if (s.value !== f.value) {
      changes.push({ key, value: s.value });
    }
  }
  if (changes.length === 0) {
    closeEditor();
    return;
  }
  busy.value = true;
  const refusal = await editParameters(opId.value, changes);
  busy.value = false;
  // A refusal keeps the card open with every staged value, so the field can be fixed.
  if (refusal) {
    error.value = refusal;
    return;
  }
  closeEditor();
}

function cancel() {
  closeEditor();
}

// Loads the fields each time a different operation's card opens. Staged edits never survive a
// close.
watch(
  opId,
  async (id) => {
    fields.value = [];
    staged.value = {};
    error.value = "";
    loadError.value = "";
    tab.value = "";
    if (!id) return;
    try {
      const view = await operationFields(id);
      fields.value = view.fields;
      cutter.value = view.cutter;
      tab.value = groups.value[0] ?? "";
    } catch (err) {
      loadError.value = String(err);
    }
  },
  { immediate: true },
);

// The card closes when its operation is gone, for example after the project is closed.
watch(
  () => session.summary,
  (summary) => {
    if (opId.value && !summary?.operations.some((o) => o.id === opId.value)) closeEditor();
  },
);

// Drag by the header. The position is kept in browser.ts and clamped to the window.
let drag: { dx: number; dy: number } | null = null;
function onMove(e: PointerEvent) {
  if (!drag) return;
  browser.cardPos = {
    x: Math.min(Math.max(0, e.clientX - drag.dx), window.innerWidth - 120),
    y: Math.min(Math.max(0, e.clientY - drag.dy), window.innerHeight - 40),
  };
}
function endDrag() {
  drag = null;
  window.removeEventListener("pointermove", onMove);
  window.removeEventListener("pointerup", endDrag);
}
function startDrag(e: PointerEvent) {
  drag = { dx: e.clientX - browser.cardPos.x, dy: e.clientY - browser.cardPos.y };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", endDrag);
}

// Escape is Cancel. Enter is not OK: a commit should be a deliberate click.
function onKey(e: KeyboardEvent) {
  if (e.key === "Escape" && opId.value) cancel();
}
window.addEventListener("keydown", onKey);
onBeforeUnmount(() => {
  endDrag();
  window.removeEventListener("keydown", onKey);
});
</script>

<template>
  <div
    v-if="opId"
    class="op-card"
    :style="{ left: browser.cardPos.x + 'px', top: browser.cardPos.y + 'px' }"
    role="dialog"
    :aria-label="`Operation card for ${opId}`"
  >
    <div class="card-head" title="Drag to move" @pointerdown="startDrag">
      <strong>{{ opId }}<span v-if="op"> · {{ op.name }}</span></strong>
      <span class="grip">⠿</span>
    </div>
    <div class="card-lock">The browser tree and Undo wait for OK or Cancel.</div>

    <div v-if="loadError" class="errors">{{ loadError }}</div>

    <div class="card-tabs">
      <button
        v-for="g in groups"
        :key="g"
        :class="{ on: tab === g }"
        @click="tab = g"
      >{{ g }}</button>
    </div>

    <div class="card-body">
      <template v-for="f in fieldsNow" :key="f.key">
        <label class="field opf" :title="f.help">
          <span class="lbl">{{ LABEL[f.key] ?? f.key }}</span>

          <select
            v-if="f.ty === 'enum'"
            :value="String(current(f) ?? '')"
            @change="onSelect(f, $event)"
          >
            <option v-for="a in f.allowed" :key="a" :value="a">{{ a }}</option>
          </select>
          <input
            v-else-if="f.ty === 'boolean'"
            type="checkbox"
            :checked="!!current(f)"
            @change="onCheck(f, $event)"
          />
          <input
            v-else-if="f.ty === 'text'"
            type="text"
            :value="String(current(f) ?? '')"
            @input="onText(f, $event)"
          />
          <input
            v-else
            type="number"
            :step="stepOf(f)"
            :value="(current(f) as number | undefined) ?? ''"
            :title="limitText(f)"
            @input="onNumber(f, $event)"
          />

          <span class="unit">{{ f.unit }}</span>
          <button
            v-if="canReset(f)"
            class="ibtn reset"
            title="Reset to the built-in value"
            @click.prevent="reset(f)"
          >↺</button>
          <span v-else class="reset-gap"></span>
        </label>

        <!-- Linked, not stored: shown after the field they follow. -->
        <label
          v-if="derivedAfter[f.key]"
          class="field opf derived"
          title="Linked to the spindle speed, the feed and the cutter. Changing it updates the speed or feed."
        >
          <span class="lbl">{{ derivedAfter[f.key].label }}</span>
          <input
            type="number"
            step="0.1"
            :value="round(derivedAfter[f.key].value(), 3)"
            @change="derivedAfter[f.key].set($event)"
          />
          <span class="unit">{{ derivedAfter[f.key].unit }}</span>
          <span class="reset-gap"></span>
        </label>
      </template>
    </div>

    <div v-if="error" class="errors">{{ error }}</div>

    <div class="card-foot">
      <span class="muted small">{{ stagedCount ? `${stagedCount} staged. Not applied until OK.` : "No changes." }}</span>
      <span class="spacer"></span>
      <button @click="cancel">Cancel</button>
      <button class="primary" :disabled="busy" @click="ok">OK</button>
    </div>
  </div>
</template>

<style scoped>
.op-card { position: fixed; z-index: 20; }
.card-lock { padding: 6px 10px 0; color: var(--muted); font-size: 11px; }
.opf { grid-template-columns: 96px 1fr auto 22px; }
.opf select, .opf input[type="text"] { width: 100%; }
.opf input[type="checkbox"] { justify-self: start; }
.opf.derived .lbl { font-style: italic; }
.reset-gap { width: 22px; }
.reset { padding: 0 4px; min-width: 0; }
.card-body { max-height: 52vh; overflow: auto; }
</style>
