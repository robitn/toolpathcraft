<script setup lang="ts">
// The Setup card (spec 8.5, D-66, D-80). Edit... on a setup folder opens it: the setup's name, its
// work coordinate system (G54 to G59), its origin, its stock box, and the project's machine. The
// origin and the stock box are in the model frame, in mm. The stock box is a relative size box
// (the model plus offsets, following the model) or a fixed size box (min and max). OK applies the
// card as one undo step. A refused value keeps the card open and says why. The machine is the
// project's, not the setup's (D-65), so its row opens the machine chooser.
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { editSetup, session } from "../session";
import type { SetupEdit, StockAnchor, StockMode } from "../session";
import { useBrowserStore } from "../browser";
import { useManagersStore } from "../managers";
import NumField from "./NumField.vue";

const WCS_SLOTS = ["G54", "G55", "G56", "G57", "G58", "G59"];
const AXES = ["X", "Y", "Z"];
const SIZE_LABELS = ["Width (X)", "Depth (Y)", "Height (Z)"];
const ANCHORS: { value: StockAnchor; label: string }[] = [
  { value: "center", label: "Center" },
  { value: "min", label: "Min" },
  { value: "max", label: "Max" },
];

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
const stockMode = ref<StockMode>("fixed");
const stockSize = ref<number[]>([0, 0, 0]);
const stockAnchor = ref<StockAnchor[]>(["center", "center", "center"]);
const stockOffset = ref<number[]>([0, 0, 0]);
const sideOffset = ref(0);
const topOffset = ref(0);
const bottomOffset = ref(0);
const roundUp = ref(0);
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
  stockMode.value = s.stockMode;
  stockSize.value = [...s.stockSize];
  stockAnchor.value = [...s.stockAnchor];
  stockOffset.value = [...s.stockOffset];
  sideOffset.value = s.sideOffset;
  topOffset.value = s.topOffset;
  bottomOffset.value = s.bottomOffset;
  roundUp.value = s.roundUp;
});
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));

function setAnchor(i: number, e: Event) {
  stockAnchor.value[i] = (e.target as HTMLSelectElement).value as StockAnchor;
}

// The origin choices (D-83, spec 8.5): a point of the setup's stock box. Front is the lowest Y and
// back the highest; left is the lowest X and right the highest. A choice sets X, Y and Z once; the
// fields stay editable until OK.
const ORIGIN_CHOICES = [
  { id: "top-centre", label: "Top centre" },
  { id: "top-front-left", label: "Top front left" },
  { id: "top-front-right", label: "Top front right" },
  { id: "top-back-left", label: "Top back left" },
  { id: "top-back-right", label: "Top back right" },
  { id: "bottom-centre", label: "Bottom centre" },
  { id: "bottom-front-left", label: "Bottom front left" },
  { id: "bottom-front-right", label: "Bottom front right" },
  { id: "bottom-back-left", label: "Bottom back left" },
  { id: "bottom-back-right", label: "Bottom back right" },
];
// The point a choice names on the stock box of the document (the summary's stockMin and stockMax).
function choicePoint(id: string, lo: number[], hi: number[]): number[] {
  const x = id.includes("left") ? lo[0] : id.includes("right") ? hi[0] : (lo[0] + hi[0]) / 2;
  const y = id.includes("front") ? lo[1] : id.includes("back") ? hi[1] : (lo[1] + hi[1]) / 2;
  const z = id.startsWith("top") ? hi[2] : lo[2];
  return [x, y, z];
}

function setOriginFromChoice(e: Event) {
  const id = (e.target as HTMLSelectElement).value;
  const s = setup.value;
  if (!s || !id) return;
  origin.value = choicePoint(id, s.stockMin, s.stockMax);
}

