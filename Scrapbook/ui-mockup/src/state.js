// Mockup state. Mirrors the spec's rules (Sections 8.4 to 8.8). No real CAM or file I/O.
import { reactive, computed, watch } from 'vue';
import { STOCK_TOP, buildPath } from './paths.js';

export const FACTORY = {
  pocket:  { feedXY: 1200, feedZ: 400, spindleRpm: 12000, coolant: 'flood', depthTop: 10, depthBottom: -8, clearance: 25, retract: 15, heightFeed: 12, stepdown: 2, stepover: 2.4, stockToLeave: 0 },
  contour: { feedXY: 1000, feedZ: 300, spindleRpm: 12000, coolant: 'flood', depthTop: 10, depthBottom: -8, clearance: 25, retract: 15, heightFeed: 12, stepdown: 2, stockToLeave: 0 },
  drill:   { feedZ: 150, spindleRpm: 3000, coolant: 'flood', zBottom: -8, clearance: 25, retract: 15, heightFeed: 12, peck: 2, dwell: 0 },
};

export const TABS = ['Speeds', 'Geometry', 'Heights', 'Passes'];
export const COOLANT = ['flood', 'mist', 'off'];
export const TOOL_TYPES = { flat_endmill: 'Flat endmill', ball_endmill: 'Ball endmill', drill: 'Drill' };

export const FIELDS = {
  pocket:  { Speeds: ['feedXY', 'feedZ', 'spindleRpm', 'coolant'], Geometry: ['depthTop', 'depthBottom'], Heights: ['clearance', 'retract', 'heightFeed'], Passes: ['stepdown', 'stepover', 'stockToLeave'] },
  contour: { Speeds: ['feedXY', 'feedZ', 'spindleRpm', 'coolant'], Geometry: ['depthTop', 'depthBottom'], Heights: ['clearance', 'retract', 'heightFeed'], Passes: ['stepdown', 'stockToLeave'] },
  drill:   { Speeds: ['feedZ', 'spindleRpm', 'coolant'], Geometry: ['zBottom'], Heights: ['clearance', 'retract', 'heightFeed'], Passes: ['peck', 'dwell'] },
};

export const LABELS = {
  feedXY: ['Feed XY', 'mm/min'], feedZ: ['Feed Z', 'mm/min'], spindleRpm: ['Spindle', 'rpm'], coolant: ['Coolant', ''],
  depthTop: ['Depth top', 'mm'], depthBottom: ['Depth bottom', 'mm'], zBottom: ['Z bottom', 'mm'],
  clearance: ['Clearance', 'mm'], retract: ['Retract', 'mm'], heightFeed: ['Feed to height', 'mm/min'],
  stepdown: ['Stepdown', 'mm'], stepover: ['Stepover', 'mm'], stockToLeave: ['Stock to leave', 'mm'],
  peck: ['Peck', 'mm'], dwell: ['Dwell', 's'],
};

const LS = { defaults: 'tpc-mock.userDefaults', tools: 'tpc-mock.tools', machines: 'tpc-mock.machines', ui: 'tpc-mock.ui' };
const clone = (v) => JSON.parse(JSON.stringify(v));
function load(key, fallback) {
  try {
    const raw = localStorage.getItem(key);
    return raw ? JSON.parse(raw) : clone(fallback);
  } catch {
    return clone(fallback);
  }
}

export const INITIAL_TOOLS = [
  { id: 't1', number: 1, name: '4 mm ball endmill', type: 'ball_endmill', diameter: 4, cornerRadius: 2, fluteLength: 12, overallLength: 40, shankDiameter: 4, holder: { gaugeLength: 30, segments: [{ height: 15, lower: 30, upper: 30 }] }, speeds: 'TBD' },
  { id: 't2', number: 2, name: '3 mm drill', type: 'drill', diameter: 3, cornerRadius: 0, fluteLength: 18, overallLength: 50, shankDiameter: 3, holder: { gaugeLength: 30, segments: [] }, speeds: 'TBD' },
  { id: 't3', number: 3, name: '6 mm flat endmill', type: 'flat_endmill', diameter: 6, cornerRadius: 0, fluteLength: 18, overallLength: 50, shankDiameter: 6, holder: { gaugeLength: 38.1, segments: [{ height: 17.46, lower: 47, upper: 47 }] }, speeds: 'TBD' },
  { id: 't4', number: 4, name: '12 mm flat endmill', type: 'flat_endmill', diameter: 12, cornerRadius: 0, fluteLength: 30, overallLength: 75, shankDiameter: 12, holder: { gaugeLength: 38.1, segments: [] }, speeds: 'TBD' },
];

