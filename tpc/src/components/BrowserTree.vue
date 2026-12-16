<script setup lang="ts">
// Left browser tree (spec 8.2, D-37, D-38). Ported from the mockup's BrowserTree.vue. The root is
// the Setup. It holds the stock, machine, origin and the operations in program order. The Tool
// Library link is at the foot. Everything here comes from the session, except the UI state in
// browser.ts. Stock, Work holding, Stock offset, Machine and Tool Library are greyed for now: they
// need their data or their manager (M1b step 6, S2).
import { computed } from "vue";
import { session } from "../session";
import { browser, setView } from "../browser";
import BrowserItem from "./BrowserItem.vue";
import iSetup from "../assets/ribbon-icons/08-setup-folder.svg";
import iStock from "../assets/ribbon-icons/12-stock-placeholder.svg";
import iMachine from "../assets/ribbon-icons/17-machine-profile-placeholder.svg";
import iHold from "../assets/ribbon-icons/18-workholding-placeholder.svg";
import iOps from "../assets/ribbon-icons/01-2d-operations.svg";
import iTools from "../assets/ribbon-icons/09-tool-library.svg";
import iOrigin from "../assets/icons/origin.svg";
import iOffset from "../assets/icons/offset.svg";
import chev from "../assets/icons/chev.svg";

const summary = computed(() => session.summary);
const setup = computed(() => summary.value?.setups[0] ?? null);
const operations = computed(() => summary.value?.operations ?? []);

// By tool (D-38): the operations under each tool, in program order. Display only.
const byTool = computed(() => {
  const groups = new Map<number, { number: number; name: string; ops: typeof operations.value }>();
  for (const op of operations.value) {
    const key = op.tool?.number ?? 0;
    if (!groups.has(key)) {
      groups.set(key, { number: key, name: op.tool?.name ?? "No tool", ops: [] });
    }
    groups.get(key)!.ops.push(op);
  }
  return [...groups.values()].sort((a, b) => a.number - b.number);
});
</script>

<template>
  <!-- While the operation card is open the tree is locked (spec 8.4, D-43). -->
  <aside class="tree" :class="{ locked: browser.editingId }" :inert="!!browser.editingId">
    <div class="tree-title">Browser</div>

    <template v-if="summary">
      <!-- Root: the Setup. It holds the stock, machine, origin, and the operations. -->
      <div class="tnode">
        <div class="trow root" @click="browser.setupOpen = !browser.setupOpen">
          <button
            class="ibtn chev"
            :class="{ open: browser.setupOpen }"
            :aria-expanded="browser.setupOpen"
            title="Collapse or expand the setup"
            @click.stop="browser.setupOpen = !browser.setupOpen"
          >
            <img :src="chev" alt="" width="16" height="16" />
          </button>
          <img :src="iSetup" alt="" width="16" height="16" />
          <span class="tname">{{ setup?.name ?? "Setup" }}</span>
          <span class="tval">{{ setup ? `WCS ${setup.wcsSlot}` : "" }}</span>
        </div>

        <div v-if="browser.setupOpen" class="tchildren">
          <div class="trow dis" title="Stock is shown as an outline only; material removal is S2 (D-36). The stock box is not in the project yet.">
            <img :src="iStock" alt="" width="16" height="16" />
            <span class="tname">Stock</span>
            <span class="tval">S2</span>
          </div>
          <div class="trow" title="The machine profile this project was built for. The profile manager is M1b step 6.">
            <img :src="iMachine" alt="" width="16" height="16" />
            <span class="tname">Machine</span>
            <span class="tval">{{ summary.machineProfile }}</span>
          </div>
          <div class="trow" :title="setup ? `Work coordinate system ${setup.wcsSlot} of this setup` : 'No setup'">
            <img :src="iOrigin" alt="" width="16" height="16" />
            <span class="tname">Origin</span>
            <span class="tval">{{ setup ? `WCS ${setup.wcsSlot}` : "—" }}</span>
          </div>
          <div class="trow dis" title="Workholding / fixture library. S2 (OD-16); not built.">
            <img :src="iHold" alt="" width="16" height="16" />
            <span class="tname">Work holding</span>
            <span class="tval">S2</span>
          </div>
          <div class="trow dis" title="Offset between the stock and the part. Not decided yet.">
            <img :src="iOffset" alt="" width="16" height="16" />
            <span class="tname">Stock offset</span>
            <span class="tval">tbd</span>
          </div>

          <div class="trow ophead">
            <button
              class="ibtn chev"
              :class="{ open: browser.operationsOpen }"
              :aria-expanded="browser.operationsOpen"
              title="Collapse or expand the operations"
              @click="browser.operationsOpen = !browser.operationsOpen"
            >
              <img :src="chev" alt="" width="16" height="16" />
            </button>
            <img :src="iOps" alt="" width="16" height="16" />
            <span class="tname">Operations <span class="muted">({{ operations.length }})</span></span>
            <span class="seg" role="group" aria-label="Operations view">
              <button
                :class="{ on: browser.view === 'sequence' }"
                title="Program order. Reordering is not wired yet."
                @click="setView('sequence')"
              >Sequence</button>
              <button
                :class="{ on: browser.view === 'by-tool' }"
                title="Grouped by tool. Display only."
                @click="setView('by-tool')"
              >By tool</button>
            </span>
          </div>

          <div v-if="browser.operationsOpen" class="tchildren ops">
            <template v-if="browser.view === 'sequence'">
              <BrowserItem v-for="op in operations" :key="op.id" :op="op" />
            </template>
            <template v-else>
              <div v-for="g in byTool" :key="g.number" class="group">
                <div class="leaf grp">
                  {{ g.number ? `T${g.number} · ${g.name}` : "No tool" }}
                </div>
                <BrowserItem v-for="op in g.ops" :key="op.id" :op="op" indent />
              </div>
              <div class="leaf muted small">Display only. Reorder in Sequence view.</div>
            </template>
            <div v-if="operations.length === 0" class="leaf muted small">No operations yet.</div>
          </div>
        </div>
      </div>

      <!-- The tool library belongs to the user, not to a setup. Its manager is M1b step 6. -->
      <div class="tfoot">
        <div class="trow dis" title="The tool library manager is M1b step 6">
          <img :src="iTools" alt="" width="16" height="16" />
          <span class="tname">Tool Library</span>
        </div>
      </div>
    </template>

    <div v-else class="leaf muted small">No project open.</div>
  </aside>
</template>
