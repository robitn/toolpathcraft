<script setup lang="ts">
import { onBeforeUnmount, onMounted } from "vue";
import TitleBar from "./components/TitleBar.vue";
import Ribbon from "./components/Ribbon.vue";
import BrowserTree from "./components/BrowserTree.vue";
import Viewport from "./components/Viewport.vue";
import PlaybackBar from "./components/PlaybackBar.vue";
import OperationPanel from "./components/OperationPanel.vue";
import ToolLibraryDialog from "./components/ToolLibraryDialog.vue";
import MachineProfileDialog from "./components/MachineProfileDialog.vue";
import MachineChooserDialog from "./components/MachineChooserDialog.vue";
import SetupDialog from "./components/SetupDialog.vue";
import UpdateModelDialog from "./components/UpdateModelDialog.vue";
import CloseDialog from "./components/CloseDialog.vue";
import ClearanceDialog from "./components/ClearanceDialog.vue";
import { updateModel } from "./updateModel";
import { useManagersStore } from "./managers";
import { useBrowserStore } from "./browser";
import { clearancePrompt, closePrompt, listenForQuitRequests, session, dismissToast, openProject, redo, refreshSession, saveProject, saveProjectAs, uiState, undo } from "./session";

const browser = useBrowserStore();
const managers = useManagersStore();

// Keyboard: Open (Ctrl/Cmd+O), Save (Ctrl/Cmd+S), Save As (Ctrl/Cmd+Shift+S), and Undo and Redo (Section 8.7).
function onKey(e: KeyboardEvent) {
  const mod = e.metaKey || e.ctrlKey;
  if (!mod) return;
  const key = e.key.toLowerCase();
  if (key === "o") {
    e.preventDefault();
    void openProject();
  } else if (key === "s") {
    e.preventDefault();
    if (e.shiftKey) void saveProjectAs();
    else void saveProject();
  } else if ((key === "z" || key === "y") && browser.editingId) {
    // The operation card is open: Undo and Redo wait. Text undo in the card's boxes still works.
    return;
  } else if (key === "z" && !e.shiftKey) {
    e.preventDefault();
    void undo();
  } else if ((key === "z" && e.shiftKey) || key === "y") {
    e.preventDefault();
    void redo();
  }
}

let unlistenQuit: (() => void) | null = null;
onMounted(() => {
  window.addEventListener("keydown", onKey);
  void listenForQuitRequests().then((fn) => (unlistenQuit = fn));
  void refreshSession();
  // The card position and the operations view come back from the last session (spec 8.5).
  uiState().then((ui) => browser.applyUiState(ui), () => {});
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKey);
  unlistenQuit?.();
});
</script>

<template>
  <div class="app">
    <TitleBar />
    <Ribbon />
    <div class="body">
      <BrowserTree />
      <main class="center">
        <Viewport />
        <PlaybackBar />
      </main>
    </div>
    <OperationPanel />
    <ToolLibraryDialog v-if="managers.open === 'tools'" />
    <MachineProfileDialog v-if="managers.open === 'machine'" />
    <MachineChooserDialog v-if="managers.open === 'machineChoice'" />
    <SetupDialog v-if="managers.open === 'setup'" />
    <UpdateModelDialog v-if="updateModel.preview" />
    <CloseDialog v-if="closePrompt.open" />
    <ClearanceDialog v-if="clearancePrompt.open" />
    <div v-if="session.toast" class="toast" @click="dismissToast">{{ session.toast }}</div>
  </div>
</template>
