<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { decodeMesh } from "../meshCodec";
import { session } from "../session";
import { createScene, type Angles, type DisplayKey, type NavMode, type Projection, type Vec3, type ViewportScene } from "../viewport/scene";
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

async function loadModel() {
  if (!scn) return;
  if (!session.summary) {
    scn.setMesh(null);
    notice.value = "No project open";
    return;
  }
  try {
    const buffer = await invoke<ArrayBuffer>("get_model_mesh");
    scn.setMesh(decodeMesh(buffer));
    notice.value = "";
  } catch (err) {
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
});

onBeforeUnmount(() => {
  offChange?.();
  scn?.dispose();
  scn = null;
});

watch(() => session.summary, () => void loadModel());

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