export const INITIAL_MACHINES = [
  {
    id: 'centroid-cnc12', name: 'Centroid CNC12 (mill)', dialect: 'centroid.rhai', nativeUnits: 'mm',
    g0Interpolation: 'per_axis', retractStyle: 'G53_G0_Z0', arcFormat: 'IJK',
    travel: { x: [-200, 200], y: [-150, 150], z: [-120, 0] }, home: [0, 0, 0],
    spindleNose: { diameter: 47, gauge: 38.1 }, rapidFeed: 5000,
    rotary: { enabled: false },
    margins: { retract: 5, flute: 1, angleTol: 0.1, grid: 0.1 },
    strategies: { contour: true, pocketContourParallel: true, drillCycle: true },
  },
];

const SEED_OPS = [
  { id: 'OP01', name: 'Pocket 1', kind: 'pocket', toolId: 't3', visible: true, params: clone(FACTORY.pocket) },
  { id: 'OP02', name: 'Contour', kind: 'contour', toolId: 't3', visible: true, params: clone(FACTORY.contour) },
  { id: 'OP03', name: 'Drill G81', kind: 'drill', toolId: 't2', visible: true, params: clone(FACTORY.drill) },
  { id: 'OP04', name: 'Drill G83', kind: 'drill', toolId: 't2', visible: true, params: { ...clone(FACTORY.drill), peck: 2 } },
  { id: 'OP05', name: 'Pocket 2', kind: 'pocket', toolId: 't3', visible: true, params: { ...clone(FACTORY.pocket), depthBottom: -4 } },
];

export const store = reactive({
  ops: clone(SEED_OPS),
  selectedId: 'OP02',
  card: null,              // { opId, toolId, draft, tab, errors }
  dialog: null,            // 'tools' | 'machines' | null
  tools: load(LS.tools, INITIAL_TOOLS),
  machines: load(LS.machines, INITIAL_MACHINES),
  userDefaults: load(LS.defaults, {}),
  ui: load(LS.ui, { cardPos: { x: 470, y: 70 }, view: 'sequence' }),
  toast: '',
  undoStack: [],
  redoStack: [],
  dirty: [],               // op ids to regenerate (runtime only)
  play: { playing: false, speed: 10, pos: 0 },   // pos: fractional index into the selected path
});

watch(() => store.tools, (v) => localStorage.setItem(LS.tools, JSON.stringify(v)), { deep: true });
watch(() => store.machines, (v) => localStorage.setItem(LS.machines, JSON.stringify(v)), { deep: true });
watch(() => store.userDefaults, (v) => localStorage.setItem(LS.defaults, JSON.stringify(v)), { deep: true });
watch(() => store.ui, (v) => localStorage.setItem(LS.ui, JSON.stringify(v)), { deep: true });

export function resetMockup() {
  Object.values(LS).forEach((k) => localStorage.removeItem(k));
  location.reload();
}

// ---- lookups -----------------------------------------------------------------
export const locked = computed(() => !!store.card);
export const lastOpId = computed(() => (store.ops.length ? store.ops[store.ops.length - 1].id : null));
export function opById(id) { return store.ops.find((o) => o.id === id); }
export function toolById(id) { return store.tools.find((t) => t.id === id); }
export function toolsFor(kind) {
  const ok = kind === 'drill' ? ['drill'] : ['flat_endmill', 'ball_endmill'];
  return store.tools.filter((t) => ok.includes(t.type)).slice().sort((a, b) => a.number - b.number);
}
export function resolved(kind, key) { return store.userDefaults[kind]?.[key] ?? FACTORY[kind][key]; }
export function tagFor(kind, key, value) { return value === resolved(kind, key) ? 'default' : 'edited'; }
export function allKeys(kind) { return Object.values(FIELDS[kind]).flat(); }
export function resolvedParams(kind) {
  const out = {};
  for (const k of allKeys(kind)) out[k] = resolved(kind, k);
  return out;
}
export function nextOpId() {
  const n = Math.max(0, ...store.ops.map((o) => Number(o.id.slice(2)))) + 1;
  return 'OP' + String(n).padStart(2, '0');
}
export function toolNumber(tool) { return tool ? 'T' + tool.number : '—'; }
export const selectedOp = computed(() => opById(store.selectedId));
export const selectedPath = computed(() => {
  const op = selectedOp.value;
  return op ? buildPath(op, toolById(op.toolId)) : [];
});

