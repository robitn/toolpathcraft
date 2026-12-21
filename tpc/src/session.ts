// The frontend's view of the open project. Every value here comes from tpc-core through
// the Tauri commands (src-tauri/src/project_commands.rs). Nothing is kept in the UI
// beyond the last summary the backend returned.
import { reactive } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useBrowserStore } from "./browser";

export interface ToolStatus {
  number: number;
  name: string;
  kind: "flat_endmill" | "ball_endmill" | "drill";
  diameter: number;
  // The tool's shape in mm, for the viewport's cutter (spec 8.9).
  fluteLength: number;
  shankDiameter: number;
  overallLength: number;
}

export interface OperationStatus {
  id: string;
  name: string;
  setupId: string;
  strategy: string;
  tool: ToolStatus | null;
  // The preset chosen on the card (spec 4.3): a preset id, "" for the Default preset, or null for none chosen.
  presetId: string | null;
  valid: boolean;
  failedChecks: string[];
}

// How a stock box is set (D-80). A relative box is the model's box plus the offsets, and follows
// the model. A fixed box keeps its stored min and max.
export type StockMode = "fixed" | "relative";

// Where a fixed box sits on the model, per axis (D-80): from the model's min, its centre, or its max.
export type StockAnchor = "min" | "center" | "max";

// One setup (D-66). The origin and the stock box are in the model frame, in mm.
export interface SetupStatus {
  id: string;
  name: string;
  wcsSlot: string;
  origin: [number, number, number];
  stockMin: [number, number, number];
  stockMax: [number, number, number];
  stockMode: StockMode;
  sideOffset: number;
  topOffset: number;
  bottomOffset: number;
  roundUp: number;
  // The stock's width, depth and height, and where it sits on the model (D-80).
  stockSize: [number, number, number];
  stockAnchor: [StockAnchor, StockAnchor, StockAnchor];
  stockOffset: [number, number, number];
}

// The Setup card's values, as the backend takes them (edit_setup). The stock's min and max are
// worked out from the model in the core, so the card does not send them.
export interface SetupEdit {
  id: string;
  name: string;
  wcsSlot: string;
  origin: [number, number, number];
  stockMode: StockMode;
  sideOffset: number;
  topOffset: number;
  bottomOffset: number;
  roundUp: number;
  stockSize: [number, number, number];
  stockAnchor: [StockAnchor, StockAnchor, StockAnchor];
  stockOffset: [number, number, number];
}

export interface SessionSummary {
  machineProfile: string;
  setups: SetupStatus[];
  path: string | null;
  dirty: boolean;
  undoLabel: string | null;
  redoLabel: string | null;
  warnings: string[];
  operations: OperationStatus[];
  // Whether the project has a model. A project with none is not saved until a STEP is imported (D-68).
  hasModel: boolean;
}

// One declared field of an operation, as the operation card shows it (spec 8.4). Values and
// defaults come from the backend; `visibleIf` is evaluated by the card as values are staged.
export interface VisibleIf {
  key: string;
  equal: boolean;
  value: string;
}

// The cutter the linked speed and feed values use (spec 8.4).
export interface CutterStatus {
  diameter: number;
  flutes: number;
  drill: boolean;
}

// A tool the card can offer. `inProject` is false for a library tool the project does not hold
// yet; choosing it copies it into the project (spec 4.5).
export interface ToolChoice {
  id: string;
  number: number;
  name: string;
  kind: "flat_endmill" | "ball_endmill" | "drill";
  diameter: number;
  // The tool's shape in mm, for the viewport's cutter (spec 8.9).
  fluteLength: number;
  shankDiameter: number;
  overallLength: number;
  flutes: number;
  inProject: boolean;
  // The cutting data the card's preset choice applies (spec 8.4, D-62), built-in first.
  presets: PresetChoice[];
}

