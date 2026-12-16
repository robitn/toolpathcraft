<script setup lang="ts">
// Navigation cube (spec 8.9). A small separate WebGL scene draws a chamfered cube: 6 faces,
// 12 edge facets and 8 corner facets (26 views). The cube turns with the main camera. Click a
// facet to rotate the view to it. Around the cube: step arrows (orbit), quarter-turn arrows,
// Home. ISO | PER switches the projection. Ported from the mockup's ViewCube.vue.
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import * as THREE from "three";
import type { Projection, Vec3 } from "../viewport/scene";

const props = withDefaults(
  defineProps<{
    az?: number;
    el?: number;
    projection?: Projection; // 'persp' (PER) | 'ortho' (ISO)
  }>(),
  { az: 0, el: 0, projection: "persp" },
);

const emit = defineEmits<{
  pick: [dir: Vec3];
  orbit: [dAz: number, dEl: number];
  drag: [dAz: number, dEl: number];
  home: [];
  projection: [kind: Projection];
}>();

const DRAG_DEG_PER_PX = 0.6; // drag sensitivity
const STEP = 15; // degrees per arrow click
const SIZE = 132; // canvas size in px
const BEVEL = 0.3; // chamfer width as a fraction of the cube half size
const canvas = ref<HTMLCanvasElement | null>(null);

// ---- arrow ring (SVG) ----------------------------------------------------------
const C = 95; // ring centre in the 190 px box
function arc(deg1: number, deg2: number, r = 76) {
  const p = (d: number): [number, number] => [C + r * Math.cos((d * Math.PI) / 180), C - r * Math.sin((d * Math.PI) / 180)];
  const [x1, y1] = p(deg1);
  const [x2, y2] = p(deg2);
  const sweep = deg2 > deg1 ? 0 : 1;
  // arrow head at the end point, pointing along the travel direction
  const t = ((deg2 + (deg2 > deg1 ? 90 : -90)) * Math.PI) / 180;
  const tx = Math.cos(t);
  const ty = -Math.sin(t);
  const hx = x2 + tx * 13;
  const hy = y2 + ty * 13;
  const nx = -ty;
  const ny = tx;
  return {
    d: `M ${x1.toFixed(1)} ${y1.toFixed(1)} A ${r} ${r} 0 0 ${sweep} ${x2.toFixed(1)} ${y2.toFixed(1)}`,
    head: `${(x2 + nx * 8).toFixed(1)},${(y2 + ny * 8).toFixed(1)} ${hx.toFixed(1)},${hy.toFixed(1)} ${(x2 - nx * 8).toFixed(1)},${(y2 - ny * 8).toFixed(1)}`,
  };
}
const arcLeft = arc(124, 150);
const arcRight = arc(56, 30);

// ---- 3D cube -------------------------------------------------------------------
interface Facet {
  mesh: THREE.Mesh;
  dir: Vec3;
  name: string;
  base: number;
}
interface Disposable {
  dispose: () => void;
}

let renderer: THREE.WebGLRenderer | null = null;
let scene: THREE.Scene;
let camera: THREE.PerspectiveCamera;
let group: THREE.Group;
let raycaster: THREE.Raycaster;
const facets: Facet[] = [];
let hovered: Facet | null = null;
let raf = 0;
const disposables: Disposable[] = [];

const COL = { face: 0x56657a, edge: 0x3f4b5c, corner: 0x333d4b, hot: 0x5ec8ff };

function nameOf(d: number[]): string {
  const parts: string[] = [];
  if (d[2]) parts.push(d[2] > 0 ? "Top" : "Bottom");
  if (d[1]) parts.push(d[1] > 0 ? "Back" : "Front");
  if (d[0]) parts.push(d[0] > 0 ? "Right" : "Left");
  return parts.join(" · ");
}

