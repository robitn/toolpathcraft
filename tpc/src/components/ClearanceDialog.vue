<script setup lang="ts">
// The clearance warning before Post (spec 8.5, D-78). Post needs one clearance Z for the whole
// program. Proceed posts every operation at the program clearance; the project keeps each
// operation's own value. Cancel posts nothing. Escape is Cancel.
import { computed, onBeforeUnmount, onMounted } from "vue";
import { cancelPost, clearancePrompt, proceedPost } from "../session";

const rows = computed(() => clearancePrompt.check?.warnings ?? []);
const programClearance = computed(() => clearancePrompt.check?.programClearance ?? 0);
const mm = (v: number) => `${Number(v.toFixed(3))} mm`;

function onKey(e: KeyboardEvent) {
  if (e.key === "Escape" && !clearancePrompt.busy) cancelPost();
}
onMounted(() => window.addEventListener("keydown", onKey));
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="modal-back">
    <div class="dialog clr-dialog" role="alertdialog" aria-modal="true" aria-label="Clearance Z">
      <header class="dlg-head">
        <strong>Clearance Z differs between operations</strong>
      </header>

      <div class="clr-body">
        <p class="small">
          Post uses one clearance Z for the whole program. Proceed posts every operation at
          <strong>{{ mm(programClearance) }}</strong>. The operations keep their own clearance in the project.
        </p>
        <table class="seg-table clr-table">
          <thead>
            <tr><th>Operation</th><th>Clearance</th><th>Setup default</th></tr>
          </thead>
          <tbody>
            <tr v-for="w in rows" :key="w.opId">
              <td>{{ w.opId }}<span v-if="w.name"> {{ w.name }}</span></td>
              <td>{{ mm(w.clearance) }}</td>
              <td>{{ mm(w.setupStandard) }}</td>
            </tr>
          </tbody>
        </table>
      </div>

      <footer class="dlg-foot">
        <span class="spacer" />
        <button :disabled="clearancePrompt.busy" @click="cancelPost">Cancel</button>
        <button class="primary" autofocus :disabled="clearancePrompt.busy" @click="proceedPost">Proceed</button>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.clr-dialog { width: min(560px, 94vw); height: auto; }
.clr-body { padding: 14px; display: grid; gap: 10px; }
.clr-table td, .clr-table th { text-align: left; }
</style>