// One preset the card can apply to its operation (spec 4.4, D-62).
export interface PresetChoice {
  // The preset's id; "" is the built-in Default preset (spec 4.3, D-62).
  id: string;
  name: string;
  material: string;
  surfaceSpeed: number;
  chipLoad: number;
}

// A floor face picked for a contour or pocket (D-81): the outline and islands as model-frame
// vertices [x, y, bulge] (spec 4.5), and the floor's Z.
export interface FloorPick {
  outline: [number, number, number][];
  islands: [number, number, number][][];
  bottom: number;
  islandTops: number[];
  outlineOpen: boolean;
}

// One model edge for the viewport and for picking (D-63, D-88). `pickable` is true for a horizontal
// line or circular arc. Only those make a loop.
export interface EdgeView {
  id: number;
  points: [number, number, number][];
  pickable: boolean;
  circle: { centre: [number, number, number]; radius: number } | null;
}

// A closed loop picked on the model (D-88): its edges, its vertices as [x, y, bulge], and its Z.
export interface LoopPick {
  members: number[];
  vertices: [number, number, number][];
  z: number;
}

// A hole face picked for a drill (D-81): its centre, radius, and bottom Z.
export interface HolePick {
  x: number;
  y: number;
  radius: number;
  bottom: number;
}

// The picked geometry of an operation: loops for a milling strategy, points for a drill (spec 4.5).
// `bottom` is the Z of the picked floor or hole bottom (D-81), null until picked.
export interface Geometry {
  outline: { vertices: [number, number, number][] } | null;
  islands: { vertices: [number, number, number][] }[];
  // A bore's points carry the hole's radius (D-97); a drill point has none.
  points: { x: number; y: number; radius?: number }[];
  bottom?: number | null;
  // How a contour was picked (D-88): an edge loop (outside profile) or a floor face (clear inside).
  // Absent plans as an edge loop.
  pick?: "edge" | "floor" | null;
  // The top Z of each island, parallel to `islands` (D-88).
  islandTops?: number[];
  // No raised wall stands on the outline, so the floor clear runs to the stock edge (D-88).
  outlineOpen?: boolean;
}

// The fields of one operation, the cutter they are linked to, the tools it may use, and its
// stored picked geometry.
export interface OperationFields {
  fields: FieldStatus[];
  cutter: CutterStatus;
  tools: ToolChoice[];
  toolId: string;
  geometry: Geometry;
}

// The UI state kept between sessions (spec 8.5).
export interface UiState {
  card: { x: number; y: number } | null;
  operationsView: "sequence" | "by-tool" | null;
}

export interface FieldStatus {
  key: string;
  group: string;
  ty: "length" | "feed" | "speed" | "integer" | "number" | "enum" | "boolean" | "text";
  unit: string;
  help: string;
  value: unknown;
  // The built-in value, after any machine profile or project default.
  default: unknown;
  // The user default from the user library (library.db), or null when there is none.
  user: unknown;
  allowed: string[];
  min: number | null;
  minExclusive: boolean;
  max: number | null;
  maxExclusive: boolean;
  visibleIf: VisibleIf | null;
}

// One change in an operation edit. A null value resets the field to its resolved default.
export interface ParamChange {
  key: string;
  value: unknown | null;
}

// One operation edit from the card. Every part is optional; they commit as one undo step.
export interface OperationEdit {
  changes: ParamChange[];
  toolId?: string;
  geometry?: Geometry;
  // The preset chosen on the card: its id, or "" for the Default preset. Absent leaves it as it is.
  presetId?: string;
}

// The linked values a preset gives on a tool (spec 8.4, D-62), as the card stages them.
export interface PresetValues {
  spindleRpm: number;
  feedXY: number;
  feedZ: number;
}

export const session = reactive<{ summary: SessionSummary | null; toast: string }>({
  summary: null,
  toast: "",
});

// How long a toast stays up before it clears itself, in ms. Clicking the toast dismisses it at once.
export const TOAST_MS = 6000;

let toastTimer: ReturnType<typeof setTimeout> | undefined;