// Vertices of the chamfered facet for one of the 26 directions. Cube half size 1, bevel b.
function polygonFor(d: number[], b: number): number[][] {
  const k = 1 - b;
  const axes = [0, 1, 2].filter((i) => d[i] !== 0);
  if (axes.length === 1) {
    const [a] = axes;
    const o = [0, 1, 2].filter((i) => i !== a);
    return [[1, 1], [-1, 1], [-1, -1], [1, -1]].map(([u, v]) => {
      const p = [0, 0, 0];
      p[a] = d[a];
      p[o[0]] = u * k;
      p[o[1]] = v * k;
      return p;
    });
  }
  if (axes.length === 2) {
    const [a, c] = axes;
    const t = [0, 1, 2].find((i) => i !== a && i !== c)!;
    const mk = (av: number, cv: number, tv: number) => {
      const p = [0, 0, 0];
      p[a] = d[a] * av;
      p[c] = d[c] * cv;
      p[t] = tv;
      return p;
    };
    return [mk(1, k, k), mk(1, k, -k), mk(k, 1, -k), mk(k, 1, k)];
  }
  const mk = (x: number, y: number, z: number) => [d[0] * x, d[1] * y, d[2] * z];
  return [mk(1, k, k), mk(k, 1, k), mk(k, k, 1)];
}

function labelTexture(text: string): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = 128;
  c.height = 128;
  const g = c.getContext("2d")!;
  g.fillStyle = "#e6ebf2";
  g.font = '700 28px -apple-system, "SF Pro Text", "Segoe UI", sans-serif';
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.fillText(text, 64, 66);
  const tex = new THREE.CanvasTexture(c);
  tex.anisotropy = 4;
  return tex;
}

function build() {
  const el = canvas.value;
  if (!el) return;
  scene = new THREE.Scene();
  camera = new THREE.PerspectiveCamera(30, 1, 0.1, 50);
  camera.position.set(0, 0, 7.5);
  scene.add(new THREE.AmbientLight(0xffffff, 0.8));
  const key = new THREE.DirectionalLight(0xffffff, 0.9);
  key.position.set(-2, 3, 5);
  scene.add(key);

  group = new THREE.Group();
  scene.add(group);
  const lineMat = new THREE.LineBasicMaterial({ color: 0x8b98a9 });
  disposables.push(lineMat);

  for (const x of [-1, 0, 1]) for (const y of [-1, 0, 1]) for (const z of [-1, 0, 1]) {
    if (!x && !y && !z) continue;
    const d = [x, y, z];
    const poly = polygonFor(d, BEVEL);
    const pos = new Float32Array(poly.flat());
    const idx = poly.length === 4 ? [0, 1, 2, 0, 2, 3] : [0, 1, 2];
    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    geo.setIndex(idx);
    geo.computeVertexNormals();
    const kind = [x, y, z].filter(Boolean).length;
    const mat = new THREE.MeshLambertMaterial({
      color: kind === 1 ? COL.face : kind === 2 ? COL.edge : COL.corner,
      side: THREE.DoubleSide,
    });
    const mesh = new THREE.Mesh(geo, mat);
    group.add(mesh);
    const outline = new THREE.LineLoop(
      new THREE.BufferGeometry().setFromPoints(poly.map((p) => new THREE.Vector3(...p))),
      lineMat,
    );
    group.add(outline);
    disposables.push(geo, mat, outline.geometry);
    const dir: Vec3 = [x, y, z];
    facets.push({ mesh, dir, name: nameOf(d), base: mat.color.getHex() });

    if (kind === 1) {
      // Face label, upright when the cube is viewed from the front. Basis: right = up x normal.
      const n = new THREE.Vector3(...dir);
      const up = d[2] ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(0, 0, 1);
      const right = new THREE.Vector3().crossVectors(up, n);
      const tex = labelTexture(nameOf(d).toUpperCase());
      const lmat = new THREE.MeshBasicMaterial({ map: tex, transparent: true, depthWrite: false });
      const plane = new THREE.Mesh(new THREE.PlaneGeometry(1.5, 1.5), lmat);
      plane.matrix.makeBasis(right, up, n).setPosition(n.clone().multiplyScalar(1.004));
      plane.matrixAutoUpdate = false;
      plane.raycast = () => {};
      group.add(plane);
      disposables.push(tex, lmat, plane.geometry);
    }
  }

  // Axis triad at the lower front-left corner: X red, Y green, Z blue.
  const o = new THREE.Vector3(-1.12, -1.12, -1.12);
  const triad: [Vec3, number][] = [
    [[1, 0, 0], 0xf87171],
    [[0, 1, 0], 0x4ade80],
    [[0, 0, 1], 0x60a5fa],
  ];
  for (const [v, c] of triad) {
    const m = new THREE.LineBasicMaterial({ color: c });
    const g = new THREE.BufferGeometry().setFromPoints([o, o.clone().add(new THREE.Vector3(...v).multiplyScalar(1.6))]);
    group.add(new THREE.Line(g, m));
    disposables.push(m, g);
  }

  raycaster = new THREE.Raycaster();
  renderer = new THREE.WebGLRenderer({ canvas: el, antialias: true, alpha: true });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
  renderer.setSize(SIZE, SIZE, false);
}

