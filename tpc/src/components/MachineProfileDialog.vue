<script setup lang="ts">
// Machine Profile Manager (spec 8.6.2, D-42). A list on the left, a tabbed editor on the right.
// A project keeps its own copy of the profile it uses (spec 4.5), so saving here changes no
// project until that project refreshes its copy. Edits go to a draft. Changing the selection, or
// closing with unsaved edits, asks Accept, Discard, or Cancel. Accept runs the checks in tpc-core.
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import NumField from "./NumField.vue";
import { session } from "../session";
import { useManagersStore } from "../managers";
import {
  deleteMachineProfile,
  failedChecks,
  getMachineProfile,
  listMachineProfiles,
  saveMachineProfile,
  type MachineProfile,
  type ProfileEntry,
} from "../library";

const managers = useManagersStore();

const DEFAULT_ID = "centroid-cnc12";
const TABS = ["Controller", "Travel", "Spindle", "Rotary", "Margins", "Strategies"] as const;
type Tab = (typeof TABS)[number];
// The strategy ids of S1 (spec 8.6.2). The core refuses an unknown id on Save.
const STRATEGIES: { id: string; label: string }[] = [
  { id: "contour", label: "Contour" },
  { id: "pocket.contour_parallel", label: "Pocket (contour parallel)" },
  { id: "pocket.adaptive", label: "Adaptive pocket" },
  { id: "slot.trochoidal", label: "Trochoidal slot" },
  { id: "bore.spiral", label: "Bore" },
  { id: "drill.cycle", label: "Drill cycle" },
  { id: "face.parallel", label: "Facing (parallel passes)" },
];
const DIALECTS = ["centroid.rhai"];
type OptNum =
  | "clearance_z"
  | "z_max_mm"
  | "rapid_feed"
  | "max_spindle_rpm"
  | "max_feed_mm_min"
  | "retract_margin_mm"
  | "flute_margin_mm"
  | "angle_tolerance_deg"
  | "grid_mm";

const entries = ref<ProfileEntry[]>([]);
const loadError = ref("");
const filter = ref("");
const tab = ref<Tab>("Controller");
const selId = ref<string | null>(null);
const stored = ref<MachineProfile | null>(null);
const draft = ref<MachineProfile | null>(null);
const draftId = ref("");
const isNewDraft = ref(false);
const errors = ref<string[]>([]);
const notice = ref("");
const pending = ref<(() => void) | null>(null);
const confirmingDelete = ref(false);

const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v));
const shownNum = (v: unknown): number | "" => (typeof v === "number" && Number.isFinite(v) ? v : "");

const sorted = computed(() =>
  [...entries.value].sort((a, b) => (a.name ?? a.id).localeCompare(b.name ?? b.id)),
);
const listItems = computed(() => {
  const q = filter.value.trim().toLowerCase();
  const rows = sorted.value.map((e) => ({ id: e.id, title: e.name ?? e.id, sub: e.error ? "unreadable" : e.id, error: e.error }));
  if (isNewDraft.value) rows.push({ id: selId.value ?? "", title: draft.value?.name ?? "New profile", sub: "not saved", error: null });
  return rows.filter((r) => `${r.title} ${r.sub}`.toLowerCase().includes(q));
});

const dirty = computed(() => {
  if (!draft.value) return false;
  if (isNewDraft.value) return true;
  return JSON.stringify(stored.value) !== JSON.stringify(draft.value);
});

const usageText = computed(() => {
  if (!session.summary) return "No project is open.";
  if (isNewDraft.value) return "";
  return session.summary.machineProfile === selId.value
    ? "Used by the open project. The project keeps its own copy until it refreshes it."
    : "Not used by the open project.";
});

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

function discardDraft() {
  if (isNewDraft.value) {
    isNewDraft.value = false;
    draft.value = null;
    selId.value = null;
    return;
  }
  void pick(selId.value);
}