export function notify(message: string) {
  clearTimeout(toastTimer);
  session.toast = message;
  toastTimer = setTimeout(() => {
    session.toast = "";
  }, TOAST_MS);
}

export function dismissToast() {
  clearTimeout(toastTimer);
  session.toast = "";
}

// While the operation card is open, project commands are locked (spec 8.4, D-43). Returns true
// when the command must not run, and says why.
function locked(): boolean {
  const browser = useBrowserStore();
  if (browser.editingId === null) return false;
  notify(`Finish the operation card for ${browser.editingId} first (OK or Cancel).`);
  return true;
}

// Runs a command that returns the session state and stores the result. A refusal is
// shown as a toast and leaves the last good state in place.
async function run(command: string, args?: Record<string, unknown>): Promise<void> {
  try {
    session.summary = await invoke<SessionSummary | null>(command, args);
  } catch (err) {
    notify(String(err));
  }
}

// Native file dialog, then the backend command. Native dialogs are the frontend's job
// (project_commands.rs); the backend only receives the chosen path.
async function pickAndRun(command: string, name: string, extensions: string[]): Promise<void> {
  if (locked()) return;
  let path: string | null;
  try {
    path = await open({ multiple: false, directory: false, filters: [{ name, extensions }] });
  } catch (err) {
    notify(String(err));
    return;
  }
  if (path) await run(command, { path });
}

export const refreshSession = () => run("session_state");
export const undo = () => (locked() ? Promise.resolve() : run("undo"));
export const redo = () => (locked() ? Promise.resolve() : run("redo"));
// Open (Open..., Ctrl/Cmd+O). A project with unsaved edits asks first (D-73), so the file dialog
// never opens on top of work that would be lost. The file is chosen before any discard.
export async function openProject(): Promise<void> {
  if (locked()) return;
  if (session.summary?.dirty) {
    closePrompt.next = "open";
    closePrompt.open = true;
    return;
  }
  const path = await pickProjectFile();
  if (path) await run("open_project", { path });
}

async function pickProjectFile(): Promise<string | null> {
  try {
    return await open({ multiple: false, directory: false, filters: [{ name: "ToolpathCraft project", extensions: ["tpc"] }] });
  } catch (err) {
    notify(String(err));
    return null;
  }
}
export const importStep = () => pickAndRun("import_step", "STEP file", ["step", "stp"]);

// Save writes to the project's file. A project with no file yet (an import) goes through Save As.
export async function saveProject(): Promise<void> {
  if (!session.summary) return;
  // A project with no model is not saved (D-68). Refuse before the file dialog opens.
  if (!session.summary.hasModel) {
    notify("Import a STEP file before saving: the project has no model yet.");
    return;
  }
  // A saved project with no unsaved edits has nothing to write.
  if (session.summary.path && !session.summary.dirty) return;
  if (session.summary.path) {
    await run("save_project");
    return;
  }
  await saveProjectAs();
}

export async function saveProjectAs(): Promise<void> {
  if (session.summary && !session.summary.hasModel) {
    notify("Import a STEP file before saving: the project has no model yet.");
    return;
  }
  let path: string | null;
  try {
    path = await save({
      defaultPath: "Untitled.tpc",
      filters: [{ name: "ToolpathCraft project", extensions: ["tpc"] }],
    });
  } catch (err) {
    notify(String(err));
    return;
  }
  if (!path) return;
  const withExt = path.toLowerCase().endsWith(".tpc") ? path : `${path}.tpc`;
  await run("save_project_as", { path: withExt });
}

// Post (spec 4.6, D-59): the checks run in the backend first, then the program is written to a
// file the user chooses. A refusal names the failed checks and writes nothing. The checks can
// refresh stored results before a refusal, so the summary is read again.
// The clearance check before Post (D-78): the program's clearance and the operations that differ
// from it. The dialog lists them; Proceed posts at the program clearance.
export interface ClearanceWarning {
  opId: string;
  name: string;
  clearance: number;
  setupStandard: number;
}
export interface ClearanceCheck {
  programClearance: number;
  warnings: ClearanceWarning[];
}

