<script setup lang="ts">
// The Setup card (spec 8.5, D-66). Edit... on a setup folder opens it: the setup's name, its work
// coordinate system (G54 to G59), its origin, its stock box, and the project's machine. The origin
// and the stock box are in the model frame, in mm. OK applies the card as one undo step. A refused
// value keeps the card open and says why. The machine is the project's, not the setup's (D-65), so
// its row opens the machine chooser.
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { editSetup, session } from "../session";
import type { SetupEdit } from "../session";
import { useBrowserStore } from "../browser";
import { useManagersStore } from "../managers";
import NumField from "./NumField.vue";

const WCS_SLOTS = ["G54", "G55", "G56", "G57", "G58", "G59"];
const AXES = ["X", "Y", "Z"];

const browser = useBrowserStore();
const managers = useManagersStore();

const setup = computed(() => session.summary?.setups.find((s) => s.id === browser.setupCardId) ?? null);
const operationCount = computed(
  () => session.summary?.operations.filter((o) => o.setupId === browser.setupCardId).length ?? 0,
);

// The card's own copy of the values. OK sends them; Cancel drops them.
const name = ref("");
const slot = ref("G54");
const origin = ref<number[]>([0, 0, 0]);
const stockMin = ref<number[]>([0, 0, 0]);
const stockMax = ref<number[]>([0, 0, 0]);
const error = ref("");
const busy = ref(false);

onMounted(() => {
  window.addEventListener("keydown", onKey);
  const s = setup.value;
  if (!s) {
    close();
    return;
  }
  name.value = s.name;
  slot.value = s.wcsSlot;
  origin.value = [...s.origin];
  stockMin.value = [...s.stockMin];
  stockMax.value = [...s.stockMax];
});
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));

// Escape is Cancel, as in the managers.
function onKey(e: KeyboardEvent) {
  if (e.key === "Escape" && !busy.value) close();
}

function close() {
  browser.closeSetupCard();
  managers.closeManager();
}

function setAt(values: number[], i: number, v: number) {
  values[i] = v;
}

// The machine is chosen in its own chooser. Closing this card first keeps one manager open at a time.
function changeMachine() {
  browser.closeSetupCard();
  managers.openManager("machineChoice");
}

async function ok() {
  if (!setup.value || busy.value) return;
  busy.value = true;
  const edit: SetupEdit = {
    id: setup.value.id,
    name: name.value.trim(),
    wcsSlot: slot.value,
    origin: [origin.value[0], origin.value[1], origin.value[2]],
    stockMin: [stockMin.value[0], stockMin.value[1], stockMin.value[2]],
    stockMax: [stockMax.value[0], stockMax.value[1], stockMax.value[2]],
  };
  const refusal = await editSetup(edit);
  busy.value = false;
  if (refusal) {
    error.value = refusal;
    return;
  }
  close();
}
</script>

<template>
  <div class="modal-back">
    <div class="dialog" role="dialog" aria-label="Setup">
      <header class="dlg-head">
        <strong>Setup</strong>
        <span class="muted small">{{ setup ? `${setup.id} · ${operationCount} operation${operationCount === 1 ? "" : "s"}` : "" }}</span>
        <span class="spacer" />
        <button class="ghost" aria-label="Close" :disabled="busy" @click="close">✕</button>
      </header>

      <div v-if="setup" class="setup-body">
        <label class="field name">
          <span class="lbl">Name</span>
          <input v-model="name" type="text" maxlength="60" />
        </label>

        <section>
          <div class="sec">Work coordinate system</div>
          <label class="field">
            <span class="lbl">WCS</span>
            <select v-model="slot">
              <option v-for="w in WCS_SLOTS" :key="w" :value="w">{{ w }}</option>
            </select>
          </label>
          <div class="muted small">Each setup needs its own WCS. The control reads it when the program selects it.</div>
        </section>

        <section>
          <div class="sec">Origin (model mm): the point that becomes the work zero</div>
          <div class="row3">
            <NumField
              v-for="(a, i) in AXES"
              :key="a"
              :label="a"
              unit="mm"
              :step="0.1"
              :model-value="origin[i]"
              @update:modelValue="setAt(origin, i, $event)"
            />
          </div>
        </section>

        <section>
          <div class="sec">Stock box (model mm)</div>
          <div class="sec2">Min</div>
          <div class="row3">
            <NumField
              v-for="(a, i) in AXES"
              :key="'min' + a"
              :label="a"
              unit="mm"
              :step="0.1"
              :model-value="stockMin[i]"
              @update:modelValue="setAt(stockMin, i, $event)"
            />
          </div>
          <div class="sec2">Max</div>
          <div class="row3">
            <NumField
              v-for="(a, i) in AXES"
              :key="'max' + a"
              :label="a"
              unit="mm"
              :step="0.1"
              :model-value="stockMax[i]"
              @update:modelValue="setAt(stockMax, i, $event)"
            />
          </div>
        </section>

        <section>
          <div class="sec">Machine</div>
          <div class="machine-row">
            <span>{{ session.summary?.machineProfile }}</span>
            <span class="muted small">Its limits are the project's (D-65)</span>
            <span class="spacer" />
            <button @click="changeMachine">Change...</button>
          </div>
        </section>

        <section class="greyed">
          <div class="trow dis" title="Workholding / fixture library. S2 (OD-16); not built.">Work holding <span class="muted small">S2</span></div>
          <div class="trow dis" title="Offset between the stock and the part. Not decided yet.">Stock offset <span class="muted small">tbd</span></div>
        </section>

      </div>
      <div v-else class="setup-body muted small">This setup is not in the project.</div>

      <!-- Outside the scrolling body, so a refusal is always in view. -->
      <div v-if="error" class="errors err-line">{{ error }}</div>
      <footer class="dlg-foot">
        <span class="spacer" />
        <button :disabled="busy" @click="close">Cancel</button>
        <button class="primary" :disabled="busy || !setup" @click="ok">OK</button>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.setup-body { padding: 10px 14px; display: grid; gap: 12px; min-width: 460px; max-height: 70vh; overflow: auto; }
.setup-body section { display: grid; gap: 6px; }
.sec { font-size: 12px; font-weight: 600; color: var(--muted, #8b95a1); }
.sec2 { font-size: 11px; color: var(--muted, #8b95a1); }
.row3 { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 6px 10px; }
.row3 :deep(.field) { display: flex; align-items: center; gap: 4px; min-width: 0; }
.row3 :deep(.field input) { flex: 1; min-width: 0; width: 100%; }
.machine-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.err-line { padding: 6px 14px; }
.greyed { opacity: 0.6; }
.greyed .trow { display: flex; gap: 8px; align-items: baseline; }
</style>