async function pick(id: string | null) {
  selId.value = id;
  errors.value = [];
  notice.value = "";
  confirmingDelete.value = false;
  isNewDraft.value = false;
  stored.value = null;
  draft.value = null;
  if (!id) return;
  try {
    const p = await getMachineProfile(id);
    stored.value = clone(p);
    draft.value = clone(p);
  } catch (e) {
    errors.value = failedChecks(e);
  }
}

function selectFirst() {
  void pick(sorted.value[0]?.id ?? null);
}

async function refreshList() {
  try {
    entries.value = await listMachineProfiles();
  } catch (e) {
    loadError.value = failedChecks(e).join(" ");
  }
}

function freeId(base: string): string {
  let n = 1;
  while (entries.value.some((e) => e.id === `${base}-${n}`)) n++;
  return `${base}-${n}`;
}

function newItem() {
  draft.value = {
    name: "New machine",
    dialect: "centroid.rhai",
    g0_interpolation: "per_axis",
    units: "mm",
    allowed_strategies: STRATEGIES.map((s) => s.id),
  };
  stored.value = null;
  draftId.value = freeId("machine");
  selId.value = draftId.value;
  isNewDraft.value = true;
  errors.value = [];
  notice.value = "";
  confirmingDelete.value = false;
}

function duplicateItem() {
  if (!stored.value || !selId.value) return;
  const base = clone(stored.value);
  base.name = `${base.name ?? selId.value} (copy)`;
  draft.value = base;
  draftId.value = freeId(selId.value);
  selId.value = draftId.value;
  isNewDraft.value = true;
  errors.value = [];
  notice.value = "";
}

// Problems the backend cannot read: an empty box in a required pair arrives as null. Every other
// rule is checked by tpc-core on Save.
function clientProblems(id: string): string[] {
  const out: string[] = [];
  if (isNewDraft.value) {
    if (!/^[A-Za-z0-9_-]+$/.test(id)) out.push("Profile id may use only letters, digits, '-' and '_'");
    else if (entries.value.some((e) => e.id === id)) out.push(`A profile with id '${id}' already exists`);
  }
  const d = draft.value;
  if (!d) return out;
  const need = (v: unknown, what: string) => {
    if (typeof v !== "number" || !Number.isFinite(v)) out.push(`${what} must be a number`);
  };
  if (d.travel_mm) {
    for (const axis of ["x", "y", "z"] as const) {
      need(d.travel_mm[axis][0], `Travel ${axis} min`);
      need(d.travel_mm[axis][1], `Travel ${axis} max`);
    }
  }
  if (d.home_mm) d.home_mm.forEach((v, i) => need(v, `Home ${"XYZ"[i]}`));
  if (d.spindle_nose) {
    need(d.spindle_nose.diameter, "Spindle nose diameter");
    need(d.spindle_nose.gauge_length, "Spindle nose gauge length");
  }
  if (d.a_axis?.travel_deg) {
    need(d.a_axis.travel_deg[0], "A-axis travel min");
    need(d.a_axis.travel_deg[1], "A-axis travel max");
  }
  return out;
}

async function save(): Promise<boolean> {
  if (!draft.value) return false;
  const id = isNewDraft.value ? draftId.value.trim() : selId.value ?? "";
  const problems = clientProblems(id);
  if (problems.length) {
    errors.value = problems;
    return false;
  }
  try {
    await saveMachineProfile(id, clone(draft.value));
  } catch (e) {
    errors.value = failedChecks(e);
    return false;
  }
  await refreshList();
  stored.value = clone(draft.value);
  selId.value = id;
  isNewDraft.value = false;
  errors.value = [];
  notice.value = "Saved.";
  return true;
}

function saveNow() {
  void save();
}

function requestDelete() {
  if (isNewDraft.value) {
    discardDraft();
    return;
  }
  errors.value = [];
  confirmingDelete.value = true;
}

