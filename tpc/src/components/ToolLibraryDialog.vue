<script setup lang="ts">
// Tool library manager (spec 8.6.1, D-41). One user library: a list of tools on the left, and on
// the right the selected tool's editor (tabs) with its material presets at the bottom (spec 4.3,
// D-62). A preset belongs to its tool. Edits go to a draft. Changing the selection or closing with
// unsaved edits asks Accept, Discard, or Cancel. Accept sends the whole library to tpc-core, which runs
// every check (spec 8.6) and writes it atomically.
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import NumField from "./NumField.vue";
import { notify, refreshTools, session } from "../session";
import { useManagersStore } from "../managers";
import {
  failedChecks,
  getDefaultPreset,
  getToolLibrary,
  saveToolLibraryFile,
  type HolderSegment,
  type Preset,
  type Tool,
  type ToolKind,
  type ToolLibrary,
} from "../library";

const managers = useManagersStore();

const TOOL_LABELS: Record<ToolKind, string> = {
  flat_endmill: "Flat endmill",
  ball_endmill: "Ball endmill",
  drill: "Drill",
  face_mill: "Face mill",
};
const KINDS = Object.keys(TOOL_LABELS) as ToolKind[];
const TABS = ["Cutter", "Holder", "Speeds"] as const;
type Tab = (typeof TABS)[number];
type LenKey = "diameter" | "cornerRadius" | "fluteLength" | "overallLength" | "shankDiameter";
type SegKey = keyof HolderSegment;
type PresetText = "name" | "material";
type PresetNum = "surfaceSpeed" | "chipLoad";

// Built-in placeholders for a new preset (spec 4.4, D-61): a mill at 200 m/min and 0.05 mm per tooth.
const NEW_PRESET_SURFACE_SPEED = 200;
const NEW_PRESET_CHIP_LOAD = 0.05;

const lib = ref<ToolLibrary | null>(null);
const loadError = ref("");
const filter = ref("");
const units = ref<"mm" | "in">("mm");
const tab = ref<Tab>("Cutter");
const selId = ref<string | null>(null);
const selPresetId = ref<string | null>(null);
const toolDraft = ref<Tool | null>(null);
// True while the draft is a New or Duplicate that is not in the library yet.
const isNewDraft = ref(false);
const errors = ref<string[]>([]);
const notice = ref("");
// An action waiting for the Accept / Discard / Cancel answer.
const pending = ref<(() => void) | null>(null);
const confirmingDelete = ref(false);
// The Default preset a new tool got, with its values as first set. While the tool is new and those
// values are unedited, a change of tool kind brings the built-in values of the new kind with it.
const autoPreset = ref<{ id: string; original: string } | null>(null);

const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v));

// Lengths are stored in mm. The header switch only changes what is shown and typed.
const step = computed(() => (units.value === "in" ? 0.001 : 0.01));
const unitName = computed(() => (units.value === "in" ? "in" : "mm"));
const toD = (mm: number) => (units.value === "in" ? +(mm / 25.4).toFixed(4) : mm);
const fromD = (v: number) => (units.value === "in" ? v * 25.4 : v);
const shownNum = (v: number) => (Number.isFinite(v) ? v : "");
const numFrom = (e: Event) => {
  const raw = (e.target as HTMLInputElement).value;
  return raw === "" ? NaN : Number(raw);
};

const sortedTools = computed(() => [...(lib.value?.tools ?? [])].sort((a, b) => a.number - b.number));

const listItems = computed(() => {
  const q = filter.value.trim().toLowerCase();
  const rows = sortedTools.value.map((t) => ({
    id: t.id,
    title: `T${t.number} ${t.name}`,
    sub: `⌀ ${toD(t.diameter)} ${unitName.value}`,
    label: TOOL_LABELS[t.type],
    search: `T${t.number} ${t.name} ${TOOL_LABELS[t.type]}`,
  }));
  if (isNewDraft.value && toolDraft.value) {
    const d = toolDraft.value;
    rows.push({ id: d.id, title: `T${d.number} ${d.name}`, sub: "not saved", label: TOOL_LABELS[d.type], search: `T${d.number} ${d.name}` });
  }
  return rows.filter((r) => r.search.toLowerCase().includes(q));
});

