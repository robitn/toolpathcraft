<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref, shallowRef } from "vue";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { invoke } from "@tauri-apps/api/core";
import { decodeMesh } from "./meshCodec";

// M0 spike: one mesh from the Rust side, drawn with Three.js.
// Expected bounds of the M0 test part (mm): block -30..30 x -20..20 x 0..20, boss top at z = 30.
const EXPECTED_MIN = [-30, -20, 0];
const EXPECTED_MAX = [30, 20, 30];

const canvasHost = ref<HTMLDivElement | null>(null);
const status = ref("loading mesh…");
const checks = ref<{ label: string; pass: boolean; detail: string }[]>([]);
const stats = shallowRef<{ vertices: number; triangles: number } | null>(null);

let renderer: THREE.WebGLRenderer | null = null;
let controls: OrbitControls | null = null;
let frame = 0;

function runChecks(positions: Float32Array, indexCount: number, vertexCount: number) {
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < positions.length; i += 3) {
    for (let k = 0; k < 3; k++) {
      min[k] = Math.min(min[k], positions[i + k]);
      max[k] = Math.max(max[k], positions[i + k]);
    }
  }
  const tol = 1e-3;
  const boundsOk = [0, 1, 2].every(
    (k) => Math.abs(min[k] - EXPECTED_MIN[k]) < tol && Math.abs(max[k] - EXPECTED_MAX[k]) < tol,
  );
  checks.value = [
    {
      label: "bounds match the expected box",
      pass: boundsOk,
      detail: `min ${min.map((v) => v.toFixed(3)).join(", ")} · max ${max.map((v) => v.toFixed(3)).join(", ")}`,
    },
    {
      label: "index count is a multiple of 3",
      pass: indexCount % 3 === 0 && indexCount > 0,
      detail: `${indexCount} indices`,
    },
    {
      label: "vertex count is non-zero",
      pass: vertexCount > 0,
      detail: `${vertexCount} vertices`,
    },
  ];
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
  scene.add(new THREE.AmbientLight(0xffffff, 0.5));
  const key = new THREE.DirectionalLight(0xffffff, 0.9);
  key.position.set(60, -40, 120);
  scene.add(key);

  controls = new OrbitControls(camera, renderer.domElement);
  controls.target.set(0, 0, 12);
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
    const buffer = await invoke<ArrayBuffer>("get_test_mesh");
    const mesh = decodeMesh(buffer);
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute("position", new THREE.BufferAttribute(mesh.positions, 3));
    geometry.setAttribute("normal", new THREE.BufferAttribute(mesh.normals, 3));
    geometry.setIndex(new THREE.BufferAttribute(mesh.indices, 1));
    const material = new THREE.MeshStandardMaterial({ color: 0x88c0d0, metalness: 0.1, roughness: 0.6 });
    scene.add(new THREE.Mesh(geometry, material));

    stats.value = { vertices: mesh.vertexCount, triangles: mesh.indexCount / 3 };
    runChecks(mesh.positions, mesh.indexCount, mesh.vertexCount);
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
      <span class="title">ToolpathCraft · M0 spike</span>
      <span class="status" :class="status === 'PASS' ? 'ok' : status === 'FAIL' ? 'bad' : ''">{{ status }}</span>
    </header>
    <div class="viewport" ref="canvasHost"></div>
    <footer class="checks">
      <div v-for="c in checks" :key="c.label" :class="c.pass ? 'ok' : 'bad'">
        {{ c.pass ? "✔" : "✘" }} {{ c.label }} — {{ c.detail }}
      </div>
      <div v-if="stats">{{ stats.vertices }} vertices · {{ stats.triangles }} triangles</div>
    </footer>
  </div>
</template>

<style>
html, body, #app { margin: 0; height: 100%; background: #2e3440; color: #d8dee9; font-family: -apple-system, system-ui, sans-serif; font-size: 13px; }
.shell { display: flex; flex-direction: column; height: 100vh; }
.bar { display: flex; justify-content: space-between; padding: 6px 12px; background: #242933; border-bottom: 1px solid #3b4252; }
.status.ok, .ok { color: #a3be8c; }
.status.bad, .bad { color: #bf616a; }
.viewport { flex: 1; min-height: 0; }
.viewport canvas { display: block; width: 100%; height: 100%; }
.checks { padding: 6px 12px; background: #242933; border-top: 1px solid #3b4252; font-family: ui-monospace, Menlo, monospace; }
</style>