async function confirmDelete() {
  if (!selId.value) return;
  const id = selId.value;
  try {
    await deleteMachineProfile(id);
  } catch (e) {
    errors.value = failedChecks(e);
    confirmingDelete.value = false;
    return;
  }
  await refreshList();
  confirmingDelete.value = false;
  selectFirst();
  notice.value = `Deleted ${id}.`;
}

const deleteText = computed(() => {
  const id = selId.value ?? "";
  return `Delete ${id}? Projects keep their own copy of the profile, so no project changes.`;
});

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

function setText(key: "name" | "dialect" | "g0_interpolation" | "units" | "retract_style", e: Event) {
  if (!draft.value) return;
  const v = (e.target as HTMLInputElement | HTMLSelectElement).value;
  if (key === "name") draft.value.name = v === "" ? null : v;
  else if (key === "retract_style") draft.value.retract_style = v === "" ? null : (v as MachineProfile["retract_style"]);
  else if (key === "dialect") draft.value.dialect = v;
  else if (key === "g0_interpolation") draft.value.g0_interpolation = v as MachineProfile["g0_interpolation"];
  else draft.value.units = v;
}

// An optional number: an empty box clears it (null), which the core reads as unset.
function setOpt(key: OptNum, v: number) {
  if (draft.value) draft.value[key] = Number.isFinite(v) ? v : null;
}

function setTravel(axis: "x" | "y" | "z", i: 0 | 1, v: number) {
  if (!draft.value) return;
  draft.value.travel_mm ??= { x: [NaN, NaN], y: [NaN, NaN], z: [NaN, NaN] };
  draft.value.travel_mm[axis][i] = v;
}

function setHome(i: 0 | 1 | 2, v: number) {
  if (!draft.value) return;
  draft.value.home_mm ??= [NaN, NaN, NaN];
  draft.value.home_mm[i] = v;
}

function setNose(key: "diameter" | "gauge_length", v: number) {
  if (!draft.value) return;
  draft.value.spindle_nose ??= { diameter: NaN, gauge_length: NaN };
  draft.value.spindle_nose[key] = v;
}

function toggleStrategy(id: string, e: Event) {
  if (!draft.value) return;
  const on = (e.target as HTMLInputElement).checked;
  const cur = draft.value.allowed_strategies.filter((s) => s !== id);
  draft.value.allowed_strategies = on ? [...cur, id] : cur;
}

