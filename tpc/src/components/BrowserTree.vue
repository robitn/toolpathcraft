<script setup lang="ts">
// Left browser tree (spec 8.2, D-37, D-38, D-66). One folder per setup, in order. The folder's menu
// (⋯) has Edit..., which opens the Setup card: name, work coordinate system, origin, stock box, and
// the machine. The active setup is marked, and new operations go to it. Each folder holds its
// operations in program order. The Tool Library link is at the foot. Everything here comes from the
// session, except the UI state in browser.ts.
import { computed, ref } from "vue";
import { session } from "../session";
import { resolveActiveSetup, useBrowserStore } from "../browser";
import { deleteSetup, notify, setOperationsView } from "../session";
import { useManagersStore } from "../managers";
import BrowserItem from "./BrowserItem.vue";
import iSetup from "../assets/ribbon-icons/08-setup-folder.svg";
import iOps from "../assets/ribbon-icons/01-2d-operations.svg";
import iTools from "../assets/ribbon-icons/09-tool-library.svg";
import chev from "../assets/icons/chev.svg";

const browser = useBrowserStore();
const managers = useManagersStore();

const summary = computed(() => session.summary);
const setups = computed(() => summary.value?.setups ?? []);
// The root is the project (D-68). With no file it is "Project".
const projectName = computed(() => {
  const path = summary.value?.path;
  if (!path) return "Project";
  return path.split(/[\\/]/).pop()?.replace(/\.tpc$/i, "") ?? "Project";
});
const operations = computed(() => summary.value?.operations ?? []);
const activeId = computed(() => resolveActiveSetup(setups.value, browser.activeSetupId));
// The setup whose ⋯ menu is open.
const menuFor = ref<string | null>(null);

function opsOf(setupId: string) {
  return operations.value.filter((o) => o.setupId === setupId);
}

// By tool (D-38): the operations under each tool, in program order. Display only.
function groupByTool(ops: typeof operations.value) {
  const groups = new Map<number, { number: number; name: string; ops: typeof ops }>();
  for (const op of ops) {
    const key = op.tool?.number ?? 0;
    if (!groups.has(key)) {
      groups.set(key, { number: key, name: op.tool?.name ?? "No tool", ops: [] });
    }
    groups.get(key)!.ops.push(op);
  }
  return [...groups.values()].sort((a, b) => a.number - b.number);
}

function openEdit(setupId: string) {
  menuFor.value = null;
  browser.openSetupCard(setupId);
  managers.openManager("setup");
}

// Delete runs at once, with no dialog: Undo restores the setup and its operations (UX rule, D-69).
async function removeSetup(setupId: string) {
  menuFor.value = null;
  const name = setups.value.find((s) => s.id === setupId)?.name ?? "setup";
  const refusal = await deleteSetup(setupId);
  if (refusal) {
    notify(refusal);
    return;
  }
  // The selection may have been one of the deleted operations.
  const kept = operations.value.some((o) => o.id === browser.selectedId);
  if (!kept) browser.selectedId = null;
  notify(`Deleted ${name}. Undo restores it.`);
}
</script>