export const clearancePrompt = reactive<{ open: boolean; busy: boolean; check: ClearanceCheck | null }>({
  open: false,
  busy: false,
  check: null,
});

export async function postProgram(): Promise<void> {
  if (!session.summary || locked()) return;
  let check: ClearanceCheck;
  try {
    check = await invoke<ClearanceCheck>("clearance_check");
  } catch (err) {
    notify(String(err));
    return;
  }
  if (check.warnings.length) {
    clearancePrompt.check = check;
    clearancePrompt.open = true;
    return;
  }
  await postAndSave(false);
}

// Proceed on the clearance warning: post at the program clearance. The project is not changed.
export async function proceedPost(): Promise<void> {
  clearancePrompt.busy = true;
  try {
    await postAndSave(true);
  } finally {
    clearancePrompt.busy = false;
    clearancePrompt.open = false;
    clearancePrompt.check = null;
  }
}

export function cancelPost(): void {
  if (clearancePrompt.busy) return;
  clearancePrompt.open = false;
  clearancePrompt.check = null;
}

// Post, then save the program to a path the user picks. `proceed` plans at the program clearance.
async function postAndSave(proceed: boolean): Promise<void> {
  let program: string;
  try {
    const [text, summary] = await invoke<[string, SessionSummary]>("post_project", { proceed });
    program = text;
    session.summary = summary;
  } catch (err) {
    notify(String(err));
    await refreshSession();
    return;
  }
  const name = (session.summary.path ?? "Untitled.tpc").split(/[\\/]/).pop() ?? "Untitled.tpc";
  let path: string | null;
  try {
    path = await save({
      defaultPath: `${name.replace(/\.tpc$/i, "")}.nc`,
      filters: [{ name: "G-code", extensions: ["nc"] }],
    });
  } catch (err) {
    notify(String(err));
    return;
  }
  if (!path) return;
  const withExt = path.toLowerCase().endsWith(".nc") ? path : `${path}.nc`;
  try {
    await invoke("write_program", { path: withExt, text: program });
    notify(`Posted ${withExt}`);
  } catch (err) {
    notify(String(err));
  }
}

// Close the open project. The backend refuses unsaved edits unless `discard` is set. Closing
// returns no state, so the summary is cleared here.
export async function closeProject(discard: boolean): Promise<void> {
  if (locked()) return;
  try {
    // Close returns the empty project the app goes back to (D-68), not nothing.
    session.summary = await invoke<SessionSummary>("close_project", { discard });
  } catch (err) {
    notify(String(err));
  }
}

// Close and Open with unsaved edits (D-73). A clean project goes ahead at once. A project with
// unsaved edits asks first: Save, Don't Save, or Cancel. The dialog is CloseDialog.vue. `next` says
// what follows the answer.
// next: what the prompt goes on to. "quit" is the window close or Cmd+Q (D-79).
export const closePrompt = reactive<{ open: boolean; busy: boolean; next: "close" | "open" | "quit" }>({
  open: false,
  busy: false,
  next: "close",
});

export async function requestClose(): Promise<void> {
  if (!session.summary || locked()) return;
  if (!session.summary.dirty) {
    await closeProject(false);
    return;
  }
  closePrompt.next = "close";
  closePrompt.open = true;
}

// Save, then go on. The save is the same as Save (a project with no file goes through Save As).
// A cancelled Save As or a failed save leaves the project open and the prompt showing.
export async function saveAndContinue(): Promise<void> {
  closePrompt.busy = true;
  try {
    await saveProject();
    if (!session.summary || session.summary.dirty) return;
    closePrompt.open = false;
    if (closePrompt.next === "quit") {
      await invoke("quit_app");
    } else if (closePrompt.next === "close") {
      await closeProject(false);
    } else {
      const path = await pickProjectFile();
      if (path) await run("open_project", { path });
    }
  } finally {
    closePrompt.busy = false;
  }
}

