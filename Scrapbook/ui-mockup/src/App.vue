<script setup>
import { onBeforeUnmount, onMounted, watch } from 'vue';
import TitleBar from './components/TitleBar.vue';
import Ribbon from './components/Ribbon.vue';
import BrowserTree from './components/BrowserTree.vue';
import Viewport from './components/Viewport.vue';
import PlaybackBar from './components/PlaybackBar.vue';
import ToolLibrary from './components/ToolLibrary.vue';
import MachineProfile from './components/MachineProfile.vue';
import { store, undo, redo, cancelCard } from './state.js';

let toastTimer = null;
watch(() => store.toast, (t) => {
  clearTimeout(toastTimer);
  if (t) toastTimer = setTimeout(() => { store.toast = ''; }, 4000);
});

function onKey(e) {
  const mod = e.metaKey || e.ctrlKey;
  if (e.key === 'Escape' && store.card) { cancelCard(); return; }
  if (!mod) return;
  const k = e.key.toLowerCase();
  if (k === 'z' && !e.shiftKey) { e.preventDefault(); undo(); }
  else if ((k === 'z' && e.shiftKey) || k === 'y') { e.preventDefault(); redo(); }
}
onMounted(() => window.addEventListener('keydown', onKey));
onBeforeUnmount(() => window.removeEventListener('keydown', onKey));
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

    <ToolLibrary v-if="store.dialog === 'tools'" />
    <MachineProfile v-if="store.dialog === 'machines'" />

    <div v-if="store.toast" class="toast" @click="store.toast = ''">{{ store.toast }}</div>
  </div>
</template>
