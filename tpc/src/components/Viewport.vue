<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { decodeMesh } from "../meshCodec";
import { session } from "../session";
import { useBrowserStore } from "../browser";
import { clickEdge, highlighted, loadEdges, picking } from "../picking";
import { cursor } from "../playback";
import { drawnLayers } from "../toolpaths";
import { createScene, type Angles, type DisplayKey, type NavMode, type Projection, type StockBox, type Vec3, type ViewportScene } from "../viewport/scene";
import ViewCube from "./ViewCube.vue";
import ViewportBar from "./ViewportBar.vue";

// The viewport shows the open project's model (get_model_mesh, spec 8.3). It reloads whenever
// the session changes, so Update model and Undo show the model that is now in the project.
const host = ref<HTMLDivElement | null>(null);
const cube = ref<Angles>({ az: 0, el: 0 });
const projection = ref<Projection>("persp");
const notice = ref("");
let scn: ViewportScene | null = null;
let offChange: (() => void) | null = null;
const browser = useBrowserStore();

async function loadModel() {
  if (!scn) return;
  if (!session.summary) {
    scn.setMesh(null);
    notice.value = "No project open";
    return;
  }
  if (!session.summary.hasModel) {
    // An empty project (D-68) has no model to show yet.
    scn.setMesh(null);
    notice.value = "No model yet. Import a STEP file.";
    return;
  }
  try {
    const buffer = await invoke<ArrayBuffer>("get_model_mesh");
    // The viewport may have unmounted while the mesh was on its way.
    if (!scn) return;
    scn.setMesh(decodeMesh(buffer));
    notice.value = "";
  } catch (err) {
    if (!scn) return;
    scn.setMesh(null);
    notice.value = String(err);
  }
}

onMounted(() => {
  scn = createScene(host.value!);
  offChange = scn.onChange((a) => {
    cube.value = a;
  });
  cube.value = scn.angles();
  void loadModel();
  scn.setEdges(picking.edges);
  scn.setPicking(picking.enabled, picking.enabled ? (id) => void clickEdge(id) : null);
  scn.setHighlight(highlighted());
  scn.setToolpaths(drawnLayers.value);
  scn.setCursor(cursor.value);
  scn.setStock(stockBoxes());
});

// Each setup's stock box, in model mm (spec 8.9). A box is hidden while its browser row is not focused.
function stockBoxes(): StockBox[] {
  return (session.summary?.setups ?? []).map((s) => ({
    min: s.stockMin,
    max: s.stockMax,
    visible: !browser.stockHidden.includes(s.id),
  }));
}

watch(
  () => browser.stockHidden.slice(),
  () => scn?.setStock(stockBoxes()),
);

onBeforeUnmount(() => {
  offChange?.();
  scn?.dispose();
  scn = null;
});

watch(() => session.summary, () => {
  void loadModel();
  scn?.setStock(stockBoxes());
  // The edges belong to the model that is open. They are read again while picking is on.
  picking.edges = [];
  if (picking.enabled) void loadEdges();
});

// Picking (spec 8.4, D-63): the edges show while the card's Geometry tab is open. A click on a
// visible edge picks it. The picks themselves are staged in picking.ts.
watch(
  () => picking.enabled,
  async (on) => {
    scn?.setPicking(on, on ? (id) => void clickEdge(id) : null);
    if (on && picking.edges.length === 0) await loadEdges();
  },
);
watch(
  () => picking.edges,
  (edges) => scn?.setEdges(edges),
);
watch(highlighted, (h) => scn?.setHighlight(h), { deep: true });

// Toolpaths (spec 8.2): the drawn operations, and the playback cursor on the selected path.
watch(drawnLayers, (layers) => scn?.setToolpaths(layers));
watch(cursor, (p) => scn?.setCursor(p));

function pick(dir: Vec3) {
  scn?.setViewDir(dir);
}
function setProjection(p: Projection) {
  projection.value = p;
  scn?.setProjection(p);
}
function setMode(m: NavMode) {
  scn?.setMode(m);
}
function setDisplay(k: DisplayKey, on: boolean) {
  scn?.setDisplay(k, on);
}
function home() {
  scn?.setView("iso");
}
</script>

<template>
  <div class="viewport">
    <div ref="host" class="canvas-host"></div>

    <div v-if="notice" class="vp-top-left">
      <span class="chip">{{ notice }}</span>
    </div>

    <ViewportBar @mode="setMode" @fit="scn?.fit()" @display="setDisplay" />

    <ViewCube
      :az="cube.az"
      :el="cube.el"
      :projection="projection"
      class="vp-cube"
      @pick="pick"
      @orbit="(a, e) => scn?.orbitBy(a, e)"
      @drag="(a, e) => scn?.orbitNow(a, e)"
      @home="home"
      @projection="setProjection"
    />
  </div>
</template>
