<script setup lang="ts">
import { computed, ref } from "vue";
import { session, undo, redo, openProject, importStep, saveProject, saveProjectAs, closeProject } from "../session";
import { useBrowserStore } from "../browser";
import { startUpdateModel } from "../updateModel";

const browser = useBrowserStore();

// Document tab and Undo/Redo. The model status follows Section 8.9: "Model current", or the
// number of invalid operations after a model update (Section 4.6).
const summary = computed(() => session.summary);

const docName = computed(() => {
  if (!summary.value) return "No project open";
  const path = summary.value.path;
  if (!path) return summary.value.hasModel ? "Untitled" : "New project";
  return path.split(/[\\/]/).pop() ?? path;
});

const invalidCount = computed(() => summary.value?.operations.filter((op) => !op.valid).length ?? 0);

// Close with unsaved edits takes two clicks: the first arms it, the second discards the edits.
const closeArmed = ref(false);
let armTimer: ReturnType<typeof setTimeout> | undefined;

function onClose() {
  if (!summary.value) return;
  if (!summary.value.dirty) {
    void closeProject(false);
    return;
  }
  if (!closeArmed.value) {
    closeArmed.value = true;
    clearTimeout(armTimer);
    armTimer = setTimeout(() => (closeArmed.value = false), 4000);
    return;
  }
  closeArmed.value = false;
  clearTimeout(armTimer);
  void closeProject(true);
}

const modelStatus = computed(() => {
  if (!summary.value) return "";
  if (invalidCount.value === 0) return "Model current";
  return `${invalidCount.value} invalid ${invalidCount.value === 1 ? "operation" : "operations"}`;
});
</script>

<template>
  <header class="titlebar">
    <div class="doc-tab" :class="{ dirty: summary?.dirty }">
      <span class="doc-name">{{ docName }}{{ summary?.dirty ? " •" : "" }}</span>
      <span class="doc-status" :class="{ warn: invalidCount > 0 }">{{ modelStatus }}</span>
    </div>
    <div class="edit-btns">
      <button title="Open a .tpc project (Ctrl/Cmd+O)" @click="openProject">Open…</button>
      <button title="Import a STEP file as a new project" @click="importStep">Import STEP…</button>
      <button
        :disabled="!summary || !summary.hasModel || !!browser.editingId"
        :title="!summary ? 'No project open' : !summary.hasModel ? 'Import a STEP file first: the project has no model to update' : browser.editingId ? 'Update model waits for the operation card' : 'Check a new STEP file against the project, then update the model'"
        @click="startUpdateModel"
      >Update model…</button>
      <button
        :disabled="!summary || (!!summary.path && !summary.dirty)"
        :title="!summary ? 'No project open' : !summary.hasModel ? 'Nothing to save yet: import a STEP file first' : summary.path ? (summary.dirty ? 'Save the project to its file (Ctrl/Cmd+S)' : 'Nothing to save: no unsaved edits') : 'Save as: the project has no file yet (Ctrl/Cmd+S)'"
        @click="saveProject"
      >Save</button>
      <button
        :disabled="!summary"
        title="Save the project to a new file (Ctrl/Cmd+Shift+S)"
        @click="saveProjectAs"
      >Save As…</button>
      <button
        :disabled="!summary"
        :title="summary?.dirty ? (closeArmed ? 'Click again to discard the unsaved edits and close' : 'The project has unsaved edits. Click, then click again to discard them and close.') : 'Close the project'"
        @click="onClose"
      >{{ closeArmed ? "Discard & close" : "Close" }}</button>
    </div>
    <div class="edit-btns">
      <button
        :disabled="!summary?.undoLabel || !!browser.editingId"
        :title="browser.editingId ? 'Undo waits for the operation card' : summary?.undoLabel ? `Undo ${summary.undoLabel}` : 'Nothing to undo'"
        @click="undo"
      >↶ Undo</button>
      <button
        :disabled="!summary?.redoLabel || !!browser.editingId"
        :title="browser.editingId ? 'Redo waits for the operation card' : summary?.redoLabel ? `Redo ${summary.redoLabel}` : 'Nothing to redo'"
        @click="redo"
      >↷ Redo</button>
    </div>
    <div class="spacer"></div>
  </header>
</template>
