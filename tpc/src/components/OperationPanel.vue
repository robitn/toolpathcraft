<script setup lang="ts">
// The operation card (spec 8.4, D-43). It floats over the window and is generated from the
// strategy's parameter declarations, one tab per group. Every field opens with its built-in
// value (after any user default, project default and machine profile limit). Speed and feed are
// linked: spindle speed, surface speed, chip load per tooth and Feed XY update one another, and
// Feed Z follows Feed XY at one third. Edits are staged here. OK commits them as one undo step
// through the backend, which checks every value. Cancel discards them. While the card is open the
// browser tree is locked and Undo and Redo are refused. The Geometry tab picks loops or drill
// points on the model (picking.ts, D-63).
import { computed, onBeforeUnmount, ref, watch } from "vue";
import {
  discardNewOperation,
  editOperation,
  notify,
  operationFields,
  presetValues,
  restoreUserDefault,
  session,
  setCardPosition,
  setUserDefaults,
} from "../session";
import type { CutterStatus, FieldStatus, OperationEdit, ParamChange, PresetChoice, PresetValues, ToolChoice } from "../session";
import { useBrowserStore } from "../browser";
import { clearPicks, picking, pickedGeometry, startPicking, stopPicking } from "../picking";

const browser = useBrowserStore();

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
  cutDirection: "Cut direction",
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
const tools = ref<ToolChoice[]>([]);
const storedToolId = ref("");
// The tool the card chooses, when it differs from the stored one. Null means no change.
const stagedTool = ref<string | null>(null);
const loadError = ref("");
const staged = ref<Record<string, Staged>>({});
// Fields whose user default is removed on OK, from "Restore factory default" (spec 8.4, D-31).
const stagedRestores = ref<string[]>([]);
const tab = ref("");
const error = ref("");
const busy = ref(false);

const opId = computed(() => browser.editingId);
const op = computed(() => session.summary?.operations.find((o) => o.id === opId.value) ?? null);
const pickKind = computed<"loops" | "points">(() => (op.value?.strategy === "drill.cycle" ? "points" : "loops"));

// Tabs follow the order in spec 8.4, whatever order the declarations use.
const GROUP_ORDER = ["Tool & Speeds", "Geometry", "Heights", "Passes", "Linking", "Cycle"];
// The Geometry tab is always there: it holds the picks, whatever fields the strategy declares.
const groups = computed(() =>
  [...new Set([...fields.value.map((f) => f.group), "Geometry"])].sort(
    (a, b) => (GROUP_ORDER.indexOf(a) + 1 || 99) - (GROUP_ORDER.indexOf(b) + 1 || 99),
  ),
);
const stagedCount = computed(
  () =>
    Object.keys(staged.value).length +
    stagedRestores.value.length +
    (stagedTool.value !== null && stagedTool.value !== storedToolId.value ? 1 : 0) +
    (presetChanged.value ? 1 : 0) +
    (picking.touched ? 1 : 0),
);

// The tool in use: the staged choice, or the stored one.
const currentToolId = computed(() => stagedTool.value ?? storedToolId.value);
// The cutter follows the chosen tool, so the linked values use its diameter and flutes.
const cutterNow = computed<CutterStatus>(() => {
  const t = tools.value.find((x) => x.id === currentToolId.value);
  return t ? { diameter: t.diameter, flutes: t.flutes, drill: t.kind === "drill" } : cutter.value;
});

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

function hasField(key: string): boolean {
  return fields.value.some((f) => f.key === key);
}

// A field is shown when its condition holds for the values as they stand, staged ones included.
function isShown(f: FieldStatus): boolean {
  const c = f.visibleIf;
  if (!c) return true;
  const equal = String(valueOfKey(c.key)) === c.value;
  return c.equal ? equal : !equal;
}

const fieldsNow = computed(() => fields.value.filter((f) => f.group === tab.value && isShown(f)));

// Linked values (spec 8.4). Surface speed and chip load are not stored; they follow from the
// spindle speed, the feed, the cutter diameter and its flutes.
const surfaceSpeed = computed(() => (Math.PI * cutterNow.value.diameter * numberOfKey("spindleRpm")) / 1000);
const chipLoad = computed(() => numberOfKey("feedXY") / (cutterNow.value.flutes * numberOfKey("spindleRpm")));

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
  stageKey("feedXY", round(fz * cutterNow.value.flutes * rpm, 1));
}

