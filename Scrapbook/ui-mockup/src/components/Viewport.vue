<script setup>
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { createScene } from '../scene.js';
import { store, locked, selectedOp, selectedPath, visiblePaths, toolById, viewReq } from '../state.js';
import OperationCard from './OperationCard.vue';
import ViewCube from './ViewCube.vue';
import ViewportBar from './ViewportBar.vue';

const host = ref(null);
const cube = ref({ az: 0, el: 0 });
const projection = ref('persp');
let scn = null;
let offChange = null;

onMounted(() => {
  scn = createScene(host.value);
  offChange = scn.onChange((a) => { cube.value = a; });
  scn.setPaths(visiblePaths.value);
  scn.setPos(store.play.pos);
  cube.value = scn.angles();
});

onBeforeUnmount(() => {
  offChange?.();
  scn?.dispose();
});

watch(visiblePaths, (list) => scn?.setPaths(list));
watch(selectedPath, () => { store.play.pos = 0; });
watch(() => store.play.pos, (i) => scn?.setPos(i));
watch(() => viewReq.n, () => scn?.setView(viewReq.name));

function pick(dir) { scn?.setViewDir(dir); }
function setProjection(p) { projection.value = p; scn?.setProjection(p); }
</script>

<template>
  <div class="viewport">
    <div ref="host" class="canvas-host"></div>

    <div class="vp-top-left">
      <span class="chip">
        <template v-if="selectedOp">
          Showing toolpath: {{ selectedOp.id }} {{ selectedOp.name }} ({{ toolById(selectedOp.toolId)?.name }})
        </template>
        <template v-else>No operation selected</template>
      </span>
      <span class="chip muted-chip">Stock: outline only. Material removal is S2 (D-36).</span>
    </div>

    <ViewportBar
      @mode="(m) => scn?.setMode(m)"
      @fit="scn?.fit()"
      @display="(k, on) => scn?.setDisplay(k, on)"
    />

    <ViewCube :az="cube.az" :el="cube.el" :projection="projection" class="vp-cube" @pick="pick" @orbit="(a, e) => scn?.orbitBy(a, e)" @drag="(a, e) => scn?.orbitNow(a, e)" @home="scn?.setView('iso')" @projection="setProjection" />

    <div v-if="locked" class="lock-note">
      Browser locked while the operation card is open.
      Orbit, pan, zoom and View Cube still work.
    </div>

    <OperationCard v-if="store.card" />
  </div>
</template>