onMounted(async () => {
  window.addEventListener("keydown", onKey);
  await refreshList();
  selectFirst();
});
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="modal-back" @mousedown.self="requestClose">
    <div class="dialog" role="dialog" aria-label="Machine Profile Manager">
      <header class="dlg-head">
        <strong>Machine Profile Manager</strong>
        <span class="muted small">library.db · user folder</span>
        <span class="spacer" />
        <button class="ghost" aria-label="Close" @click="requestClose">✕</button>
      </header>

      <div v-if="loadError" class="errors">{{ loadError }}</div>

      <div v-else class="dlg-cols">
        <aside class="dlg-list">
          <input v-model="filter" class="filter" placeholder="Filter profiles" />
          <div class="list">
            <button
              v-for="row in listItems"
              :key="row.id"
              class="list-item"
              :class="{ on: row.id === selId }"
              @click="row.id !== selId && guard(() => void pick(row.id))"
            >
              <span class="tname">{{ row.title }}</span>
              <small class="muted">{{ row.sub }}</small>
            </button>
          </div>
          <div class="list-actions">
            <button @click="guard(newItem)">New</button>
            <button :disabled="!stored || isNewDraft" @click="guard(duplicateItem)">Duplicate</button>
            <button
              :disabled="!selId || selId === DEFAULT_ID"
              :title="selId === DEFAULT_ID ? 'The default profile is kept for new projects' : ''"
              @click="guard(requestDelete)"
            >Delete</button>
          </div>
        </aside>

        <section v-if="draft" class="dlg-editor">
          <div class="ed-head">
            <label class="field grow name-row">
              <span class="lbl">Name</span>
              <input :value="draft.name ?? ''" @input="setText('name', $event)" />
            </label>
            <label class="field">
              <span class="lbl">Id</span>
              <input v-if="isNewDraft" v-model="draftId" class="mono" />
              <span v-else class="mono muted">{{ selId }}</span>
            </label>
            <label class="field">
              <span class="lbl">Dialect</span>
              <select :value="draft.dialect" @change="setText('dialect', $event)">
                <option v-for="d in DIALECTS" :key="d" :value="d">{{ d }}</option>
              </select>
            </label>
          </div>

          <div class="card-tabs">
            <button v-for="t in TABS" :key="t" :class="{ on: tab === t }" @click="tab = t">{{ t }}</button>
          </div>

          <div class="ed-body">
            <template v-if="tab === 'Controller'">
              <label class="field">
                <span class="lbl">Native units</span>
                <select :value="draft.units" @change="setText('units', $event)">
                  <option value="mm">mm</option>
                  <option value="in">in</option>
                </select>
              </label>
              <label class="field">
                <span class="lbl">G0 move</span>
                <select :value="draft.g0_interpolation" @change="setText('g0_interpolation', $event)">
                  <option value="per_axis">Per axis (Z, then XY, then Z)</option>
                  <option value="linear">Linear</option>
                </select>
              </label>
              <label class="field">
                <span class="lbl">Retract style</span>
                <select :value="draft.retract_style ?? ''" @change="setText('retract_style', $event)">
                  <option value="">Not set</option>
                  <option value="G53_G0_Z0">G53 G0 Z0</option>
                  <option value="clearance_plane">Clearance plane</option>
                </select>
              </label>
              <label class="field">
                <span class="lbl">Arc format</span>
                <span class="muted">IJK. R is not built yet (D-45).</span>
              </label>
              <p class="full muted small">
                Units and retract style are stored with the profile. The emitter does not read them yet.
              </p>
            </template>

            <template v-else-if="tab === 'Travel'">
              <p class="full muted small">Travel per axis, in machine coordinates. Min must be below max.</p>
              <NumField label="X min" unit="mm" :modelValue="draft.travel_mm?.x[0]" @update:modelValue="setTravel('x', 0, $event)" />
              <NumField label="X max" unit="mm" :modelValue="draft.travel_mm?.x[1]" @update:modelValue="setTravel('x', 1, $event)" />
              <NumField label="Y min" unit="mm" :modelValue="draft.travel_mm?.y[0]" @update:modelValue="setTravel('y', 0, $event)" />
              <NumField label="Y max" unit="mm" :modelValue="draft.travel_mm?.y[1]" @update:modelValue="setTravel('y', 1, $event)" />
              <NumField label="Z min" unit="mm" :modelValue="draft.travel_mm?.z[0]" @update:modelValue="setTravel('z', 0, $event)" />
              <NumField label="Z max" unit="mm" :modelValue="draft.travel_mm?.z[1]" @update:modelValue="setTravel('z', 1, $event)" />
              <p class="full muted small">Z ceiling and clearance Z for the travel and transition checks. Z ceiling must be at least clearance Z.</p>
              <NumField label="Z ceiling" unit="mm" :modelValue="draft.z_max_mm" @update:modelValue="setOpt('z_max_mm', $event)" />
              <NumField label="Clearance Z" unit="mm" :modelValue="draft.clearance_z" @update:modelValue="setOpt('clearance_z', $event)" />
              <NumField label="Home X" unit="mm" :modelValue="draft.home_mm?.[0]" @update:modelValue="setHome(0, $event)" />
              <NumField label="Home Y" unit="mm" :modelValue="draft.home_mm?.[1]" @update:modelValue="setHome(1, $event)" />
              <NumField label="Home Z" unit="mm" :modelValue="draft.home_mm?.[2]" @update:modelValue="setHome(2, $event)" />
            </template>

            <template v-else-if="tab === 'Spindle'">
              <NumField label="Rapid feed" unit="mm/min" :step="100" :modelValue="draft.rapid_feed" @update:modelValue="setOpt('rapid_feed', $event)" />
              <NumField label="Max spindle" unit="rpm" :step="100" :modelValue="draft.max_spindle_rpm" @update:modelValue="setOpt('max_spindle_rpm', $event)" />
              <NumField label="Max feed" unit="mm/min" :step="100" :modelValue="draft.max_feed_mm_min" @update:modelValue="setOpt('max_feed_mm_min', $event)" />
              <NumField label="Nose Ø" unit="mm" :modelValue="draft.spindle_nose?.diameter" @update:modelValue="setNose('diameter', $event)" />
              <NumField label="Gauge length" unit="mm" :modelValue="draft.spindle_nose?.gauge_length" @update:modelValue="setNose('gauge_length', $event)" />
              <p class="full muted small">Spindle nose geometry is used from S2 (spec 5.5).</p>
            </template>

            <template v-else-if="tab === 'Rotary'">
              <p class="full muted small">The A axis is greyed out in S1. It is used from S3.</p>
              <label class="field dis">
                <span class="lbl">A axis enabled</span>
                <input type="checkbox" disabled :checked="!!draft.a_axis?.enabled" />
              </label>
              <label class="field dis">
                <span class="lbl">Sign</span>
                <select disabled :value="draft.a_axis?.sign ?? ''">
                  <option value="">Not set</option>
                  <option :value="1">+1</option>
                  <option :value="-1">-1</option>
                </select>
              </label>
              <NumField label="Travel min" unit="deg" :modelValue="draft.a_axis?.travel_deg?.[0]" disabled />
              <NumField label="Travel max" unit="deg" :modelValue="draft.a_axis?.travel_deg?.[1]" disabled />
              <NumField label="Center X" unit="mm" :modelValue="draft.rotary_center_mm?.[0]" disabled />
              <NumField label="Center Y" unit="mm" :modelValue="draft.rotary_center_mm?.[1]" disabled />
              <NumField label="Center Z" unit="mm" :modelValue="draft.rotary_center_mm?.[2]" disabled />
            </template>

            <template v-else-if="tab === 'Margins'">
              <NumField label="Retract margin" unit="mm" :min="0" :modelValue="draft.retract_margin_mm" @update:modelValue="setOpt('retract_margin_mm', $event)" />
              <NumField label="Flute margin" unit="mm" :modelValue="draft.flute_margin_mm" @update:modelValue="setOpt('flute_margin_mm', $event)" />
              <NumField label="Angle tolerance" unit="deg" :modelValue="draft.angle_tolerance_deg" @update:modelValue="setOpt('angle_tolerance_deg', $event)" />
              <NumField label="Grid" unit="mm" :modelValue="draft.grid_mm" @update:modelValue="setOpt('grid_mm', $event)" />
              <p class="full muted small">Grid is used from S2. Retract margin may be zero. The others must be above zero.</p>
            </template>

            <template v-else>
              <fieldset class="full strat">
                <legend class="lbl">Strategies allowed on this machine</legend>
                <label v-for="s in STRATEGIES" :key="s.id" class="check">
                  <input
                    type="checkbox"
                    :checked="draft.allowed_strategies.includes(s.id)"
                    @change="toggleStrategy(s.id, $event)"
                  />
                  <span>{{ s.label }}</span>
                  <span class="mono muted small">{{ s.id }}</span>
                </label>
              </fieldset>
            </template>
          </div>

          <p class="usage muted small">{{ usageText }}</p>
        </section>

        <section v-else class="dlg-editor muted">
          {{ errors.length ? "" : "Pick a profile or press New." }}
        </section>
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
        <button class="primary" :disabled="!dirty" @click="saveNow">Accept</button>
        <button @click="okAndClose">OK</button>
      </footer>
    </div>
  </div>
</template>