// Every visible operation's path is drawn; the selected one is bright and drives the playback marker.
export const visiblePaths = computed(() =>
  store.ops
    .filter((o) => o.visible !== false)
    .map((o) => ({ id: o.id, pts: buildPath(o, toolById(o.toolId)), selected: o.id === store.selectedId })));

// Status of an operation's toolpath: 'valid' | 'warning' | 'error', with a message.
export function opStatus(op) {
  const errs = validate(op.kind, op.params, op.toolId);
  if (errs.length) return { state: 'error', msg: errs[0] };
  if (store.dirty.includes(op.id)) return { state: 'warning', msg: 'Toolpath is out of date and will be regenerated. Post again.' };
  return { state: 'valid', msg: 'Toolpath is valid.' };
}

// ---- undo / redo -------------------------------------------------------------
function commit(cmd) {
  cmd.apply();
  store.undoStack.push(cmd);
  store.redoStack.splice(0);
}
export function undo() {
  if (!canUndo.value) return;
  const c = store.undoStack.pop();
  c.revert();
  store.redoStack.push(c);
}
export function redo() {
  if (!canRedo.value) return;
  const c = store.redoStack.pop();
  c.apply();
  store.undoStack.push(c);
}
export const canUndo = computed(() => !locked.value && !store.dialog && store.undoStack.length > 0);
export const canRedo = computed(() => !locked.value && !store.dialog && store.redoStack.length > 0);
export const undoLabel = computed(() => (store.undoStack.length ? store.undoStack[store.undoStack.length - 1].label : ''));
export const redoLabel = computed(() => (store.redoStack.length ? store.redoStack[store.redoStack.length - 1].label : ''));

function markDirty(ids) {
  store.dirty = [...new Set([...store.dirty, ...ids])];
}
// Ids from the first differing index onward: that entry and everything after it.
function downstreamIds(before, after) {
  for (let i = 0; i < after.length; i++) {
    if (!before[i] || JSON.stringify(before[i]) !== JSON.stringify(after[i])) {
      return after.slice(i).map((o) => o.id);
    }
  }
  return [];
}
function afterListChange(key) {
  if (key !== 'ops') return;
  if (!store.ops.some((o) => o.id === store.selectedId)) store.selectedId = store.ops[0]?.id ?? null;
}
function swapList(key, label, before, after) {
  return {
    label,
    apply() {
      if (key === 'ops') markDirty(downstreamIds(before, after));
      store[key] = clone(after);
      afterListChange(key);
    },
    revert() {
      if (key === 'ops') markDirty(downstreamIds(after, before));
      store[key] = clone(before);
      afterListChange(key);
    },
  };
}
// One undo step per call. Mutates a copy of the list and commits it.
function editList(key, label, mutate) {
  if (locked.value) return;
  const before = clone(store[key]);
  const after = clone(store[key]);
  mutate(after);
  if (JSON.stringify(before) === JSON.stringify(after)) return;
  commit(swapList(key, label, before, after));
}

// Library edits (tools, machine profiles) are not undoable (Entry 15, Section 8.6).
function editLibrary(key, _label, mutate) {
  const next = clone(store[key]);
  mutate(next);
  store[key] = next;
}

// ---- operations --------------------------------------------------------------
export function addOperation(kind) {
  if (locked.value || store.dialog) return;
  const id = nextOpId();
  const names = { pocket: 'Pocket', contour: 'Contour', drill: 'Drill' };
  const op = {
    id,
    name: `${names[kind]} ${id.slice(2)}`,
    kind,
    toolId: kind === 'drill' ? 't2' : 't3',
    visible: true,
    params: resolvedParams(kind),
  };
  editList('ops', `Add ${id}`, (arr) => arr.push(op));
  if (store.ops.some((o) => o.id === id)) store.selectedId = id;
}
export function deleteOp(id) {
  if (!id || locked.value || store.dialog) return;
  editList('ops', `Delete ${id}`, (arr) => {
    const i = arr.findIndex((o) => o.id === id);
    if (i >= 0) arr.splice(i, 1);
  });
}
export function duplicateOp(id) {
  if (locked.value || store.dialog) return;
  const src = opById(id);
  if (!src) return;
  const nid = nextOpId();
  editList('ops', `Duplicate ${id}`, (arr) => {
    const i = arr.findIndex((o) => o.id === id);
    arr.splice(i + 1, 0, { ...clone(src), id: nid, name: `${src.name} copy` });
  });
  if (store.ops.some((o) => o.id === nid)) store.selectedId = nid;
}
export function renameOp(id, name) {
  const n = String(name).trim();
  if (!n || locked.value || store.dialog) return;
  editList('ops', `Rename ${id}`, (arr) => { const o = arr.find((x) => x.id === id); if (o) o.name = n; });
}
export function toggleVisible(id) {
  const o = opById(id);
  if (o) o.visible = o.visible === false;   // display state, not a program change: no undo step
}
export function deleteSelected() {
  const id = store.selectedId;
  if (!id) return;
  editList('ops', `Delete ${id}`, (arr) => {
    const i = arr.findIndex((o) => o.id === id);
    if (i >= 0) arr.splice(i, 1);
  });
}
export function moveOp(from, to) {
  if (from === to || from == null || to == null) return;
  const id = store.ops[from]?.id;
  editList('ops', `Reorder ${id}`, (arr) => {
    const [m] = arr.splice(from, 1);
    arr.splice(to, 0, m);
  });
}
export function selectOp(id) {
  if (locked.value || store.dialog) return;
  store.selectedId = id;
  store.play.pos = 0;
}