function onSurfaceSpeed(e: Event) {
  const vc = Number((e.target as HTMLInputElement).value);
  if (!Number.isFinite(vc) || vc <= 0 || cutterNow.value.diameter <= 0) return;
  setRpm(Math.round((vc * 1000) / (Math.PI * cutterNow.value.diameter)));
}

function onChipLoad(e: Event) {
  const fz = Number((e.target as HTMLInputElement).value);
  if (!Number.isFinite(fz) || fz <= 0) return;
  stageKey("feedXY", round(fz * cutterNow.value.flutes * numberOfKey("spindleRpm"), 1));
}

// Stages one value. Feed XY also moves Feed Z to one third of it (spec 4.4, 8.4). A direct edit
// of Feed Z stays independent.
function stageKey(key: string, value: unknown) {
  const next: Record<string, Staged> = { ...staged.value, [key]: { kind: "set", value } };
  if (key === "feedXY" && typeof value === "number" && hasField("feedZ")) {
    next.feedZ = { kind: "set", value: round(value / 3, 1) };
  }
  staged.value = next;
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

// A number above the machine's limit (spec 7.2, D-64): the value shows in red, and OK refuses it.
function overLimit(f: FieldStatus): boolean {
  const v = current(f);
  if (typeof v !== "number" || f.max === null) return false;
  return f.maxExclusive ? v >= f.max : v > f.max;
}

const overFields = computed(() => fieldsNow.value.filter(overLimit));

function overText(f: FieldStatus): string {
  return `${LABEL[f.key] ?? f.key} ${current(f)} ${f.unit} is above the machine's maximum of ${f.max} ${f.unit}. OK will not apply it.`;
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

// A preset belongs to its tool, so a new tool drops a preset choice that is still waiting for OK.
function onTool(e: Event) {
  stagedTool.value = (e.target as HTMLSelectElement).value;
  stagedPreset.value = undefined;
  error.value = "";
}

function toolLabel(t: ToolChoice): string {
  const lib = t.inProject ? "" : " (library)";
  return `T${t.number} ${t.name} · Ø${t.diameter} mm · ${t.flutes} flutes${lib}`;
}

// The presets of the tool the card uses now: the built-in "Default preset", then the tool's own.
const presetsNow = computed<PresetChoice[]>(() => tools.value.find((x) => x.id === currentToolId.value)?.presets ?? []);

function presetLabel(p: PresetChoice): string {
  return `${p.name} · ${p.material} · ${p.surfaceSpeed} m/min · ${p.chipLoad} mm/tooth`;
}

// The preset the card chose (spec 4.3, D-62). Undefined means unchanged from the stored one. "" is the
// built-in Default preset. Any other value is the id of a preset of the tool. OK stores it on the
// operation as its presetId, and a reset of a linked field returns to that preset's values (the built-in
// values for Default).
const stagedPreset = ref<string | undefined>(undefined);
const storedPreset = computed(() => op.value?.presetId ?? "");
// Absent (null) and the Default preset ("") differ: choosing Default stores it, so a reset goes to the built-in value.
const presetChanged = computed(() => stagedPreset.value !== undefined && stagedPreset.value !== (op.value?.presetId ?? null));
// The select shows the preset the operation uses now. A preset the current tool lacks shows as the Default.
const presetKey = computed(() => {
  const id = stagedPreset.value ?? storedPreset.value;
  return presetsNow.value.some((p) => p.id === id) ? id : "";
});
// The fields a preset sets (spec 8.4): spindle speed and the feeds.
const LINKED = ["spindleRpm", "feedXY", "feedZ"];

// Applying a preset (spec 8.4, D-62) stages the spindle speed and the feeds the backend works out from
// the preset's surface speed and chip load, at the card's cutter, through the machine profile limits.
// It is staged like a typed value: OK checks it, and it applies to this operation only.
async function onPreset(e: Event) {
  const sel = e.target as HTMLSelectElement;
  const id = sel.value;
  if (!hasField("spindleRpm") || !hasField("feedXY")) {
    error.value = "This operation has no spindle speed or feed to set.";
    sel.value = presetKey.value;
    return;
  }
  try {
    stagePreset(id, await presetValues(currentToolId.value, id));
  } catch (err) {
    error.value = String(err);
    sel.value = presetKey.value;
  }
}

// Stages a preset's values for the linked fields, and records the choice for OK.
function stagePreset(id: string, v: PresetValues) {
  const next: Record<string, Staged> = { ...staged.value };
  const values: Record<string, number> = { spindleRpm: v.spindleRpm, feedXY: v.feedXY, feedZ: v.feedZ };
  for (const key of LINKED) {
    if (hasField(key)) next[key] = { kind: "set", value: values[key] };
  }
  staged.value = next;
  stagedPreset.value = id;
  error.value = "";
}

// Resets a field to its value from the layers (spec 8.4). A linked field, when a preset is chosen
// on the card or stored on the operation, returns to that preset's values, as spec 4.3 says.
// Otherwise a linked speed is set to its built-in value, so the feed follows it.
async function reset(f: FieldStatus) {
  const preset = stagedPreset.value ?? op.value?.presetId ?? undefined;
  if (LINKED.includes(f.key) && preset !== undefined && presetsNow.value.some((p) => p.id === preset)) {
    try {
      stagePreset(preset, await presetValues(currentToolId.value, preset));
    } catch (err) {
      error.value = String(err);
    }
    return;
  }
  if (f.key === "spindleRpm" && typeof f.default === "number") {
    setRpm(f.default);
    return;
  }
  staged.value = { ...staged.value, [f.key]: { kind: "reset" } };
  error.value = "";
}

// Re-reads the fields and their defaults, after a user default changed. Staged values stay.
async function refreshFields() {
  if (!opId.value) return;
  try {
    const view = await operationFields(opId.value);
    fields.value = view.fields;
    cutter.value = view.cutter;
    tools.value = view.tools;
  } catch (err) {
    error.value = String(err);
  }
}

// A default change waiting for the user's answer in the card's bar. The card does not use
// window.confirm: in the app's WebView it did not hold the write back, so the write ran before the
// answer (spec 8.4, v4.46).
type PendingDefault = { message: string; action: string; run: () => Promise<void> };
const pendingDefault = ref<PendingDefault | null>(null);

function askDefault(message: string, action: string, run: () => Promise<void>) {
  pendingDefault.value = { message, action, run };
}

async function confirmDefault() {
  const p = pendingDefault.value;
  pendingDefault.value = null;
  if (!p) return;
  try {
    await p.run();
  } catch (err) {
    error.value = String(err);
  }
}

// The card's value for a field, as a user default: the staged value, or the stored one. A field
// reset on the card gives null, which removes its user default (spec 8.4, D-31).
function defaultEntry(f: FieldStatus): [string, unknown] {
  const s = staged.value[f.key];
  return [f.key, s?.kind === "reset" ? null : (current(f) ?? null)];
}

// "Make this change the default" writes the field's current value as the user default of its
// strategy (spec 8.4, D-31), after a confirmation. It is written now, not with OK: the staged value
// stays on the card until OK or Cancel. Not undoable.
async function setDefault(f: FieldStatus) {
  if (!op.value) return;
  const strategy = op.value.strategy;
  const entry = defaultEntry(f);
  const label = LABEL[f.key] ?? f.key;
  const run = async () => {
    await setUserDefaults(strategy, [entry]);
    await refreshFields();
  };
  if (entry[1] === null) {
    askDefault(`Remove the user default for ${label} on ${strategy}? It returns to the built-in value.`, "Remove default", run);
  } else {
    askDefault(`Make ${label} ${String(entry[1])} the default for ${strategy}? New operations of this strategy will start with it.`, "Make default", run);
  }
}

// "Make this tab the default" writes every field the tab shows, in one write (spec 8.4, D-31). One
// click changes several defaults, so the card names them first.
async function setTabDefault() {
  if (!op.value || !fieldsNow.value.length) return;
  const strategy = op.value.strategy;
  const shown = fieldsNow.value;
  const entries = shown.map(defaultEntry);
  const list = shown
    .map((f, i) => `${LABEL[f.key] ?? f.key} ${entries[i][1] === null ? "(restore factory)" : String(entries[i][1])}`)
    .join(", ");
  askDefault(`Make these ${tab.value} values the defaults for ${strategy}? ${list}.`, "Make tab default", async () => {
    await setUserDefaults(strategy, entries);
    await refreshFields();
  });
}

// "Restore factory default" stages the removal of the field's user default (spec 8.4, D-31). OK
// writes it after the operation's edit, and Cancel drops it. A second click unstages it. The
// operation itself does not change, and the removal is not undoable.
function restoreFactory(f: FieldStatus) {
  stagedRestores.value = stagedRestores.value.includes(f.key)
    ? stagedRestores.value.filter((k) => k !== f.key)
    : [...stagedRestores.value, f.key];
  error.value = "";
}

async function ok() {
  if (!opId.value || !op.value) return;
  const strategy = op.value.strategy;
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
  const edit: OperationEdit = { changes };
  if (stagedTool.value !== null && stagedTool.value !== storedToolId.value) edit.toolId = stagedTool.value;
  if (presetChanged.value && stagedPreset.value !== undefined) edit.presetId = stagedPreset.value;
  if (picking.touched) edit.geometry = pickedGeometry();
  const hasEdit = changes.length > 0 || !!edit.toolId || !!edit.geometry || edit.presetId !== undefined;
  if (!hasEdit && stagedRestores.value.length === 0) {
    browser.closeEditor();
    return;
  }
  busy.value = true;
  if (hasEdit) {
    const refusal = await editOperation(opId.value, edit);
    // A refusal keeps the card open with every staged value, so the field can be fixed. No default
    // is removed then.
    if (refusal) {
      busy.value = false;
      error.value = refusal;
      return;
    }
  }
  // The staged restores are written after the edit. Each leaves the list once written, so a failed
  // write can be retried with OK.
  try {
    for (const key of [...stagedRestores.value]) {
      await restoreUserDefault(strategy, key);
      stagedRestores.value = stagedRestores.value.filter((k) => k !== key);
    }
  } catch (err) {
    busy.value = false;
    error.value = String(err);
    return;
  }
  busy.value = false;
  // The card closes now, so an invalid operation says why here: it has no toolpath (spec 4.6).
  const status = session.summary?.operations.find((o) => o.id === opId.value);
  if (status && !status.valid) {
    const first = status.failedChecks[0] ?? "the model check failed";
    const more = status.failedChecks.length > 1 ? ` (+${status.failedChecks.length - 1} more)` : "";
    notify(`${status.id} has no toolpath: ${first}${more}. Reopen the card to fix it.`);
  }
  browser.closeEditor();
}

// An outline pick sets Depth bottom to the lowest height of the picked edges, so a pocket picked on
// its floor cuts to the floor. Depth top keeps its built-in value (the stock top). A field the user
// has changed or staged is left alone. Change either on the Geometry tab.
watch(
  () => picking.outline,
  (loop) => {
    if (!loop || !picking.touched || picking.kind !== "loops" || picking.mode !== "outline") return;
    const heights = loop.members.flatMap((m) => picking.edges[m]?.points.map((p) => p[2]) ?? []);
    if (heights.length === 0) return;
    const z = Math.round(Math.min(...heights) * 1000) / 1000;
    const f = fields.value.find((x) => x.key === "depthBottom");
    if (!f || staged.value.depthBottom || typeof f.value !== "number" || typeof f.default !== "number") return;
    if (Math.abs(f.value - f.default) > 1e-9 || Math.abs(f.value - z) < 1e-9) return;
    stageKey("depthBottom", z);
    notify(`Depth bottom set to Z ${z} from the picked edge. Change it on the Geometry tab if needed.`);
  },
);

// Cancel discards the staged edits. For an operation the ribbon has just added, it also removes the
// add (spec 8.4): the card held the tree and Undo, so the add is still the newest undo step.
async function cancel() {
  const newId = browser.newOperationId !== null && browser.newOperationId === opId.value ? opId.value : null;
  browser.closeEditor();
  if (newId) await discardNewOperation(newId);
}

// Loads the fields each time a different operation's card opens. Staged edits never survive a
// close.
watch(
  opId,
  async (id) => {
    fields.value = [];
    staged.value = {};
    stagedRestores.value = [];
    stagedTool.value = null;
    stagedPreset.value = undefined;
    error.value = "";
    loadError.value = "";
    tab.value = "";
    stopPicking();
    if (!id) return;
    try {
      const view = await operationFields(id);
      fields.value = view.fields;
      cutter.value = view.cutter;
      tools.value = view.tools;
      storedToolId.value = view.toolId;
      startPicking(view.geometry, pickKind.value);
      tab.value = groups.value[0] ?? "";
    } catch (err) {
      loadError.value = String(err);
    }
  },
  { immediate: true },
);

// Picking is on while the Geometry tab is shown (spec 8.4). The viewport shows the edges then.
watch(
  () => [opId.value, tab.value] as const,
  ([id, t]) => {
    picking.enabled = !!id && t === "Geometry" && fields.value.length > 0;
  },
);

// The card closes when its operation is gone, for example after the project is closed.
watch(
  () => session.summary,
  (summary) => {
    if (opId.value && !summary?.operations.some((o) => o.id === opId.value)) browser.closeEditor();
  },
);

// Drag by the header. The position is kept in browser.ts and clamped to the window. It is saved
// when the drag ends (spec 8.5).
let drag: { dx: number; dy: number } | null = null;
function onMove(e: PointerEvent) {
  if (!drag) return;
  browser.cardPos = {
    x: Math.min(Math.max(0, e.clientX - drag.dx), window.innerWidth - 120),
    y: Math.min(Math.max(0, e.clientY - drag.dy), window.innerHeight - 40),
  };
}
function endDrag() {
  if (drag) void setCardPosition(browser.cardPos.x, browser.cardPos.y).catch(() => {});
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
  if (e.key !== "Escape") return;
  // Escape first closes a waiting default change, then the card.
  if (pendingDefault.value) {
    pendingDefault.value = null;
    return;
  }
  if (opId.value) cancel();
}
window.addEventListener("keydown", onKey);
onBeforeUnmount(() => {
  endDrag();
  stopPicking();
  window.removeEventListener("keydown", onKey);
});

// The outline's text in the Geometry tab.
const outlineText = computed(() => {
  const o = picking.outline;
  if (!o) return "none";
  return `${o.vertices.length} vertices${o.members.length === 0 ? " (stored)" : ""}`;
});
const pickHint = computed(() =>
  picking.kind === "points"
    ? "Click a circle on the model to add or remove a drill point at its centre."
    : picking.mode === "island"
      ? "Click an edge to pick the loop it closes as an island. Click an island again to remove it."
      : "Click an edge to pick the loop it closes as the outline. The loop must close on lines and arcs.",
);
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
    <!-- The stored check result (spec 4.6): shown until a passing OK, so the reason is on the card. -->
    <div v-if="op && !op.valid" class="invalid-box" role="status">
      <strong>Invalid against the model.</strong> It produces no toolpath until it passes. Fix the value or the geometry below, then OK.
      <ul v-if="op.failedChecks.length">
        <li v-for="(c, i) in op.failedChecks" :key="'chk' + i">{{ c }}</li>
      </ul>
      <div v-else class="muted">The stored check has no detail. Run Update model to re-check.</div>
    </div>

    <div class="card-tabs">
      <button
        v-for="g in groups"
        :key="g"
        :class="{ on: tab === g }"
        @click="tab = g"
      >{{ g }}</button>
    </div>

    <div class="card-body">
      <!-- Tool & Speeds opens with the preset choice and the tool, then the linked values (spec 8.4). -->
      <label v-if="tab === 'Tool & Speeds' && presetsNow.length" class="field opf preset-row" title="Sets the spindle speed and the feed from the chosen cutting data. Applies to this operation only.">
        <span class="lbl">Preset</span>
        <select :value="presetKey" @change="onPreset">
          <option v-for="p in presetsNow" :key="p.id" :value="p.id">{{ presetLabel(p) }}</option>
        </select>
        <span class="unit"></span>
        <span class="fact"></span>
      </label>
      <label v-if="tab === 'Tool & Speeds' && tools.length" class="field opf tool-row">
        <span class="lbl">Tool</span>
        <select :value="currentToolId" @change="onTool">
          <option v-for="t in tools" :key="t.id" :value="t.id">{{ toolLabel(t) }}</option>
        </select>
        <span class="unit"></span>
        <span class="fact"></span>
      </label>

      <!-- Geometry: picks on the model (spec 8.4, D-63). Staged until OK. -->
      <div v-if="tab === 'Geometry'" class="picks">
        <template v-if="picking.kind === 'loops'">
          <div class="pick-modes">
            <button :class="{ on: picking.mode === 'outline' }" @click="picking.mode = 'outline'">Outline</button>
            <button :class="{ on: picking.mode === 'island' }" @click="picking.mode = 'island'">Island</button>
            <button @click="clearPicks()">Clear</button>
          </div>
          <div class="muted small">Outline: {{ outlineText }}. Islands: {{ picking.islands.length }}.</div>
        </template>
        <template v-else>
          <div class="pick-modes">
            <span class="muted small">Drill points: {{ picking.points.length }}</span>
            <button @click="clearPicks()">Clear</button>
          </div>
        </template>
        <div class="muted small">{{ pickHint }}</div>
        <div v-if="picking.error" class="errors">{{ picking.error }}</div>
      </div>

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
            :class="{ 'over-limit': overLimit(f) }"
            :title="limitText(f)"
            @input="onNumber(f, $event)"
          />

          <span class="unit">{{ f.unit }}</span>
          <span class="fact">
            <button
              v-if="canReset(f)"
              class="ibtn reset"
              title="Reset to the built-in value"
              @click.prevent="reset(f)"
            >↺</button>
            <button
              class="ibtn save-icon"
              title="Make this change the default for new operations of this strategy"
              aria-label="Make this change the default"
              @click.prevent="setDefault(f)"
            >
              <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
              <path d="M2.5 2.5h9l2 2v9h-11z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" />
              <path d="M5 2.5v3h5v-3M5 13.5V9.5h6v4" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" />
            </svg>
            </button>
            <button
              v-if="f.user !== null && f.user !== undefined"
              class="ibtn"
              :class="{ pending: stagedRestores.includes(f.key) }"
              :title="stagedRestores.includes(f.key)
                ? 'Restore factory default is staged: OK removes the user default. Click again to keep it.'
                : 'Restore factory default: stage the removal of the user default for this field. OK removes it.'"
              @click.prevent="restoreFactory(f)"
            >⟲</button>
          </span>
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
          <span class="fact"></span>
        </label>
      </template>

      <div v-if="tab !== 'Geometry' && fieldsNow.length" class="tab-default">
        <button
          class="tab-default-btn"
          title="Make the values on this tab the defaults for new operations of this strategy"
          @click="setTabDefault"
        >
          <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
              <path d="M2.5 2.5h9l2 2v9h-11z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" />
              <path d="M5 2.5v3h5v-3M5 13.5V9.5h6v4" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" />
            </svg>
          Make this tab the default
        </button>
      </div>
    </div>

    <div v-for="f in overFields" :key="'over-' + f.key" class="over-msg">{{ overText(f) }}</div>
    <div v-if="error" class="errors">{{ error }}</div>

    <div v-if="pendingDefault" class="confirm-bar" role="alertdialog" aria-label="Confirm the default">
      <span>{{ pendingDefault.message }}</span>
      <span class="spacer"></span>
      <button @click="pendingDefault = null">Cancel</button>
      <button class="primary" @click="confirmDefault">{{ pendingDefault.action }}</button>
    </div>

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
.invalid-box { margin: 6px 10px 0; padding: 6px 8px; border: 1px solid #ff5c5c; border-radius: 4px; color: #ff5c5c; font-size: 12px; }
.invalid-box ul { margin: 4px 0 0; padding-left: 16px; color: var(--text, inherit); }
.opf { grid-template-columns: 96px 1fr auto auto; }
.opf select, .opf input[type="text"] { width: 100%; }
.opf input[type="checkbox"] { justify-self: start; }
.opf.derived .lbl { font-style: italic; }
.fact { display: inline-flex; gap: 2px; min-width: 22px; justify-content: flex-end; }
.opf input.over-limit { color: #ff5c5c; font-weight: 600; }
.over-msg { margin: 0; padding: 6px 10px 2px 26px; color: #ff5c5c; font-size: 12px; }
.ibtn { padding: 0 4px; min-width: 0; }
.ibtn.pending { font-weight: 700; text-decoration: underline; }
.save-icon { display: inline-flex; align-items: center; padding: 0 2px; }
.tab-default { display: flex; justify-content: flex-start; padding: 8px 0 2px; }
.tab-default-btn { display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
.confirm-bar { display: flex; align-items: center; gap: 6px; padding: 6px 10px; font-size: 12px; }
.confirm-bar button { white-space: nowrap; }
.reset { padding: 0 4px; min-width: 0; }
.card-body { max-height: 52vh; overflow: auto; }
.picks { display: grid; gap: 4px; padding: 6px 0; }
.pick-modes { display: flex; gap: 4px; align-items: center; }
.pick-modes button.on { background: var(--panel2); border-color: var(--line); }
</style>
