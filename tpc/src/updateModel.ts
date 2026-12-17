// Update model (spec 4.6, D-56). The report for a new STEP file is shown first, and nothing changes
// until Apply. Apply saves the project when it has a file, so it is refused while the project has
// unsaved edits. The backend refuses the same cases; the checks here give the user the reason.
import { reactive } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { notify, refreshSession, session, type SessionSummary } from "./session";
import { useBrowserStore } from "./browser";

// One operation's result in the report (spec 4.6). Flags are warnings on a valid operation.
export interface OperationCheck {
  opId: string;
  valid: boolean;
  failedChecks: string[];
  flags: string[];
}

// The report, with the SHA-256 of the STEP bytes it checked (D-56 rule 2).
export interface UpdatePreview {
  sha256: string;
  frameShift: number;
  operations: OperationCheck[];
}

export const updateModel = reactive<{ path: string | null; preview: UpdatePreview | null; busy: boolean }>({
  path: null,
  preview: null,
  busy: false,
});

// Why an update cannot start or apply now, or null when it can.
function refusal(): string | null {
  if (!session.summary) return "No project is open";
  if (!session.summary.hasModel) return "Import a STEP file first: the project has no model to update.";
  if (useBrowserStore().editingId) return "Finish the operation card first (OK or Cancel).";
  if (session.summary.path && session.summary.dirty) {
    return "Save or discard the unsaved edits before updating the model.";
  }
  return null;
}

// Update model: pick the STEP file, then show its report. Nothing is changed here.
export async function startUpdateModel(): Promise<void> {
  const why = refusal();
  if (why) {
    notify(why);
    return;
  }
  let path: string | null;
  try {
    path = await open({ multiple: false, directory: false, filters: [{ name: "STEP file", extensions: ["step", "stp"] }] });
  } catch (err) {
    notify(String(err));
    return;
  }
  if (!path) return;
  try {
    updateModel.preview = await invoke<UpdatePreview>("preview_update", { path });
    updateModel.path = path;
  } catch (err) {
    notify(String(err));
  }
}

// Apply the previewed update. The backend refuses a file that changed since the preview.
export async function applyUpdateModel(): Promise<void> {
  const preview = updateModel.preview;
  const path = updateModel.path;
  if (!preview || !path) return;
  const why = refusal();
  if (why) {
    notify(why);
    return;
  }
  updateModel.busy = true;
  try {
    session.summary = await invoke<SessionSummary>("update_model", { path, expectedSha256: preview.sha256 });
    cancelUpdateModel();
    notify("Model updated");
  } catch (err) {
    notify(String(err));
    // The apply can fail after the model changed, so the summary is read again.
    await refreshSession();
  } finally {
    updateModel.busy = false;
  }
}

export function cancelUpdateModel(): void {
  updateModel.preview = null;
  updateModel.path = null;
}