// ---- operation card (floating, staged) ----------------------------------------
export function validate(kind, d, toolId) {
  const errs = [];
  for (const k of allKeys(kind)) {
    if (k === 'coolant') {
      if (!COOLANT.includes(d[k])) errs.push('Coolant must be flood, mist or off.');
      continue;
    }
    if (!Number.isFinite(d[k])) errs.push(`${LABELS[k][0]} must be a number.`);
  }
  if (errs.length) return errs;
  const t = toolById(toolId);
  if (!t) return ['Pick a tool.'];
  if (kind === 'drill' && t.type !== 'drill') errs.push('A drill operation needs a drill.');
  if (kind !== 'drill' && t.type === 'drill') errs.push('A milling operation needs an endmill.');
  if ('feedXY' in d && !(d.feedXY > 0)) errs.push('Feed XY must be above zero.');
  if (!(d.feedZ > 0)) errs.push('Feed Z must be above zero.');
  if (!(d.spindleRpm > 0)) errs.push('Spindle speed must be above zero.');
  if (!(d.heightFeed > 0)) errs.push('Feed to height must be above zero.');
  if (!(d.retract >= STOCK_TOP)) errs.push(`Retract must be at or above the stock top (${STOCK_TOP} mm).`);
  if (!(d.clearance >= d.retract)) errs.push('Clearance must be at or above retract.');
  if (kind === 'drill') {
    if (!(d.zBottom < STOCK_TOP)) errs.push('Z bottom must be below the stock top.');
    if (!(d.peck >= 0)) errs.push('Peck must be zero or more.');
    if (!(d.dwell >= 0)) errs.push('Dwell must be zero or more.');
  } else {
    if (!(d.depthBottom < d.depthTop)) errs.push('Depth bottom must be below depth top.');
    if (!(d.stepdown > 0)) errs.push('Stepdown must be above zero.');
    if (!(d.stockToLeave >= 0)) errs.push('Stock to leave must be zero or more.');
    if (kind === 'pocket' && !(d.stepover > 0 && d.stepover <= t.diameter)) {
      errs.push(`Stepover must be above zero and at most the tool diameter (${t.diameter} mm).`);
    }
  }
  return errs;
}

export function openCard(opId) {
  if (locked.value || store.dialog) return;
  const op = opById(opId);
  if (!op) return;
  store.selectedId = opId;
  store.card = { opId, toolId: op.toolId, draft: clone(op.params), tab: 'Speeds', errors: [] };
}
export function cancelCard() { store.card = null; }
export function okCard() {
  const c = store.card;
  if (!c) return;
  const op = opById(c.opId);
  const errs = validate(op.kind, c.draft, c.toolId);
  if (errs.length) { c.errors = errs; return; }
  const changed = c.toolId !== op.toolId || JSON.stringify(op.params) !== JSON.stringify(c.draft);
  const { opId, toolId, draft } = c;
  store.card = null;   // the card is closed before the commit, so the commit is allowed
  if (changed) {
    editList('ops', `Edit ${opId}`, (arr) => {
      const o = arr.find((x) => x.id === opId);
      o.toolId = toolId;
      o.params = clone(draft);
    });
  }
}

export function setDefaultForKind(kind, draft) {
  const next = { ...(store.userDefaults[kind] || {}) };
  for (const k of allKeys(kind)) next[k] = draft[k];
  store.userDefaults[kind] = next;
  store.toast = `Saved as the default for ${kind}. Takes effect at once.`;
}
export function restoreFactory(kind) {
  if (!store.userDefaults[kind]) { store.toast = `${kind}: already at factory defaults.`; return; }
  delete store.userDefaults[kind];
  store.toast = `${kind}: factory defaults restored. Operations are not changed.`;
}

