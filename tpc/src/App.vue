<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref, shallowRef } from "vue";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { invoke } from "@tauri-apps/api/core";
import { decodeToolpaths } from "./toolpathCodec";

// M1: the F1 program (spec 11.1), its toolpath drawn with Three.js, and the G-code.
// Expected bounds of the toolpath (mm): contour reaches x ±23 and y ±18, the drill
// points reach x ±26, the drill reaches z -8, and the clearance is z 25.
const EXPECTED_MIN = [-26, -18, -8];
const EXPECTED_MAX = [26, 18, 25];

const canvasHost = ref<HTMLDivElement | null>(null);
const status = ref("loading…");
const checks = ref<{ label: string; pass: boolean; detail: string }[]>([]);
const gcode = ref("");
const stats = shallowRef<{ cuts: number; rapids: number } | null>(null);

let renderer: THREE.WebGLRenderer | null = null;
let controls: OrbitControls | null = null;
let frame = 0;

function runChecks(cuts: Float32Array, rapids: Float32Array, cutCount: number, rapidCount: number, text: string) {
  // Bounds over every endpoint: cut and rapid positions, each as interleaved x, y, z.
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  for (const data of [cuts, rapids]) {
    for (let i = 0; i < data.length; i += 3) {
      for (let k = 0; k < 3; k++) {
        min[k] = Math.min(min[k], data[i + k]);
        max[k] = Math.max(max[k], data[i + k]);
      }
    }
  }
  const tol = 1e-3;
  const boundsOk = [0, 1, 2].every(
    (k) => Math.abs(min[k] - EXPECTED_MIN[k]) < tol && Math.abs(max[k] - EXPECTED_MAX[k]) < tol,
  );
  const m6 = (text.match(/M6/g) ?? []).length;
  checks.value = [
    {
      label: "G-code has two tool changes (T1, T2)",
      pass: m6 === 2 && text.includes("T1 M6") && text.includes("T2 M6"),
      detail: `${m6} M6 blocks`,
    },
    {
      label: "toolpath bounds match the F1 fixture",
      pass: boundsOk,
      detail: `min ${min.map((v) => v.toFixed(3)).join(", ")} · max ${max.map((v) => v.toFixed(3)).join(", ")}`,
    },
    {
      label: "cutting moves are drawn",
      pass: cutCount > 0,
      detail: `${cutCount} cut segments`,
    },
    {
      label: "rapid moves are drawn",
      pass: rapidCount > 0,
      detail: `${rapidCount} rapid segments`,
    },
  ];
}

function lineGeometry(data: Float32Array): THREE.BufferGeometry {
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.BufferAttribute(data, 3));
  return g;
}

onMounted(async () => {
  const host = canvasHost.value!;
  renderer = new THREE.WebGLRenderer({ antialias: true });
  renderer.setPixelRatio(window.devicePixelRatio);
  renderer.setClearColor(0x2e3440); // SolidCraft-inspired viewport background
  host.appendChild(renderer.domElement);

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(40, 1, 0.1, 5000);
  camera.position.set(90, -110, 80);
  camera.up.set(0, 0, 1); // Z is up
  controls = new OrbitControls(camera, renderer.domElement);
  controls.target.set(0, 0, 8);
  controls.update();

  const resize = () => {
    const w = host.clientWidth;
    const h = host.clientHeight;
    renderer!.setSize(w, h, false);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
  };
  window.addEventListener("resize", resize);
  resize();

  try {
    const [buffer, text] = await Promise.all([
      invoke<ArrayBuffer>("get_f1_toolpaths"),
      invoke<string>("get_f1_gcode"),
    ]);
    gcode.value = text;
    const tp = decodeToolpaths(buffer);
    const cutMat = new THREE.LineBasicMaterial({ color: 0x88c0d0 });
    const rapidMat = new THREE.LineBasicMaterial({ color: 0x4c566a });
    scene.add(new THREE.LineSegments(lineGeometry(tp.cuts), cutMat));
    scene.add(new THREE.LineSegments(lineGeometry(tp.rapids), rapidMat));
    stats.value = { cuts: tp.cutCount, rapids: tp.rapidCount };
    runChecks(tp.cuts, tp.rapids, tp.cutCount, tp.rapidCount, text);
    status.value = checks.value.every((c) => c.pass) ? "PASS" : "FAIL";
  } catch (err) {
    status.value = `error: ${String(err)}`;
  }

  const animate = () => {
    frame = requestAnimationFrame(animate);
    controls!.update();
    renderer!.render(scene, camera);
  };
  animate();
});

onBeforeUnmount(() => {
  cancelAnimationFrame(frame);
  controls?.dispose();
  renderer?.dispose();
});
</script>

<template>
  <div class="shell">
    <header class="bar">
      <span class="title">ToolpathCraft · M1 (F1)</span>
      <span class="status" :class="status === 'PASS' ? 'ok' : status === 'FAIL' ? 'bad' : ''">{{ status }}</span>
    </header>
    <div class="main">
      <div class="viewport" ref="canvasHost"></div>
      <aside class="gcode"><pre>{{ gcode }}</pre></aside>
    </div>
    <footer class="checks">
      <div v-for="c in checks" :key="c.label" :class="c.pass ? 'ok' : 'bad'">
        {{ c.pass ? "✔" : "✘" }} {{ c.label }} — {{ c.detail }}
      </div>
      <div v-if="stats">{{ stats.cuts }} cut segments · {{ stats.rapids }} rapid segments</div>
    </footer>
  </div>
</template>

<style>
html, body, #app { margin: 0; height: 100%; background: #2e3440; color: #d8dee9; font-family: -apple-system, system-ui, sans-serif; font-size: 13px; }
.shell { display: flex; flex-direction: column; height: 100vh; }
.bar { display: flex; justify-content: space-between; padding: 6px 12px; background: #242933; border-bottom: 1px solid #3b4252; }
.status.ok, .ok { color: #a3be8c; }
.status.bad, .bad { color: #bf616a; }
.main { flex: 1; min-height: 0; display: flex; }
.viewport { flex: 1; min-width: 0; }
.viewport canvas { display: block; width: 100%; height: 100%; }
.gcode { width: 320px; overflow: auto; background: #242933; border-left: 1px solid #3b4252; }
.gcode pre { margin: 0; padding: 8px 10px; font-family: ui-monospace, Menlo, monospace; font-size: 12px; line-height: 1.4; }
.checks { padding: 6px 12px; background: #242933; border-top: 1px solid #3b4252; font-family: ui-monospace, Menlo, monospace; }
</style>
