<script setup lang="ts">
// The Update model report (spec 4.6). It lists the checks for each operation, and nothing changes
// until Apply. Invalid operations are kept and marked; the model is updated either way.
import { computed, onBeforeUnmount, onMounted } from "vue";
import { applyUpdateModel, cancelUpdateModel, updateModel } from "../updateModel";

const ops = computed(() => updateModel.preview?.operations ?? []);
const failing = computed(() => ops.value.filter((o) => !o.valid).length);
const fileName = computed(() => (updateModel.path ?? "").split(/[\\/]/).pop() ?? "");

// Escape is Cancel, as in the managers. Apply is a click.
function onKey(e: KeyboardEvent) {
  if (e.key === "Escape" && !updateModel.busy) cancelUpdateModel();
}
onMounted(() => window.addEventListener("keydown", onKey));
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="modal-back">
    <div class="dialog" role="dialog" aria-label="Update model report">
      <header class="dlg-head">
        <strong>Update model</strong>
        <span class="muted small">{{ fileName }}</span>
        <span class="spacer" />
        <button class="ghost" aria-label="Close" :disabled="updateModel.busy" @click="cancelUpdateModel">✕</button>
      </header>

      <div class="update-report">
        <div class="muted small">
          Frame shift {{ updateModel.preview?.frameShift.toFixed(3) }} mm. Nothing has changed yet.
        </div>
        <ul class="update-ops">
          <li v-for="o in ops" :key="o.opId" :class="{ bad: !o.valid }">
            <strong>{{ o.opId }}</strong>
            <span>{{ o.valid ? "passes" : "fails" }}</span>
            <ul v-if="o.failedChecks.length" class="errors">
              <li v-for="(c, i) in o.failedChecks" :key="'f' + i">{{ c }}</li>
            </ul>
            <ul v-if="o.flags.length" class="muted small">
              <li v-for="(f, i) in o.flags" :key="'w' + i">{{ f }}</li>
            </ul>
          </li>
        </ul>
      </div>

      <footer class="dlg-foot">
        <span class="muted small">
          {{ failing ? `${failing} of ${ops.length} operations fail. They stay in the project, marked invalid.` : "Every operation passes." }}
        </span>
        <span class="spacer" />
        <button :disabled="updateModel.busy" @click="cancelUpdateModel">Cancel</button>
        <button class="primary" :disabled="updateModel.busy" @click="applyUpdateModel">Apply</button>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.update-report { padding: 10px 14px; display: grid; gap: 8px; max-height: 60vh; overflow: auto; }
.update-ops { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
.update-ops li { display: grid; gap: 2px; }
.update-ops li.bad > span { color: var(--warn, #d08770); }
.update-ops ul { margin: 0; padding-left: 16px; }
</style>