// The draft differs from the library entry (presets included), or it is a new entry.
const dirty = computed(() => {
  if (!toolDraft.value) return false;
  if (isNewDraft.value) return true;
  const stored = lib.value?.tools.find((t) => t.id === toolDraft.value?.id);
  return JSON.stringify(stored) !== JSON.stringify(toolDraft.value);
});

// Operations of the open project that use the selected tool (matched by T number, the planner's key).
const usedBy = computed(() => {
  if (isNewDraft.value || !selId.value) return [] as string[];
  const stored = lib.value?.tools.find((t) => t.id === selId.value);
  if (!stored) return [];
  return (session.summary?.operations ?? []).filter((o) => o.tool?.number === stored.number).map((o) => o.id);
});

const usageText = computed(() => {
  if (isNewDraft.value) return "";
  if (!session.summary) return "No project is open.";
  if (!usedBy.value.length) return "Not used in this project.";
  return `Used in this project by ${usedBy.value.join(", ")}. Those operations keep their snapshot, so the project does not change until it refreshes.`;
});

const deleteText = computed(() => {
  const d = toolDraft.value;
  const presets = d && d.presets.length ? ` Its ${d.presets.length} preset${d.presets.length === 1 ? "" : "s"} go with it.` : "";
  let tail = "";
  if (session.summary) {
    tail = usedBy.value.length
      ? ` Used in this project by ${usedBy.value.join(", ")}; those operations keep their snapshot, so the project does not change.`
      : " Not used in this project.";
  }
  return `Delete T${d?.number} ${d?.name}?${presets}${tail}`;
});

// Copies each tool the project uses from this library again (spec 4.5). The refresh reads the saved
// library, so an unsaved draft must be saved or discarded first (the button is greyed meanwhile).
async function refreshProject() {
  const refusal = await refreshTools();
  notify(refusal ?? "Project tools refreshed from the library.");
}

// A new id that no tool and no preset in the library uses.
function freeId(prefix: string, taken: string[]): string {
  let n = 1;
  while (taken.includes(`${prefix}-${n}`)) n++;
  return `${prefix}-${n}`;
}

function libraryPresetIds(): string[] {
  const ids = (lib.value?.tools ?? []).flatMap((t) => t.presets.map((p) => p.id));
  if (toolDraft.value) ids.push(...toolDraft.value.presets.map((p) => p.id));
  return ids;
}

function nextNumber(): number {
  const used = sortedTools.value.map((t) => t.number);
  return used.length ? Math.max(...used) + 1 : 1;
}

// Loads the draft for a tool row. Clears messages.
function pick(id: string | null) {
  autoPreset.value = null;
  selId.value = id;
  errors.value = [];
  notice.value = "";
  confirmingDelete.value = false;
  isNewDraft.value = false;
  const t = lib.value?.tools.find((x) => x.id === id);
  toolDraft.value = t ? clone(t) : null;
  selPresetId.value = toolDraft.value?.presets[0]?.id ?? null;
}

function selectFirst() {
  pick(sortedTools.value[0]?.id ?? null);
}

// Runs `action` now when nothing is unsaved. Otherwise it waits for the Accept / Discard / Cancel answer.
function guard(action: () => void) {
  if (!dirty.value) {
    action();
    return;
  }
  pending.value = action;
}

async function resolvePending(choice: "accept" | "discard" | "cancel") {
  const action = pending.value;
  pending.value = null;
  if (!action || choice === "cancel") return;
  if (choice === "accept") {
    if (!(await save())) return;
  } else {
    discardDraft();
  }
  action();
}

// Throws the draft away: a new entry is dropped, a stored one is reset to the library's copy.
function discardDraft() {
  if (isNewDraft.value) {
    isNewDraft.value = false;
    autoPreset.value = null;
    selId.value = null;
    toolDraft.value = null;
    selPresetId.value = null;
    return;
  }
  pick(selId.value);
}