// The cube shows the world as the main camera sees it: rotate the group by the inverse camera rotation.
function orient() {
  if (!group) return;
  const az = (props.az * Math.PI) / 180;
  const el = (props.el * Math.PI) / 180;
  const d = new THREE.Vector3(Math.sin(az) * Math.cos(el), -Math.cos(az) * Math.cos(el), Math.sin(el)); // camera direction
  const right = new THREE.Vector3(0, 0, 1).cross(d).normalize(); // camera right
  if (right.lengthSq() < 1e-6) right.set(1, 0, 0);
  const up = new THREE.Vector3().crossVectors(d, right);
  group.quaternion.setFromRotationMatrix(new THREE.Matrix4().makeBasis(right, up, d).transpose());
}

function render() {
  raf = 0;
  if (!renderer) return;
  facets.forEach((f) => (f.mesh.material as THREE.MeshLambertMaterial).color.setHex(f === hovered ? COL.hot : f.base));
  renderer.render(scene, camera);
}
function requestRender() {
  if (!raf) raf = requestAnimationFrame(render);
}

function pick(e: PointerEvent): Facet | null {
  const el = canvas.value;
  if (!el) return null;
  const r = el.getBoundingClientRect();
  raycaster.setFromCamera(
    new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1),
    camera,
  );
  const hit = raycaster.intersectObjects(
    facets.map((f) => f.mesh),
    false,
  )[0];
  return hit ? facets.find((f) => f.mesh === hit.object) ?? null : null;
}

// Drag the cube to orbit the view. A drag of more than 3 px is not a click.
let drag: { x: number; y: number; moved: boolean } | null = null;
let dragged = false;
function onDown(e: PointerEvent) {
  if (e.button !== 0 || !canvas.value) return;
  drag = { x: e.clientX, y: e.clientY, moved: false };
  canvas.value.setPointerCapture(e.pointerId);
}
function onUp(e: PointerEvent) {
  if (!drag || !canvas.value) return;
  dragged = drag.moved;
  drag = null;
  canvas.value.releasePointerCapture?.(e.pointerId);
  canvas.value.style.cursor = hovered ? "pointer" : "default";
}
function onMove(e: PointerEvent) {
  const el = canvas.value;
  if (!el) return;
  if (drag) {
    const dx = e.clientX - drag.x;
    const dy = e.clientY - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < 3) return;
    drag.moved = true;
    drag.x = e.clientX;
    drag.y = e.clientY;
    if (hovered) {
      hovered = null;
      requestRender();
    }
    el.style.cursor = "grabbing";
    el.title = "";
    // The model turns with the pointer: drag right turns it right, drag down tips its top toward you.
    emit("drag", -dx * DRAG_DEG_PER_PX, dy * DRAG_DEG_PER_PX);
    return;
  }
  const f = pick(e);
  if (f !== hovered) {
    hovered = f;
    el.style.cursor = f ? "pointer" : "default";
    el.title = f ? `View from ${f.name}` : "";
    requestRender();
  }
}
function onLeave() {
  if (hovered) {
    hovered = null;
    requestRender();
  }
}
function onClick(e: MouseEvent) {
  if (dragged) {
    dragged = false;
    return;
  }
  const f = pick(e as PointerEvent);
  if (f) emit("pick", f.dir);
}

