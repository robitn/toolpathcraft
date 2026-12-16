<script setup>
import { computed } from 'vue';
import { store, locked, addOperation, deleteSelected, openCard, postProgram } from '../state.js';
import { toggle as togglePlay } from '../playback.js';
import iSetup from '../ribbon-icons/08-setup-folder.svg';
import iStock from '../ribbon-icons/12-stock-placeholder.svg';
import i2d from '../ribbon-icons/01-2d-operations.svg';
import iContour from '../ribbon-icons/13-contour-placeholder.svg';
import iPocket from '../ribbon-icons/14-pocket-placeholder.svg';
import iFacing from '../ribbon-icons/05-facing.svg';
import iEngrave from '../ribbon-icons/07-engraving.svg';
import i3d from '../ribbon-icons/02-3d-operations.svg';
import iAdaptive from '../ribbon-icons/04-adaptive-clearing.svg';
import iDrill from '../ribbon-icons/03-drill-operations.svg';
import iTap from '../ribbon-icons/06-tapping.svg';
import iEdit from '../ribbon-icons/15-edit-placeholder.svg';
import iDelete from '../ribbon-icons/16-delete-placeholder.svg';
import iSim from '../ribbon-icons/10-simulate.svg';
import iPost from '../ribbon-icons/11-post-process.svg';
import iTools from '../ribbon-icons/09-tool-library.svg';
import iMachine from '../ribbon-icons/17-machine-profile-placeholder.svg';
import iHold from '../ribbon-icons/18-workholding-placeholder.svg';

// off: a reason string when the command is not part of this mockup. S2 and later items are greyed.
const sections = computed(() => {
  const sel = !!store.selectedId;
  return [
    { name: 'Setup', icon: iSetup, cmds: [
      { label: 'Setup', icon: iSetup, off: 'New setup: not in this mockup' },
      { label: 'Stock', icon: iStock, off: 'Stock is S2 (D-36)' },
    ] },
    { name: '2D', icon: i2d, cmds: [
      { label: 'Contour', icon: iContour, run: () => addOperation('contour'), lock: true },
      { label: 'Pocket', icon: iPocket, run: () => addOperation('pocket'), lock: true },
      { label: 'Facing', icon: iFacing, off: 'Later stage' },
      { label: 'Engrave', icon: iEngrave, off: 'Later stage' },
    ] },
    { name: '3D', icon: i3d, cmds: [
      { label: '3D', icon: i3d, off: '3D operations are rejected in S1 (F3)' },
      { label: 'Adaptive', icon: iAdaptive, off: 'Adaptive clearing is S2 (D-20)' },
    ] },
    { name: 'Drill', icon: iDrill, cmds: [
      { label: 'Drill', icon: iDrill, run: () => addOperation('drill'), lock: true },
      { label: 'Tap', icon: iTap, off: 'Tapping is not in S1' },
    ] },
    { name: 'Actions', icon: iSim, cmds: [
      { label: 'Edit', icon: iEdit, run: () => openCard(store.selectedId), lock: true, needSel: true, tip: 'Opens the operation card for the selected operation' },
      { label: 'Delete', icon: iDelete, run: deleteSelected, lock: true, needSel: true },
      { label: 'Simulate', icon: iSim, run: togglePlay, needSel: true, tip: 'Play or pause the toolpath cursor' },
      { label: 'Post', icon: iPost, run: postProgram, primary: true, tip: 'Post the program (mock)' },
    ] },
    { name: 'Manage', icon: iTools, cmds: [
      { label: 'Tools', icon: iTools, run: () => { store.dialog = 'tools'; }, lock: true, tip: 'Tool library' },
      { label: 'Machine', icon: iMachine, run: () => { store.dialog = 'machines'; }, lock: true, tip: 'Machine profile' },
      { label: 'Workholding', icon: iHold, off: 'Workholding library is S2 (OD-16)' },
    ] },
  ];
});
const disabled = (c) => !!c.off || (c.lock && locked.value) || (c.needSel && !store.selectedId);
</script>

<template>
  <nav class="ribbon" aria-label="Commands">
    <section v-for="sec in sections" :key="sec.name" class="rsec" :aria-label="sec.name">
      <div class="rcmds">
        <button
          v-for="c in sec.cmds"
          :key="c.label"
          class="rbtn"
          :class="{ primary: c.primary }"
          :disabled="disabled(c)"
          :title="c.off || c.tip || c.label"
          @click="c.run && c.run()"
        ><img :src="c.icon" alt="" width="48" height="48" /><span>{{ c.label }}</span></button>
      </div>
      <div class="rname">{{ sec.name }}</div>
    </section>
  </nav>
</template>