// Client-side checks for values the backend cannot read (an empty number box sends NaN, which
// arrives as null). Everything else is checked by tpc-core on Save.
function notNumbers(): string[] {
  const out: string[] = [];
  const need = (v: unknown, what: string) => {
    if (typeof v !== "number" || !Number.isFinite(v)) out.push(`${what} must be a number`);
  };
  const t = toolDraft.value;
  if (!t) return out;
  need(t.number, "T number");
  need(t.flutes, "Flutes");
  need(t.diameter, "Diameter");
  need(t.cornerRadius, "Corner radius");
  need(t.fluteLength, "Flute length");
  need(t.overallLength, "Overall length");
  need(t.shankDiameter, "Shank diameter");
  need(t.holder.gaugeLength, "Gauge length");
  t.holder.segments.forEach((s, i) => {
    need(s.height, `Holder segment ${i + 1} height`);
    need(s.lowerDiameter, `Holder segment ${i + 1} lower diameter`);
    need(s.upperDiameter, `Holder segment ${i + 1} upper diameter`);
  });
  for (const p of t.presets) {
    need(p.surfaceSpeed, `Surface speed of preset '${p.name}'`);
    need(p.chipLoad, `Chip load of preset '${p.name}'`);
  }
  return out;
}

// Writes the library with the draft in place. True when the check passed and the file is written.
async function save(): Promise<boolean> {
  if (!lib.value || !toolDraft.value) return false;
  const problems = notNumbers();
  if (problems.length) {
    errors.value = problems;
    return false;
  }
  const d = clone(toolDraft.value);
  const next: ToolLibrary = clone(lib.value);
  next.tools = isNewDraft.value ? [...next.tools, d] : next.tools.map((t) => (t.id === d.id ? d : t));
  try {
    await saveToolLibraryFile(next);
  } catch (e) {
    errors.value = failedChecks(e);
    return false;
  }
  lib.value = next;
  pick(d.id);
  notice.value = "Saved.";
  return true;
}

function saveNow() {
  void save();
}

function presetValues(p: Preset): string {
  return JSON.stringify({ s: p.surfaceSpeed, c: p.chipLoad });
}

// A new tool starts with one Default preset: the built-in cutting data for its kind (spec 8.6.1).
// It is part of the draft, so Accept saves it with the tool.
async function newItem() {
  const used = sortedTools.value.map((t) => t.id);
  toolDraft.value = {
    id: freeId("tool", used),
    number: nextNumber(),
    name: "New tool",
    type: "flat_endmill",
    diameter: 6,
    flutes: 2,
    cornerRadius: 0,
    fluteLength: 18,
    shoulderLength: 0,
    overallLength: 50,
    shankDiameter: 6,
    holder: { gaugeLength: 38.1, segments: [] },
    presets: [],
  };
  selId.value = toolDraft.value.id;
  selPresetId.value = null;
  autoPreset.value = null;
  isNewDraft.value = true;
  errors.value = [];
  notice.value = "";
  confirmingDelete.value = false;
  await addDefaultPreset(toolDraft.value);
}

async function addDefaultPreset(tool: Tool) {
  const fresh = await getDefaultPreset(tool.type);
  // The tool may have been replaced while the preset was fetched.
  if (toolDraft.value !== tool) return;
  fresh.id = freeId("preset", libraryPresetIds());
  tool.presets.push(fresh);
  autoPreset.value = { id: fresh.id, original: presetValues(fresh) };
  selPresetId.value = fresh.id;
}

// Copies the tool with its presets. The copy gets the next free T number, and every preset gets an
// id that no other preset uses (preset ids are unique across the library).
function duplicateItem() {
  const base = lib.value?.tools.find((t) => t.id === selId.value);
  if (!base) return;
  const d = clone(base);
  const taken = libraryPresetIds();
  d.id = freeId("tool", (lib.value?.tools ?? []).map((t) => t.id));
  d.number = nextNumber();
  d.name = `${base.name} (copy)`;
  d.presets = d.presets.map((p) => {
    const id = freeId("preset", taken);
    taken.push(id);
    return { ...p, id };
  });
  toolDraft.value = d;
  selId.value = d.id;
  selPresetId.value = d.presets[0]?.id ?? null;
  isNewDraft.value = true;
  errors.value = [];
  notice.value = "";
}

// Delete asks first. A new entry that was never saved is simply dropped.
function requestDelete() {
  if (isNewDraft.value) {
    discardDraft();
    return;
  }
  errors.value = [];
  confirmingDelete.value = true;
}

async function confirmDelete() {
  if (!lib.value || !selId.value) return;
  const next: ToolLibrary = clone(lib.value);
  next.tools = next.tools.filter((t) => t.id !== selId.value);
  try {
    await saveToolLibraryFile(next);
  } catch (e) {
    errors.value = failedChecks(e);
    confirmingDelete.value = false;
    return;
  }
  lib.value = next;
  selectFirst();
  notice.value = "Deleted.";
}