onMounted(() => {
  build();
  orient();
  requestRender();
});
onBeforeUnmount(() => {
  cancelAnimationFrame(raf);
  disposables.forEach((x) => x.dispose());
  renderer?.dispose();
  renderer = null;
});
watch(
  () => [props.az, props.el],
  () => {
    orient();
    requestRender();
  },
);
</script>

<template>
  <div class="viewcube">
    <div class="nav-ring">
      <canvas
        ref="canvas"
        class="nav-canvas"
        :width="SIZE"
        :height="SIZE"
        @pointerdown="onDown"
        @pointerup="onUp"
        @pointercancel="onUp"
        @pointermove="onMove"
        @pointerleave="onLeave"
        @click="onClick"
      ></canvas>

      <svg class="nav-svg" viewBox="0 0 190 190" width="190" height="190" aria-label="View navigation">
        <!-- quarter-turn arrows: the model turns in the arrow's direction -->
        <g class="nav-btn" role="button" tabindex="0" aria-label="Turn the view left 90 degrees" @click="emit('orbit', 90, 0)">
          <title>Turn left 90°</title>
          <path class="hit" :d="arcLeft.d" />
          <path class="arc" :d="arcLeft.d" />
          <polygon class="head" :points="arcLeft.head" />
        </g>
        <g class="nav-btn" role="button" tabindex="0" aria-label="Turn the view right 90 degrees" @click="emit('orbit', -90, 0)">
          <title>Turn right 90°</title>
          <path class="hit" :d="arcRight.d" />
          <path class="arc" :d="arcRight.d" />
          <polygon class="head" :points="arcRight.head" />
        </g>
        <!-- step arrows -->
        <g class="nav-btn" role="button" tabindex="0" aria-label="Tilt up" @click="emit('orbit', 0, -STEP)">
          <title>Tilt up {{ STEP }}°</title>
          <rect class="hit" x="70" y="2" width="50" height="30" />
          <polygon class="tri" points="95,6 115,28 75,28" />
        </g>
        <g class="nav-btn" role="button" tabindex="0" aria-label="Tilt down" @click="emit('orbit', 0, STEP)">
          <title>Tilt down {{ STEP }}°</title>
          <rect class="hit" x="70" y="158" width="50" height="30" />
          <polygon class="tri" points="95,184 115,162 75,162" />
        </g>
        <g class="nav-btn" role="button" tabindex="0" aria-label="Turn left" @click="emit('orbit', STEP, 0)">
          <title>Turn left {{ STEP }}°</title>
          <rect class="hit" x="2" y="70" width="30" height="50" />
          <polygon class="tri" points="6,95 28,75 28,115" />
        </g>
        <g class="nav-btn" role="button" tabindex="0" aria-label="Turn right" @click="emit('orbit', -STEP, 0)">
          <title>Turn right {{ STEP }}°</title>
          <rect class="hit" x="158" y="70" width="30" height="50" />
          <polygon class="tri" points="184,95 162,75 162,115" />
        </g>
        <!-- home -->
        <g class="nav-btn" role="button" tabindex="0" aria-label="Home view" @click="emit('home')">
          <title>Home (isometric view)</title>
          <rect class="hit" x="2" y="2" width="34" height="34" />
          <path class="home" d="M6 20 L19 7 L32 20 M10 17 V31 H17 V23 H21 V31 H28 V17" />
        </g>
      </svg>
    </div>

    <div class="proj" role="group" aria-label="Projection">
      <button :class="{ on: projection === 'ortho' }" title="Isometric (orthographic) projection" @click="emit('projection', 'ortho')">ISO</button>
      <button :class="{ on: projection === 'persp' }" title="Perspective projection" @click="emit('projection', 'persp')">PER</button>
    </div>
  </div>
</template>