<template>
  <!-- While the operation card is open the tree is locked (spec 8.4, D-43). -->
  <aside class="tree" :class="{ locked: browser.editingId }" :inert="!!browser.editingId">
    <div class="tree-title">
      <span>Browser</span>
      <span class="seg" role="group" aria-label="Operations view">
        <button
          :class="{ on: browser.view === 'sequence' }"
          title="Program order. Reordering is not wired yet."
          @click="browser.setView('sequence'); void setOperationsView('sequence')"
        >Sequence</button>
        <button
          :class="{ on: browser.view === 'by-tool' }"
          title="Grouped by tool. Display only."
          @click="browser.setView('by-tool'); void setOperationsView('by-tool')"
        >By tool</button>
      </span>
    </div>

    <template v-if="summary">
      <!-- The root is the project. Its setups hang below it, and a project may have none (D-68). -->
      <div class="tnode">
        <div class="trow root project" :title="summary.hasModel ? 'The project' : 'The project has no model yet: import a STEP file'">
          <span class="tname">{{ projectName }}</span>
          <span class="tval">{{ summary.hasModel ? '' : 'no model' }}</span>
        </div>
        <div class="tchildren">
        <div v-for="setup in setups" :key="setup.id" class="tnode">
          <div
            class="trow root"
            :class="{ active: setup.id === activeId }"
            :title="setup.id === activeId ? 'Active setup: new operations go here' : 'Click to make this the active setup'"
            tabindex="0"
            @click="browser.setActiveSetup(setup.id)"
            @focus="browser.setStockShown(setup.id, true); browser.setFocusedSetup(setup.id)"
            @blur="browser.setStockShown(setup.id, false); browser.setFocusedSetup(null)"
            @mouseleave="menuFor = null"
          >
            <button
              class="ibtn chev"
              :class="{ open: browser.isSetupOpen(setup.id) }"
              :aria-expanded="browser.isSetupOpen(setup.id)"
              title="Collapse or expand the setup"
              @click.stop="browser.toggleSetup(setup.id)"
            >
              <img :src="chev" alt="" width="16" height="16" />
            </button>
            <img :src="iSetup" alt="" width="16" height="16" />
            <span class="tname">{{ setup.name }}</span>
            <span class="tval">WCS {{ setup.wcsSlot }}</span>
            <button
              class="ibtn menu"
              title="Setup menu"
              aria-haspopup="menu"
              :aria-expanded="menuFor === setup.id"
              @click.stop="menuFor = menuFor === setup.id ? null : setup.id"
            >⋯</button>
            <div v-if="menuFor === setup.id" class="smenu" role="menu" @click.stop>
              <button role="menuitem" @click="openEdit(setup.id)">Edit...</button>
              <button role="menuitem" title="Delete this setup and its operations. Undo restores them" @click="removeSetup(setup.id)">Delete</button>
            </div>
          </div>

          <div v-if="browser.isSetupOpen(setup.id)" class="tchildren ops">
            <template v-if="browser.view === 'sequence'">
              <BrowserItem v-for="op in opsOf(setup.id)" :key="op.id" :op="op" />
            </template>
            <template v-else>
              <div v-for="g in groupByTool(opsOf(setup.id))" :key="g.number" class="group">
                <div class="leaf grp">
                  {{ g.number ? `T${g.number} · ${g.name}` : "No tool" }}
                </div>
                <BrowserItem v-for="op in g.ops" :key="op.id" :op="op" indent />
              </div>
            </template>
            <div v-if="opsOf(setup.id).length === 0" class="leaf muted small">
              <img :src="iOps" alt="" width="12" height="12" /> No operations yet.
            </div>
          </div>
        </div>
        <div v-if="!setups.length" class="leaf muted small">No setups yet. Use Setup on the ribbon.</div>
        </div>
      </div>

      <!-- The tool library belongs to the user, not to a setup. It opens the tool library manager. -->
      <div class="tfoot">
        <div class="trow" title="Open the tool library manager" role="button" tabindex="0" @click="managers.openManager('tools')" @keydown.enter="managers.openManager('tools')">
          <img :src="iTools" alt="" width="16" height="16" />
          <span class="tname">Tool Library</span>
        </div>
      </div>
    </template>

    <div v-else class="leaf muted small">No project open.</div>
  </aside>
</template>

<style scoped>
.tree-title { display: flex; align-items: center; justify-content: space-between; gap: 6px; }
.trow.root { position: relative; }
.trow.root.active .tname { color: var(--accent, #5ec8ff); font-weight: 600; }
.ibtn.menu { margin-left: auto; padding: 0 4px; }
.smenu {
  position: absolute;
  right: 4px;
  top: 100%;
  z-index: 20;
  display: grid;
  min-width: 120px;
  padding: 4px;
  background: var(--panel, #1d232b);
  border: 1px solid var(--line, #3a4350);
  border-radius: 4px;
}
.smenu button { text-align: left; background: none; border: 0; color: inherit; padding: 4px 8px; cursor: pointer; }
.smenu button:hover:not(:disabled) { background: rgba(94, 200, 255, 0.12); }
</style>
