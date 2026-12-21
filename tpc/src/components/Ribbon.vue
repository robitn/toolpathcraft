<script setup lang="ts">
// One row of labelled sections (spec 8.5, D-60; History Entry 31). The sections and icons are the
// mockup's. Nothing is wired yet: each command is greyed, and its tooltip gives the reason.
import iSetup from "../assets/ribbon-icons/08-setup-folder.svg";
import iStock from "../assets/ribbon-icons/12-stock-placeholder.svg";
import i2d from "../assets/ribbon-icons/01-2d-operations.svg";
import iContour from "../assets/ribbon-icons/13-contour-placeholder.svg";
import iPocket from "../assets/ribbon-icons/14-pocket-placeholder.svg";
import iFacing from "../assets/ribbon-icons/05-facing.svg";
import iEngrave from "../assets/ribbon-icons/07-engraving.svg";
import i3d from "../assets/ribbon-icons/02-3d-operations.svg";
import iAdaptive from "../assets/ribbon-icons/04-adaptive-clearing.svg";
import iSlot from "../assets/ribbon-icons/19-trochoidal-slot.svg";
import iDrill from "../assets/ribbon-icons/03-drill-operations.svg";
import iBore from "../assets/ribbon-icons/20-bore.svg";
import iTap from "../assets/ribbon-icons/06-tapping.svg";
import iEdit from "../assets/ribbon-icons/15-edit-placeholder.svg";
import iDelete from "../assets/ribbon-icons/16-delete-placeholder.svg";
import iSim from "../assets/ribbon-icons/10-simulate.svg";
import iPost from "../assets/ribbon-icons/11-post-process.svg";
import iTools from "../assets/ribbon-icons/09-tool-library.svg";
import { resolveActiveSetup, useBrowserStore } from "../browser";
import { useManagersStore } from "../managers";
import { addOperation, addSetup, postProgram, session } from "../session";
import iMachine from "../assets/ribbon-icons/17-machine-profile-placeholder.svg";
import iHold from "../assets/ribbon-icons/18-workholding-placeholder.svg";

const browser = useBrowserStore();
const managers = useManagersStore();

interface Command {
  label: string;
  icon: string;
  off: string; // why the command is greyed
  primary?: boolean;
}
interface Section {
  name: string;
  commands: Command[];
}

const sections: Section[] = [
  {
    name: "Setup",
    commands: [
      { label: "Setup", icon: iSetup, off: "" },
      { label: "Stock", icon: iStock, off: "Stock is S2 (D-36)" },
    ],
  },
  {
    name: "2D",
    commands: [
      { label: "Contour", icon: iContour, off: "" },
      { label: "Pocket", icon: iPocket, off: "" },
      { label: "Facing", icon: iFacing, off: "" },
      { label: "Engrave", icon: iEngrave, off: "Later stage" },
    ],
  },
  {
    name: "3D",
    commands: [
      { label: "3D", icon: i3d, off: "3D operations are rejected in S1 (F3)" },
      { label: "Adaptive", icon: iAdaptive, off: "" },
      { label: "Slot", icon: iSlot, off: "" },
    ],
  },
  {
    name: "Drill",
    commands: [
      { label: "Drill", icon: iDrill, off: "" },
      { label: "Bore", icon: iBore, off: "" },
      { label: "Tap", icon: iTap, off: "Tapping is not in S1" },
    ],
  },
  {
    name: "Actions",
    commands: [
      // { label: "Edit", icon: iEdit, off: "Edit the selected operation" },
      // { label: "Delete", icon: iDelete, off: "Deleting needs the browser tree (M1b step 3)" },
      { label: "Simulate", icon: iSim, off: "Simulate needs the playback bar (M1b step 5)" },
      { label: "Post", icon: iPost, off: "", primary: true },
    ],
  },
  {
    name: "Manage",
    commands: [
      { label: "Tools", icon: iTools, off: "" },
      { label: "Machine", icon: iMachine, off: "" },
      { label: "Workholding", icon: iHold, off: "Workholding library is S2 (OD-16)" },
    ],
  },
];

// Contour, Pocket, Adaptive, Slot, Facing, Drill and Bore add an operation (spec 8.2). Edit opens the card for the selected
// operation (spec 8.4). Tools and Machine open the library managers (spec 8.6).
const ADDS: Record<string, string> = {
  Contour: "contour",
  Pocket: "pocket.contour_parallel",
  Adaptive: "pocket.adaptive",
  Slot: "slot.trochoidal",
  Facing: "face.parallel",
  Drill: "drill.cycle",
  Bore: "bore.spiral",
};

function reasonFor(c: { label: string; off: string }): string | null {
  if (c.label in ADDS) {
    if (!session.summary) return "No project is open";
    if (!session.summary.setups.length) return "Add a setup first (Setup on the ribbon)";
    if (browser.editingId) return "The operation card is open";
    return null;
  }
  if (c.label === "Post") {
    if (!session.summary) return "No project is open";
    if (!session.summary.hasModel) return "Import a STEP file first";
    if (browser.editingId) return "The operation card is open";
    return null;
  }
  if (c.label === "Setup") {
    if (!session.summary) return "No project is open";
    if (browser.editingId) return "The operation card is open";
    return null;
  }
  if (c.label !== "Edit") return c.off || null;
  if (!session.summary) return "No project is open";
  if (browser.editingId) return "The operation card is open";
  if (!browser.selectedId) return "Select an operation first";
  return null;
}

async function run(c: { label: string }) {
  if (c.label === "Setup") {
    // A new setup folder becomes the active one, so operations added next go into it (D-66).
    // The new setup's card opens, so its name, WCS and origin can be set at once (spec 8.2, D-66).
    const id = await addSetup();
    if (id) {
      browser.setActiveSetup(id);
      browser.openSetupCard(id);
      managers.openManager("setup");
    }
    return;
  }
  if (c.label in ADDS) {
    const setupId = resolveActiveSetup(session.summary?.setups ?? [], browser.activeSetupId);
    const id = await addOperation(ADDS[c.label], setupId ?? undefined);
    if (id) browser.openEditor(id, true);
    return;
  }
  if (c.label === "Post") {
    await postProgram();
    return;
  }
  if (c.label === "Tools") managers.openManager("tools");
  if (c.label === "Machine") managers.openManager("machine");
  if (c.label === "Edit" && browser.selectedId) browser.openEditor(browser.selectedId);
}
</script>

<template>
  <nav class="ribbon" aria-label="Commands">
    <section v-for="sec in sections" :key="sec.name" class="rsec" :aria-label="sec.name">
      <div class="rcmds">
        <button
          v-for="c in sec.commands"
          :key="c.label"
          class="rbtn"
          :class="{ primary: c.primary }"
          :disabled="reasonFor(c) !== null"
          :title="reasonFor(c) ?? c.label"
          @click="run(c)"
        ><img :src="c.icon" alt="" width="48" height="48" /><span>{{ c.label }}</span></button>
      </div>
      <div class="rname">{{ sec.name }}</div>
    </section>
  </nav>
</template>