// The choice the origin sits on, so the menu shows the current state (its checkmark). Empty when
// the origin is not a point of the stock box, or the box is flat (every choice would then coincide).
const originChoice = computed(() => {
  const s = setup.value;
  if (!s || s.stockMin.some((v, i) => s.stockMax[i] - v <= 0)) return "";
  const match = ORIGIN_CHOICES.find((c) => {
    const p = choicePoint(c.id, s.stockMin, s.stockMax);
    return p.every((v, i) => Math.abs(v - origin.value[i]) < 1e-6);
  });
  return match?.id ?? "";
});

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
    stockMode: stockMode.value,
    sideOffset: sideOffset.value,
    topOffset: topOffset.value,
    bottomOffset: bottomOffset.value,
    roundUp: roundUp.value,
    stockSize: [stockSize.value[0], stockSize.value[1], stockSize.value[2]],
    stockAnchor: [stockAnchor.value[0], stockAnchor.value[1], stockAnchor.value[2]],
    stockOffset: [stockOffset.value[0], stockOffset.value[1], stockOffset.value[2]],
  };
  const refusal = await editSetup(edit);
  busy.value = false;
  if (refusal) {
    error.value = refusal;
    return;
  }
  // The box is hidden when its row loses focus, which opening this card does. Show it, so the
  // change is visible straight away.
  browser.setStockShown(edit.id, true);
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
          <div class="muted small">Setups may share a WCS. The program selects it; set the control's offset to this origin before the setup runs.</div>
        </section>

        <section>
          <div class="sec">Origin (model mm): the point that becomes the work zero</div>
          <label class="field">
            <span class="lbl">Set from stock</span>
            <select :value="originChoice" @change="setOriginFromChoice">
              <option value="" disabled>Choose a point</option>
              <option v-for="c in ORIGIN_CHOICES" :key="c.id" :value="c.id">{{ c.label }}</option>
            </select>
          </label>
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
          <div class="sec">Stock</div>
          <label class="field">
            <span class="lbl">Mode</span>
            <select v-model="stockMode">
              <option value="relative" :disabled="!session.summary?.hasModel">Relative size box</option>
              <option value="fixed">Fixed size box</option>
            </select>
          </label>

          <template v-if="stockMode === 'relative'">
            <div class="row3">
              <NumField label="Side" unit="mm" :step="0.1" :model-value="sideOffset" @update:modelValue="sideOffset = $event" />
              <NumField label="Top" unit="mm" :step="0.1" :model-value="topOffset" @update:modelValue="topOffset = $event" />
              <NumField label="Bottom" unit="mm" :step="0.1" :model-value="bottomOffset" @update:modelValue="bottomOffset = $event" />
            </div>
            <NumField label="Round up to" unit="mm" :step="0.1" :model-value="roundUp" @update:modelValue="roundUp = $event" />
            <div class="muted small">
              The box is the model's bounding box plus these offsets (side on each side in X and Y; top and bottom in Z). It follows the model when the model is updated. Zero is no offset.
            </div>
          </template>

          <template v-else>
            <div class="size-grid">
              <span class="muted small">Size</span>
              <span class="muted small">Model position</span>
              <span class="muted small">Offset</span>
              <template v-for="(a, i) in AXES" :key="'fixed' + a">
                <NumField
                  :label="SIZE_LABELS[i]"
                  unit="mm"
                  :step="0.1"
                  :model-value="stockSize[i]"
                  @update:modelValue="setAt(stockSize, i, $event)"
                />
                <label class="field">
                  <span class="lbl">Position</span>
                  <select :value="stockAnchor[i]" @change="setAnchor(i, $event)">
                    <option v-for="p in ANCHORS" :key="p.value" :value="p.value">{{ p.label }}</option>
                  </select>
                </label>
                <NumField
                  label="Offset"
                  unit="mm"
                  :step="0.1"
                  :model-value="stockOffset[i]"
                  @update:modelValue="setAt(stockOffset, i, $event)"
                />
              </template>
            </div>
            <div class="muted small">
              The box keeps this size. Its position is measured from the model's min, centre or max on each axis, plus the offset. It follows the model when the model is updated.
            </div>
          </template>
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
.size-grid { display: grid; grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr) minmax(0, 0.8fr); gap: 6px 10px; align-items: center; }
.size-grid :deep(.field) { display: flex; align-items: center; gap: 4px; min-width: 0; }
.size-grid :deep(.field input), .size-grid :deep(.field select) { flex: 1; min-width: 0; width: 100%; }
.size-grid :deep(.field .unit) { min-width: 0; }
.err-line { padding: 6px 14px; }
.greyed { opacity: 0.6; }
.greyed .trow { display: flex; gap: 8px; align-items: baseline; }
</style>