// Don't Save: the edits are dropped only once the next step is known to go ahead. For Open, the
// file is chosen first, so Cancel in the file dialog keeps the project and its edits.
export async function discardAndContinue(): Promise<void> {
  closePrompt.busy = true;
  try {
    if (closePrompt.next === "quit") {
      closePrompt.open = false;
      await invoke("quit_app");
      return;
    }
    if (closePrompt.next === "close") {
      closePrompt.open = false;
      await closeProject(true);
      return;
    }
    const path = await pickProjectFile();
    closePrompt.open = false;
    if (!path) return;
    await closeProject(true);
    await run("open_project", { path });
  } finally {
    closePrompt.busy = false;
  }
}

// The window close or Cmd+Q with unsaved edits: the backend holds the exit and asks here (D-79).
export function listenForQuitRequests(): Promise<() => void> {
  return listen("quit-requested", () => {
    if (closePrompt.open) return;
    closePrompt.next = "quit";
    closePrompt.open = true;
  });
}

export function cancelPrompt(): void {
  closePrompt.open = false;
}

// The fields of one operation, resolved for its setup and tool. Nothing is written.
export function operationFields(opId: string): Promise<OperationFields> {
  return invoke<OperationFields>("operation_fields", { opId });
}

// Commits the staged edits of one operation as one undo step (spec 8.4, D-39). Returns the
// refusal, which names the field, or null when the edit was applied.
// The linked values of a preset on a tool, from the backend's rule (the same as the stored values and
// the resets). `presetId` of "" is the built-in Default preset.
export const presetValues = (toolId: string, presetId: string) =>
  invoke<PresetValues>("preset_values", { toolId, presetId });

// Chooses the project's machine: the library profile is copied into the project (spec 7.2, D-65). One undo
// step. Returns the refusal, or null.
export async function setMachine(profileId: string): Promise<string | null> {
  try {
    session.summary = await invoke<SessionSummary>("set_machine", { profileId });
    return null;
  } catch (err) {
    return String(err);
  }
}

// Adds a setup (ribbon Setup, D-66). Returns the new setup's id, or null when it was refused.
export async function addSetup(): Promise<string | null> {
  if (locked()) return null;
  try {
    const [id, summary] = await invoke<[string, SessionSummary]>("add_setup");
    session.summary = summary;
    return id;
  } catch (err) {
    notify(String(err));
    return null;
  }
}

// Deletes a setup and every operation in it (D-67). One undo step. The last setup is refused.
// Returns the refusal, or null.
export async function deleteSetup(id: string): Promise<string | null> {
  if (locked()) return "Finish the operation card first (OK or Cancel).";
  try {
    session.summary = await invoke<SessionSummary>("delete_setup", { id });
    return null;
  } catch (err) {
    return String(err);
  }
}

// Deletes one operation from its browser row (spec 8.2). One undo step; Undo restores it at its
// position. Returns the refusal, or null.
export async function deleteOperation(id: string): Promise<string | null> {
  if (locked()) return "Finish the operation card first (OK or Cancel).";
  try {
    session.summary = await invoke<SessionSummary>("delete_operation", { id });
    return null;
  } catch (err) {
    return String(err);
  }
}

// Moves an operation to index `to` of program order (spec 8.2). One undo step. Returns the refusal, or null.
export async function moveOperation(id: string, to: number): Promise<string | null> {
  if (locked()) return "Finish the operation card first (OK or Cancel).";
  try {
    session.summary = await invoke<SessionSummary>("move_operation", { id, to });
    return null;
  } catch (err) {
    return String(err);
  }
}

// Applies a Setup card (D-66). One undo step. Returns the refusal, or null.
export async function editSetup(edit: SetupEdit): Promise<string | null> {
  if (locked()) return "Finish the operation card first (OK or Cancel).";
  try {
    session.summary = await invoke<SessionSummary>("edit_setup", { edit });
    return null;
  } catch (err) {
    return String(err);
  }
}