function setToolNum(key: "number" | "flutes", e: number) {
  if (toolDraft.value) toolDraft.value[key] = e;
}
function setToolLen(key: LenKey, e: number) {
  if (toolDraft.value) toolDraft.value[key] = fromD(e);
}
function setGauge(e: number) {
  if (toolDraft.value) toolDraft.value.holder.gaugeLength = fromD(e);
}
function setToolText(key: "name", e: Event) {
  if (toolDraft.value) toolDraft.value[key] = (e.target as HTMLInputElement).value;
}
// A change of kind on a new tool moves the Default preset to the new kind's built-in values,
// unless its values have been edited.
async function setToolKind(e: Event) {
  const tool = toolDraft.value;
  if (!tool) return;
  const kind = (e.target as HTMLSelectElement).value as ToolKind;
  tool.type = kind;
  const auto = autoPreset.value;
  if (!isNewDraft.value || !auto) return;
  const p = tool.presets.find((x) => x.id === auto.id);
  if (!p || presetValues(p) !== auto.original) return;
  const fresh = await getDefaultPreset(kind);
  if (toolDraft.value !== tool || tool.type !== kind) return;
  p.surfaceSpeed = fresh.surfaceSpeed;
  p.chipLoad = fresh.chipLoad;
  autoPreset.value = { id: auto.id, original: presetValues(p) };
}

function segShown(i: number, key: SegKey): number | "" {
  const v = toolDraft.value?.holder.segments[i]?.[key];
  return typeof v === "number" && Number.isFinite(v) ? toD(v) : "";
}
function setSeg(i: number, key: SegKey, e: Event) {
  const seg = toolDraft.value?.holder.segments[i];
  if (!seg) return;
  const v = numFrom(e);
  seg[key] = Number.isFinite(v) ? fromD(v) : NaN;
}
function addSegment() {
  const segs = toolDraft.value?.holder.segments;
  if (!segs) return;
  const top = segs.length ? segs[segs.length - 1].height : 0;
  segs.push({ height: top + 10, lowerDiameter: 20, upperDiameter: 20 });
}
function removeSegment(i: number) {
  toolDraft.value?.holder.segments.splice(i, 1);
}

// Presets of the selected tool. They change the draft only; Save writes them with the tool.
function addPreset() {
  if (!toolDraft.value) return;
  const id = freeId("preset", libraryPresetIds());
  toolDraft.value.presets.push({
    id,
    name: "New preset",
    material: "",
    surfaceSpeed: NEW_PRESET_SURFACE_SPEED,
    chipLoad: NEW_PRESET_CHIP_LOAD,
  });
  selPresetId.value = id;
}
function duplicatePreset() {
  const d = toolDraft.value;
  const base = d?.presets.find((p) => p.id === selPresetId.value);
  if (!d || !base) return;
  const id = freeId("preset", libraryPresetIds());
  const copy: Preset = { ...clone(base), id, name: `${base.name} (copy)` };
  const at = d.presets.indexOf(base);
  d.presets.splice(at + 1, 0, copy);
  selPresetId.value = id;
}
function removePreset() {
  const d = toolDraft.value;
  if (!d || !selPresetId.value) return;
  const at = d.presets.findIndex((p) => p.id === selPresetId.value);
  if (at < 0) return;
  d.presets.splice(at, 1);
  selPresetId.value = d.presets[Math.min(at, d.presets.length - 1)]?.id ?? null;
}
function setPresetText(p: Preset, key: PresetText, e: Event) {
  p[key] = (e.target as HTMLInputElement).value;
}
function setPresetNum(p: Preset, key: PresetNum, e: Event) {
  p[key] = numFrom(e);
}

async function load() {
  try {
    lib.value = await getToolLibrary();
    selectFirst();
  } catch (e) {
    loadError.value = failedChecks(e).join(" ");
  }
}

// Cancel: close now. The draft is dropped with the dialog, so uncommitted edits are lost.
function cancelAndClose() {
  managers.closeManager();
}

// OK: commit the draft when it has changes, then close. A failed check keeps the dialog open.
async function okAndClose() {
  if (dirty.value && !(await save())) return;
  managers.closeManager();
}

