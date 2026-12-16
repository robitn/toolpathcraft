// The frontend's view of the open project. Every value here comes from tpc-core through
// the Tauri commands (src-tauri/src/project_commands.rs). Nothing is kept in the UI
// beyond the last summary the backend returned.
import { reactive } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { browser } from "./browser";

export interface ToolStatus {
  number: number;
  name: string;
  kind: "flat_endmill" | "ball_endmill" | "drill";
  diameter: number;
}

export interface OperationStatus {
  id: string;
  name: string;
  setupId: string;
  strategy: string;
  tool: ToolStatus | null;
  valid: boolean;
  failedChecks: string[];
}

export interface SetupStatus {
  id: string;
  name: string;
  wcsSlot: string;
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

// The fields of one operation and the cutter they are linked to.
export interface OperationFields {
  fields: FieldStatus[];
  cutter: CutterStatus;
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

export const session = reactive<{ summary: SessionSummary | null; toast: string }>({
  summary: null,
  toast: "",
});

let toastTimer: ReturnType<typeof setTimeout> | undefined;

export function notify(message: string) {
  clearTimeout(toastTimer);
  session.toast = message;
  toastTimer = setTimeout(() => {
    session.toast = "";
  }, 4000);
}

export function dismissToast() {
  clearTimeout(toastTimer);
  session.toast = "";
}

// While the operation card is open, project commands are locked (spec 8.4, D-43). Returns true
// when the command must not run, and says why.
function locked(): boolean {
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
export const openProject = () => pickAndRun("open_project", "ToolpathCraft project", ["tpc"]);
export const importStep = () => pickAndRun("import_step", "STEP file", ["step", "stp"]);

// Save writes to the project's file. A project with no file yet (an import) goes through Save As.
export async function saveProject(): Promise<void> {
  if (!session.summary) return;
  // A saved project with no unsaved edits has nothing to write.
  if (session.summary.path && !session.summary.dirty) return;
  if (session.summary.path) {
    await run("save_project");
    return;
  }
  await saveProjectAs();
}

export async function saveProjectAs(): Promise<void> {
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

// Close the open project. The backend refuses unsaved edits unless `discard` is set. Closing
// returns no state, so the summary is cleared here.
export async function closeProject(discard: boolean): Promise<void> {
  if (locked()) return;
  try {
    await invoke("close_project", { discard });
    session.summary = null;
  } catch (err) {
    notify(String(err));
  }
}

// The fields of one operation, resolved for its setup and tool. Nothing is written.
export function operationFields(opId: string): Promise<OperationFields> {
  return invoke<OperationFields>("operation_fields", { opId });
}

// Commits the staged edits of one operation as one undo step (spec 8.4, D-39). Returns the
// refusal, which names the field, or null when the edit was applied.
export async function editParameters(opId: string, changes: ParamChange[]): Promise<string | null> {
  try {
    session.summary = await invoke<SessionSummary>("edit_parameters", { opId, changes });
    return null;
  } catch (err) {
    return String(err);
  }
}