// ---- tool library and machine profiles (TLM, MPM) -----------------------------
export function validateTool(t) {
  const errs = [];
  if (!t.name.trim()) errs.push('Name is required.');
  if (!Number.isInteger(t.number) || t.number < 1 || t.number > 99) errs.push('T number must be a whole number from 1 to 99.');
  if (store.tools.some((x) => x.id !== t.id && x.number === t.number)) errs.push(`T${t.number} is already used by another tool.`);
  if (!(t.diameter > 0)) errs.push('Diameter must be above zero.');
  if (t.type === 'flat_endmill' && !(t.cornerRadius >= 0 && t.cornerRadius <= t.diameter / 2)) errs.push('Corner radius must be from 0 to half the diameter.');
  if (!(t.fluteLength > 0 && t.fluteLength <= t.overallLength)) errs.push('Flute length must be above zero and no longer than the overall length.');
  if (!(t.shankDiameter >= t.diameter)) errs.push('Shank diameter must be at least the cutter diameter.');
  if (!(t.holder.gaugeLength > 0)) errs.push('Gauge length must be above zero.');
  return errs;
}
export function saveTool(t) {
  const errs = validateTool(t);
  if (errs.length) return errs;
  editLibrary('tools', `Edit ${t.name}`, (arr) => {
    const i = arr.findIndex((x) => x.id === t.id);
    if (i >= 0) arr[i] = clone(t);
    else arr.push(clone(t));
  });
  return [];
}
export function addTool() {
  const id = 't' + (Math.max(0, ...store.tools.map((t) => Number(t.id.slice(1)))) + 1);
  const number = Math.max(0, ...store.tools.map((t) => t.number)) + 1;
  const t = { id, number, name: 'New tool', type: 'flat_endmill', diameter: 6, cornerRadius: 0, fluteLength: 18, overallLength: 50, shankDiameter: 6, holder: { gaugeLength: 30, segments: [] }, speeds: 'TBD' };
  editLibrary('tools', `Add ${t.name}`, (arr) => arr.push(t));
  return id;
}
export function duplicateTool(id) {
  const src = toolById(id);
  if (!src) return null;
  const nid = 't' + (Math.max(0, ...store.tools.map((t) => Number(t.id.slice(1)))) + 1);
  const number = Math.max(0, ...store.tools.map((t) => t.number)) + 1;
  const copy = { ...clone(src), id: nid, number, name: `Copy of ${src.name}` };
  editLibrary('tools', `Duplicate ${src.name}`, (arr) => arr.push(copy));
  return nid;
}
export function deleteTool(id) {
  const used = store.ops.filter((o) => o.toolId === id);
  if (used.length) return `In use by ${used.map((o) => o.id).join(', ')}. Change those operations first.`;
  editLibrary('tools', `Delete ${toolById(id)?.name}`, (arr) => {
    const i = arr.findIndex((t) => t.id === id);
    if (i >= 0) arr.splice(i, 1);
  });
  return '';
}
export function saveMachine(m) {
  if (!m.name.trim()) return ['Name is required.'];
  editLibrary('machines', `Edit ${m.name}`, (arr) => {
    const i = arr.findIndex((x) => x.id === m.id);
    if (i >= 0) arr[i] = clone(m);
  });
  return [];
}

// ---- post (mock) ---------------------------------------------------------------
export function postProgram() {
  if (store.dirty.length) store.dirty = [];
  store.toast = `Posted ${store.ops.length} operations to centroid.rhai (mock; no file written).`;
}

// ---- view requests (ribbon and cube -> viewport) -------------------------------
export const viewReq = reactive({ name: 'iso', n: 0 });
export function requestView(name) {
  viewReq.name = name;
  viewReq.n++;
}

// ---- machine profile duplicate and delete ----------------------------------------
export function duplicateMachine(id) {
  const src = store.machines.find((m) => m.id === id);
  if (!src) return null;
  const nid = `${src.id}-copy-${Date.now().toString(36)}`;
  editLibrary('machines', `Duplicate ${src.name}`, (arr) => arr.push({ ...clone(src), id: nid, name: `${src.name} (copy)` }));
  return nid;
}
export function deleteMachine(id) {
  if (store.machines.length <= 1) return 'At least one machine profile must remain.';
  editLibrary('machines', 'Delete machine profile', (arr) => {
    const i = arr.findIndex((m) => m.id === id);
    if (i >= 0) arr.splice(i, 1);
  });
  return '';
}
