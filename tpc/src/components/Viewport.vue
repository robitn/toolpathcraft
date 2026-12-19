<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { decodeMesh } from "../meshCodec";
import { session } from "../session";
import { useBrowserStore } from "../browser";
import { clickFace, highlighted, picking } from "../picking";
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
  scn.setPicking(picking.enabled, picking.enabled ? (face) => void clickFace(face) : null);
  scn.setHighlight(highlighted());
  scn.setToolpaths(drawnLayers.value);
  scn.setCursor(cursor.value);
  scn.setStock(stockBoxes());
});

// The origin triad of the focused setup (spec 8.9): drawn at its origin while its browser row has focus.
function focusedOrigin(): Vec3 | null {
  const s = (session.summary?.setups ?? []).find((x) => x.id === browser.focusedSetupId);
  return s ? s.origin : null;
}

watch(
  () => [browser.focusedSetupId, session.summary],
  () => scn?.setOriginTriad(focusedOrigin()),
  { deep: true },
);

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
});

// Picking (spec 8.4, D-81): while the card's Geometry tab is open, the face under the pointer
// highlights, and a click picks it. The picks themselves are staged in picking.ts.
watch(
  () => picking.enabled,
  (on) => scn?.setPicking(on, on ? (face) => void clickFace(face) : null),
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