// Refresh the project's tool copies from the tool library (spec 4.5, D-22). Returns the refusal, or null.
export async function refreshTools(): Promise<string | null> {
  if (locked()) return "Finish the operation card first (OK or Cancel).";
  try {
    session.summary = await invoke<SessionSummary>("refresh_tools");
    return null;
  } catch (err) {
    return String(err);
  }
}

export async function editOperation(opId: string, edit: OperationEdit): Promise<string | null> {
  try {
    session.summary = await invoke<SessionSummary>("edit_operation", { opId, edit });
    return null;
  } catch (err) {
    return String(err);
  }
}

// Adds an operation of one strategy at the end of the program, in the setup given (the active one,
// D-66; the first when none is given) (spec 8.2). Returns the new id, or null when the add was refused
// (the reason is shown as a toast).
export async function addOperation(strategyId: string, setupId?: string): Promise<string | null> {
  if (locked()) return null;
  try {
    const [id, summary] = await invoke<[string, SessionSummary]>("add_operation", {
      strategyId,
      setupId: setupId ?? null,
    });
    session.summary = summary;
    return id;
  } catch (err) {
    notify(String(err));
    return null;
  }
}

// Cancel on the card of an operation the ribbon has just added removes that add (spec 8.4). The
// card holds the tree and Undo until it closes, so the add is the newest undo step. Undo runs only
// when that step is the add and the operation is still there. Otherwise nothing changes. The undo
// is a plain step, so Redo can bring the operation back, as it can any add.
export async function discardNewOperation(id: string): Promise<void> {
  const s = session.summary;
  if (!s || s.undoLabel !== "Insert operation" || !s.operations.some((o) => o.id === id)) return;
  await run("undo");
  const browser = useBrowserStore();
  if (browser.selectedId === id) browser.selectedId = null;
}

// The model's bounding box, in model mm.
export const modelBounds = () => invoke<{ min: [number, number, number]; max: [number, number, number] }>("get_model_bounds");

// The toolpath of one operation as the packed binary (decode with toolpathCodec.ts). It is
// derived from the project; it rejects with the reason when the operation has no toolpath.
export const operationToolpath = (opId: string) => invoke<ArrayBuffer>("get_operation_toolpath", { opId });

// The floor face picked for a contour or pocket, and the hole face picked for a drill (D-81). The
// reason is thrown when the face cannot be picked. The face number is the viewport's.
export const pickFloor = (face: number) => invoke<FloorPick>("pick_floor", { face });
// The Z of a horizontal flat face, for a facing's finished face (D-94).
export const pickTopFace = (face: number) => invoke<number>("pick_top_face", { face });
export const pickHole = (face: number) => invoke<HolePick>("pick_hole", { face });

// The model's edges for the viewport and for picking (D-63, D-88). Nothing is changed.
export const modelEdges = () => invoke<EdgeView[]>("get_model_edges");

// The closed loop through a picked edge (D-88). The reason is thrown when the edge does not close.
export const pickLoop = (edgeId: number) => invoke<LoopPick>("pick_loop", { edgeId });

// "Set as default" and "Restore factory default" for one field (spec 8.4, D-31). Neither is an
// undoable project edit.
export const restoreUserDefault = (strategyId: string, key: string) =>
  invoke<void>("restore_user_default", { strategyId, key });
// Several fields of one strategy in one write (spec 9.1). A null value removes that field's default.
export const setUserDefaults = (strategyId: string, entries: [string, unknown][]) =>
  invoke<void>("set_user_defaults", { strategyId, entries });

// UI state between sessions (spec 8.5): the card position and the operations view.
export const uiState = () => invoke<UiState>("ui_state");
export const setCardPosition = (x: number, y: number) => invoke<void>("set_card_position", { x, y });
export const setOperationsView = (view: "sequence" | "by-tool") => invoke<void>("set_operations_view", { view });
