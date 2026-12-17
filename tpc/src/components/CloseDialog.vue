<script setup lang="ts">
// Close with unsaved edits (spec 8.9, D-73): Save, Don't Save, or Cancel. Save uses the same
// path as the Save button, and the project closes only once the save has been written.
import { computed, onBeforeUnmount, onMounted } from "vue";
import { session, closePrompt, saveAndClose, discardAndClose, cancelClose } from "../session";

const name = computed(() => {
  const path = session.summary?.path;
  return path ? (path.split(/[\\/]/).pop() ?? path) : "Untitled";
});
const canSave = computed(() => !!session.summary?.hasModel);

// Escape is Cancel, as in the other dialogs. Save is the default button and takes focus on open.
function onKey(e: KeyboardEvent) {
  if (e.key === "Escape" && !closePrompt.busy) cancelClose();
}
onMounted(() => window.addEventListener("keydown", onKey));
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="modal-back">
    <div class="dialog" role="alertdialog" aria-modal="true" aria-label="Close project">
      <header class="dlg-head">
        <strong>Save changes to "{{ name }}" before closing?</strong>
      </header>

      <div class="close-body muted small">
        {{
          canSave
            ? "Your unsaved changes will be lost if you don't save them."
            : "This project has no model yet, so it cannot be saved. Don't Save drops its changes."
        }}
      </div>

      <footer class="dlg-foot">
        <button :disabled="closePrompt.busy" @click="discardAndClose">Don't Save</button>
        <span class="spacer" />
        <button :disabled="closePrompt.busy" @click="cancelClose">Cancel</button>
        <button
          class="primary"
          autofocus
          :disabled="closePrompt.busy || !canSave"
          :title="canSave ? '' : 'Import a STEP file first: the project has no model to save'"
          @click="saveAndClose"
        >Save</button>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.dialog { width: min(460px, 94vw); height: auto; }
.close-body { padding: 14px; }
</style>