// Escape is Cancel. Enter is the default button, Accept, when the draft has changes. Enter on a
// button keeps its own action, and Enter in the list filter or a select is left alone. The listener is
// on the window: a clicked button takes no focus in WebKit, so the dialog cannot hear keys itself.
function onKey(e: KeyboardEvent) {
  if (pending.value || confirmingDelete.value) return;
  if (e.key === "Escape") {
    e.preventDefault();
    cancelAndClose();
    return;
  }
  if (e.key !== "Enter" || !dirty.value) return;
  const t = e.target as HTMLElement;
  if (t instanceof HTMLButtonElement || t instanceof HTMLSelectElement || t.closest(".dlg-list")) return;
  e.preventDefault();
  void save();
}

function requestClose() {
  guard(() => managers.closeManager());
}

onMounted(() => {
  window.addEventListener("keydown", onKey);
  void load();
});
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="modal-back" @mousedown.self="requestClose">
    <div class="dialog" role="dialog" aria-label="Tool Library Manager">
      <header class="dlg-head">
        <strong>Tool Library Manager</strong>
        <span class="muted small">library.db · user folder</span>
        <span class="spacer" />
        <button class="ghost" aria-label="Close" @click="requestClose">✕</button>
      </header>

      <div v-if="loadError" class="errors">{{ loadError }}</div>

      <div v-else-if="lib" class="dlg-cols">
        <aside class="dlg-list">
          <div class="lbl small">User Library</div>
          <input v-model="filter" class="filter" placeholder="Filter tools" />
          <div class="list">
            <button
              v-for="row in listItems"
              :key="row.id"
              class="list-item"
              :class="{ on: row.id === selId }"
              :title="row.label"
              @click="row.id !== selId && guard(() => pick(row.id))"
            >
              <span class="tname">{{ row.title }}</span>
              <small class="muted">{{ row.sub }}</small>
            </button>
          </div>
          <div class="list-actions">
            <button @click="guard(newItem)">New</button>
            <button :disabled="!selId || isNewDraft" @click="guard(duplicateItem)">Duplicate</button>
            <button :disabled="!selId" @click="guard(requestDelete)">Delete</button>
          </div>
        </aside>

        <section v-if="toolDraft" class="dlg-editor">
          <div class="ed-head">
            <label class="field grow">
              <span class="lbl">Name</span>
              <input :value="toolDraft.name" @input="setToolText('name', $event)" />
            </label>
            <NumField label="T number" :modelValue="toolDraft.number" :step="1" :min="1" @update:modelValue="setToolNum('number', $event)" />
            <label class="field">
              <span class="lbl">Type</span>
              <select :value="toolDraft.type" @change="setToolKind">
                <option v-for="k in KINDS" :key="k" :value="k">{{ TOOL_LABELS[k] }}</option>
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
              <NumField label="Diameter" :unit="unitName" :step="step" :modelValue="toD(toolDraft.diameter)" @update:modelValue="setToolLen('diameter', $event)" />
              <NumField label="Flutes" unit="teeth" :step="1" :min="1" :modelValue="toolDraft.flutes" @update:modelValue="setToolNum('flutes', $event)" />
              <NumField
                v-if="toolDraft.type === 'flat_endmill'"
                label="Corner radius"
                :unit="unitName"
                :step="step"
                :min="0"
                :modelValue="toD(toolDraft.cornerRadius)"
                @update:modelValue="setToolLen('cornerRadius', $event)"
              />
              <NumField label="Flute length" :unit="unitName" :step="step" :modelValue="toD(toolDraft.fluteLength)" @update:modelValue="setToolLen('fluteLength', $event)" />
              <NumField label="Overall length" :unit="unitName" :step="step" :modelValue="toD(toolDraft.overallLength)" @update:modelValue="setToolLen('overallLength', $event)" />
              <NumField label="Shank Ø" :unit="unitName" :step="step" :modelValue="toD(toolDraft.shankDiameter)" @update:modelValue="setToolLen('shankDiameter', $event)" />
            </template>

            <template v-else-if="tab === 'Holder'">
              <NumField label="Gauge length" :unit="unitName" :step="step" :modelValue="toD(toolDraft.holder.gaugeLength)" @update:modelValue="setGauge" />
              <table class="seg-table">
                <thead>
                  <tr><th>Height</th><th>Lower Ø</th><th>Upper Ø</th><th /></tr>
                </thead>
                <tbody>
                  <tr v-for="(s, i) in toolDraft.holder.segments" :key="i">
                    <td><input type="number" :step="step" :value="segShown(i, 'height')" @input="setSeg(i, 'height', $event)" /></td>
                    <td><input type="number" :step="step" :value="segShown(i, 'lowerDiameter')" @input="setSeg(i, 'lowerDiameter', $event)" /></td>
                    <td><input type="number" :step="step" :value="segShown(i, 'upperDiameter')" @input="setSeg(i, 'upperDiameter', $event)" /></td>
                    <td><button class="ghost" @click="removeSegment(i)">Remove</button></td>
                  </tr>
                  <tr v-if="!toolDraft.holder.segments.length">
                    <td colspan="4" class="muted small">No segments. The holder is a plain cylinder.</td>
                  </tr>
                </tbody>
              </table>
              <div class="full"><button @click="addSegment">Add segment</button></div>
            </template>

            <template v-else>
              <div class="tbd">Speeds fields are TBD. The owner will define them. Nothing is stored here yet.</div>
            </template>
          </div>
          <div class="usage-row">
            <p class="usage muted small">{{ usageText }}</p>
            <button
              :disabled="!session.summary || dirty"
              :title="dirty ? 'Save or discard this tool first: the refresh reads the saved library.' : 'Copy the tools this project uses again from the library, so a renumbered tool is picked up. One undo step.'"
              @click="refreshProject"
            >Refresh project</button>
          </div>

          <section class="presets">
            <div class="pr-head">
              <strong>Material presets</strong>
              <span class="muted small">for this tool</span>
              <span class="spacer" />
              <button @click="addPreset">Add</button>
              <button :disabled="!selPresetId" @click="duplicatePreset">Duplicate</button>
              <button :disabled="!selPresetId" @click="removePreset">Delete</button>
            </div>
            <table class="seg-table preset-table">
              <thead>
                <tr><th>Name</th><th>Material</th><th>Surface speed (m/min)</th><th>Chip load (mm/tooth)</th></tr>
              </thead>
              <tbody>
                <tr
                  v-for="p in toolDraft.presets"
                  :key="p.id"
                  :class="{ on: p.id === selPresetId }"
                  @click="selPresetId = p.id"
                >
                  <td><input :value="p.name" @input="setPresetText(p, 'name', $event)" /></td>
                  <td><input :value="p.material" @input="setPresetText(p, 'material', $event)" /></td>
                  <td><input type="number" step="1" min="0" :value="shownNum(p.surfaceSpeed)" @input="setPresetNum(p, 'surfaceSpeed', $event)" /></td>
                  <td><input type="number" step="0.001" min="0" :value="shownNum(p.chipLoad)" @input="setPresetNum(p, 'chipLoad', $event)" /></td>
                </tr>
                <tr v-if="!toolDraft.presets.length">
                  <td colspan="4" class="muted small">No presets. Add one for a material this tool cuts.</td>
                </tr>
              </tbody>
            </table>
          </section>
        </section>

        <section v-else class="dlg-editor muted">Pick a tool or press New.</section>
      </div>

      <ul v-if="errors.length" class="errors">
        <li v-for="e in errors" :key="e">{{ e }}</li>
      </ul>

      <footer v-if="pending" class="dlg-foot">
        <span>Unsaved changes. Accept them, discard them, or cancel?</span>
        <span class="spacer" />
        <button @click="resolvePending('cancel')">Cancel</button>
        <button @click="resolvePending('discard')">Discard</button>
        <button class="primary" @click="resolvePending('accept')">Accept</button>
      </footer>
      <footer v-else-if="confirmingDelete" class="dlg-foot">
        <span>{{ deleteText }}</span>
        <span class="spacer" />
        <button @click="confirmingDelete = false">Cancel</button>
        <button class="primary" @click="confirmDelete">Delete</button>
      </footer>
      <footer v-else class="dlg-foot">
        <span class="muted small">{{ notice || (dirty ? "Unsaved changes." : "") }}</span>
        <span class="spacer" />
        <button @click="cancelAndClose">Cancel</button>
        <button class="primary" :disabled="!dirty || !lib" @click="saveNow">Accept</button>
        <button :disabled="!lib" @click="okAndClose">OK</button>
      </footer>
    </div>
  </div>
</template>
