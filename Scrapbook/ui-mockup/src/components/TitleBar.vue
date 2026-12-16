<script setup>
import { canRedo, canUndo, undo, redo, undoLabel, redoLabel, locked, resetMockup, store } from '../state.js';
</script>

<template>
  <header class="titlebar">
    <div class="doc-tab" :class="{ dirty: store.dirty.length }">
      <span class="doc-name">Bracket.tpc</span>
      <span class="doc-status">{{ store.dirty.length ? 'Needs post' : 'Posted' }}</span>
    </div>
    <div class="edit-btns">
      <button :disabled="!canUndo" :title="canUndo ? `Undo ${undoLabel}` : 'Nothing to undo'" @click="undo">↶ Undo</button>
      <button :disabled="!canRedo" :title="canRedo ? `Redo ${redoLabel}` : 'Nothing to redo'" @click="redo">↷ Redo</button>
      <span v-if="locked" class="muted small">Undo and Redo are off while the card is open.</span>
    </div>
    <div class="spacer"></div>
    <span class="muted small" title="On macOS the menu bar is the system one (App, File, Edit, Window, Help). Not drawn here.">
      macOS system menu bar (D-33)
    </span>
    <button class="ghost" title="Clear saved mockup state and reload" @click="() => confirm('Reset the mockup? Tool library, machine profile, and defaults go back to the seed values.') && resetMockup()">Reset mockup</button>
  </header>
</template>
