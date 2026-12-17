<script setup lang="ts">
// Setup > Machine (spec 7.2, D-65). Choosing a machine copies its library profile into the project,
// so the project's limits (the spindle speed, for one) travel with the file. Nothing is copied until OK,
// and OK copies even the project's current machine, so a changed library profile reaches the project.
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { getMachineProfile, listMachineProfiles } from "../library";
import type { MachineProfile, ProfileEntry } from "../library";
import { notify, session, setMachine } from "../session";
import { useManagersStore } from "../managers";

const managers = useManagersStore();
const entries = ref<ProfileEntry[]>([]);
const chosen = ref<string>(session.summary?.machineProfile ?? "");
const profile = ref<MachineProfile | null>(null);
const loadError = ref("");
const error = ref("");
const busy = ref(false);

const current = computed(() => session.summary?.machineProfile ?? "");

// The chosen profile's limits, as the project will hold them.
watch(
  chosen,
  async (id) => {
    profile.value = null;
    if (!id) return;
    try {
      profile.value = await getMachineProfile(id);
      loadError.value = "";
    } catch (err) {
      loadError.value = String(err);
    }
  },
  { immediate: true },
);

onMounted(async () => {
  window.addEventListener("keydown", onKey);
  try {
    entries.value = await listMachineProfiles();
  } catch (err) {
    loadError.value = String(err);
  }
});
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));

// Escape is Cancel, as in the managers.
function onKey(e: KeyboardEvent) {
  if (e.key === "Escape" && !busy.value) managers.closeManager();
}

function limit(value: number | null | undefined, unit: string): string {
  return value === null || value === undefined ? "no limit" : `${value} ${unit}`;
}

async function ok() {
  if (!chosen.value || busy.value) return;
  // OK always copies the profile as it is in the library now, even when it is the project's machine already.
  busy.value = true;
  const refusal = await setMachine(chosen.value);
  busy.value = false;
  if (refusal) {
    error.value = refusal;
    return;
  }
  notify(`Machine set to ${chosen.value}. Its limits are now in the project.`);
  managers.closeManager();
}
</script>

<template>
  <div class="modal-back">
    <div class="dialog" role="dialog" aria-label="Choose machine">
      <header class="dlg-head">
        <strong>Machine</strong>
        <span class="muted small">Its limits are copied into this project</span>
        <span class="spacer" />
        <button class="ghost" aria-label="Close" :disabled="busy" @click="managers.closeManager">✕</button>
      </header>

      <div class="machine-body">
        <div v-if="!entries.length && !loadError" class="muted small">
          No machine profiles in the library. Add one in the Machine manager.
        </div>
        <ul v-else class="machine-list">
          <li v-for="e in entries" :key="e.id">
            <label :class="{ sel: chosen === e.id, bad: !!e.error }">
              <input v-model="chosen" type="radio" name="machine" :value="e.id" :disabled="!!e.error" />
              <span>{{ e.name || e.id }}</span>
              <span class="muted small">{{ e.id }}</span>
              <span v-if="e.id === current" class="tag">in this project</span>
              <span v-if="e.error" class="errors">{{ e.error }}</span>
            </label>
          </li>
        </ul>

        <dl v-if="profile" class="limits">
          <dt>Spindle maximum</dt><dd>{{ limit(profile.max_spindle_rpm, "rpm") }}</dd>
          <dt>Feed maximum</dt><dd>{{ limit(profile.max_feed_mm_min, "mm/min") }}</dd>
          <dt>Clearance</dt><dd>{{ limit(profile.clearance_z, "mm") }}</dd>
          <dt>Dialect</dt><dd>{{ profile.dialect }}</dd>
          <dt>Strategies</dt><dd>{{ profile.allowed_strategies.join(", ") || "none" }}</dd>
        </dl>
        <div v-if="loadError" class="errors">{{ loadError }}</div>
        <div v-if="error" class="errors">{{ error }}</div>
      </div>

      <footer class="dlg-foot">
        <span class="spacer" />
        <button :disabled="busy" @click="managers.closeManager">Cancel</button>
        <button class="primary" :disabled="busy || !chosen || !!loadError" @click="ok">OK</button>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.machine-body { padding: 10px 14px; display: grid; gap: 10px; max-height: 60vh; overflow: auto; min-width: 460px; }
.machine-list { list-style: none; margin: 0; padding: 0; display: grid; gap: 4px; }
.machine-list label { display: flex; gap: 8px; align-items: baseline; padding: 4px 6px; border-radius: 4px; cursor: pointer; flex-wrap: wrap; }
.machine-list label.sel { background: rgba(94, 200, 255, .12); }
.machine-list label.bad { opacity: .6; }
.machine-list .errors { padding: 0; }
.tag { font-size: 11px; color: var(--accent, #5ec8ff); }
.limits { display: grid; grid-template-columns: max-content 1fr; gap: 4px 12px; margin: 0; font-size: 12px; }
.limits dt { color: var(--muted, #8b95a1); }
.limits dd { margin: 0; }
</style>
