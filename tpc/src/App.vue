<script setup lang="ts">
import { onBeforeUnmount, onMounted } from "vue";
import TitleBar from "./components/TitleBar.vue";
import Ribbon from "./components/Ribbon.vue";
import BrowserTree from "./components/BrowserTree.vue";
import Viewport from "./components/Viewport.vue";
import OperationPanel from "./components/OperationPanel.vue";
import { browser } from "./browser";
import { session, dismissToast, openProject, redo, refreshSession, saveProject, saveProjectAs, undo } from "./session";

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

onMounted(() => {
  window.addEventListener("keydown", onKey);
  void refreshSession();
});

onBeforeUnmount(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="app">
    <TitleBar />
    <Ribbon />
    <div class="body">
      <BrowserTree />
      <main class="center">
        <!-- The playback bar joins the viewport in M1b step 5. -->
        <Viewport />
      </main>
    </div>
    <OperationPanel />
    <div v-if="session.toast" class="toast" @click="dismissToast">{{ session.toast }}</div>
  </div>
</template>
