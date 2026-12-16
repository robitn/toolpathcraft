// Three.js viewport (spec 8.9). Z is up. Orbit, pan, zoom, view presets and projection.
// Ported from the mockup's scene.js. The part is the real display mesh from the open project
// (get_model_mesh). The stock outline and the toolpath layers wait for their data (Stock is S2
// in the mockup; toolpaths come with the browser tree and playback steps).
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { DecodedMesh } from "../meshCodec";

export type ViewName = "top" | "bottom" | "front" | "back" | "right" | "left" | "iso";
export type Projection = "persp" | "ortho";
export type NavMode = "orbit" | "pan" | "zoom";
export type DisplayKey = "grid" | "axes" | "part";
export type Vec3 = [number, number, number];
export interface Angles {
  az: number;
  el: number;
}

export interface ViewportScene {
  setMesh(mesh: DecodedMesh | null): void;
  setView(name: ViewName, now?: boolean): void;
  setViewDir(dir: Vec3, now?: boolean, keepTarget?: boolean): void;
  orbitBy(dAz: number, dEl: number): void;
  orbitNow(dAz: number, dEl: number): void;
  setProjection(kind: Projection): void;
  setMode(mode: NavMode): void;
  fit(): void;
  setDisplay(key: DisplayKey, on: boolean): void;
  onChange(fn: (a: Angles) => void): () => void;
  angles(): Angles;
  dispose(): void;
}

const VIEWS: Record<ViewName, Vec3> = {
  top: [0, 0, 1],
  bottom: [0, 0, -1],
  front: [0, -1, 0.12],
  back: [0, 1, 0.12],
  right: [1, 0, 0.12],
  left: [-1, 0, 0.12],
  iso: [1, -1, 0.85],
};

// Distance from the target that frames a part of the given radius (FOV 38 degrees).
const FRAME_RATIO = 3.5;
const MIN_DISTANCE = 60;

export function createScene(container: HTMLElement): ViewportScene {
  const renderer = new THREE.WebGLRenderer({ antialias: true });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
  container.appendChild(renderer.domElement);

  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x1d2228);

  const FOV = 38;
  const persp = new THREE.PerspectiveCamera(FOV, 1, 0.5, 5000);
  persp.up.set(0, 0, 1);
  const ortho = new THREE.OrthographicCamera(-1, 1, 1, -1, -5000, 5000);
  ortho.up.set(0, 0, 1);
  let camera: THREE.PerspectiveCamera | THREE.OrthographicCamera = persp;
  let orthoHalfH = 100; // half of the visible height at zoom 1

  const controls = new OrbitControls(camera, renderer.domElement);
  controls.enableDamping = true;

  scene.add(new THREE.AmbientLight(0xffffff, 0.75));
  const key = new THREE.DirectionalLight(0xffffff, 0.7);
  key.position.set(60, -40, 140);
  scene.add(key);

  // The frame follows the part. With no part, it is a unit frame at the origin.
  let center = new THREE.Vector3(0, 0, 0);
  let radius = 50;
  let minZ = 0;

  const grid = new THREE.Group();
  const axes = new THREE.Group();
  const partGroup = new THREE.Group();
  scene.add(grid, axes, partGroup);
  const displayOn: Record<DisplayKey, boolean> = { grid: true, axes: true, part: true };

  let partMesh: THREE.Mesh | null = null;

  function clearGroup(g: THREE.Group) {
    while (g.children.length) disposeObject(g.children.pop()!);
  }

  function frameObjects() {
    clearGroup(grid);
    clearGroup(axes);
    const size = Math.ceil(radius * 2.4 / 10) * 10;
    const gridHelper = new THREE.GridHelper(size, Math.max(4, Math.round(size / 5)), 0x3b4550, 0x29313a);
    gridHelper.rotation.x = Math.PI / 2; // lie on the XY plane (Z up)
    gridHelper.position.set(center.x, center.y, minZ);
    grid.add(gridHelper);

    const axesHelper = new THREE.AxesHelper(Math.max(10, radius * 0.25));
    axesHelper.position.set(center.x - radius, center.y - radius, minZ);
    axes.add(axesHelper);
    grid.visible = displayOn.grid;
    axes.visible = displayOn.axes;
  }

  function disposeObject(o: THREE.Object3D) {
    const obj = o as THREE.Object3D & { geometry?: THREE.BufferGeometry; material?: THREE.Material | THREE.Material[] };
    obj.geometry?.dispose();
    if (Array.isArray(obj.material)) obj.material.forEach((m) => m.dispose());
    else obj.material?.dispose();
  }

  function setMesh(mesh: DecodedMesh | null) {
    if (partMesh) {
      partGroup.remove(partMesh);
      disposeObject(partMesh);
      partMesh = null;
    }
    if (mesh && mesh.vertexCount > 0) {
      const geometry = new THREE.BufferGeometry();
      geometry.setAttribute("position", new THREE.BufferAttribute(mesh.positions, 3));
      geometry.setAttribute("normal", new THREE.BufferAttribute(mesh.normals, 3));
      geometry.setIndex(new THREE.BufferAttribute(mesh.indices, 1));
      geometry.computeBoundingBox();
      const box = geometry.boundingBox!;
      center = box.getCenter(new THREE.Vector3());
      radius = Math.max(box.getSize(new THREE.Vector3()).length() / 2, 1);
      minZ = box.min.z;
      partMesh = new THREE.Mesh(
        geometry,
        new THREE.MeshStandardMaterial({ color: 0x4f7a9a, roughness: 0.6, metalness: 0.05 }),
      );
      partMesh.visible = displayOn.part;
      partGroup.add(partMesh);
    } else {
      center = new THREE.Vector3(0, 0, 0);
      radius = 50;
      minZ = 0;
    }
    frameObjects();
    // Keep the viewing direction and frame the part.
    fit();
  }

  let anim: { start: number; dur: number; place: (f: number) => void } | null = null;

  // dir: world direction from the target to the camera. Animated unless `now`.
  function setViewDir(dir: Vec3, now = false, keepTarget = false) {
    const d1 = new THREE.Vector3(...dir).normalize();
    if (Math.abs(d1.x) < 1e-3 && Math.abs(d1.y) < 1e-3) {
      d1.y = -1e-3; // keep a defined 'up'
      d1.normalize();
    }
    const t = keepTarget ? controls.target.clone() : center.clone();
    const rel = camera.position.clone().sub(controls.target);
    const dist = rel.length() > 1 ? rel.length() : distance();
    const d0 = rel.lengthSq() > 1e-9 ? rel.clone().normalize() : d1.clone();
    const q = new THREE.Quaternion().setFromUnitVectors(d0, d1);
    const t0 = controls.target.clone();
    const place = (f: number) => {
      const qf = new THREE.Quaternion().slerp(q, f);
      const dirF = d0.clone().applyQuaternion(qf);
      const tg = t0.clone().lerp(t, f);
      controls.target.copy(tg);
      camera.position.copy(tg).addScaledVector(dirF, dist);
      camera.lookAt(tg);
      controls.update();
    };
    if (now) {
      anim = null;
      place(1);
      return;
    }
    anim = { start: performance.now(), dur: 280, place };
  }

  // Step the camera around the target by dAz / dEl degrees (azimuth about Z, elevation above XY).
  function orbitBy(dAz: number, dEl: number) {
    const a = angles();
    const az = ((a.az + dAz) * Math.PI) / 180;
    const el = (Math.max(-89, Math.min(89, a.el + dEl)) * Math.PI) / 180;
    setViewDir([Math.sin(az) * Math.cos(el), -Math.cos(az) * Math.cos(el), Math.sin(el)], false, true);
  }

  // Immediate orbit for dragging: no animation, the pan target is kept.
  function orbitNow(dAz: number, dEl: number) {
    const a = angles();
    const az = ((a.az + dAz) * Math.PI) / 180;
    const el = (Math.max(-89, Math.min(89, a.el + dEl)) * Math.PI) / 180;
    setViewDir([Math.sin(az) * Math.cos(el), -Math.cos(az) * Math.cos(el), Math.sin(el)], true, true);
  }

  function setView(name: ViewName, now = false) {
    setViewDir(VIEWS[name] ?? VIEWS.iso, now);
  }

  function distance(): number {
    return Math.max(MIN_DISTANCE, radius * FRAME_RATIO);
  }

  // 'persp' | 'ortho'. The visible size is kept the same at the target distance.
  function setProjection(kind: Projection) {
    const want = kind === "ortho" ? ortho : persp;
    if (want === camera) return;
    const rel = camera.position.clone().sub(controls.target);
    if (want === ortho) {
      orthoHalfH = rel.length() * Math.tan((FOV * Math.PI) / 360);
      ortho.zoom = 1;
    } else {
      rel.setLength(rel.length() / ortho.zoom);
    }
    want.position.copy(controls.target).add(rel);
    want.up.set(0, 0, 1);
    camera = want;
    // The typings accept only a perspective camera here. OrbitControls also drives the
    // orthographic one at runtime, as the mockup relies on.
    controls.object = camera as THREE.PerspectiveCamera;
    size();
    camera.lookAt(controls.target);
    controls.update();
    listeners.forEach((fn) => fn(angles()));
  }

  // Left-button mode. Right and middle buttons keep their defaults.
  function setMode(mode: NavMode) {
    const act = { orbit: THREE.MOUSE.ROTATE, pan: THREE.MOUSE.PAN, zoom: THREE.MOUSE.DOLLY }[mode];
    controls.mouseButtons.LEFT = act;
    controls.touches.ONE =
      mode === "pan" ? THREE.TOUCH.PAN : mode === "zoom" ? THREE.TOUCH.DOLLY_PAN : THREE.TOUCH.ROTATE;
  }

  // Re-centre on the part and reset the distance, keeping the current viewing direction.
  function fit() {
    const dir = camera.position.clone().sub(controls.target);
    if (dir.lengthSq() < 1e-9) dir.set(1, -1, 1);
    dir.normalize().multiplyScalar(distance());
    controls.target.copy(center);
    camera.position.copy(controls.target).add(dir);
    if (camera === ortho) ortho.zoom = 1;
    camera.lookAt(controls.target);
    controls.update();
  }

  function setDisplay(key: DisplayKey, on: boolean) {
    displayOn[key] = on;
    if (key === "grid") grid.visible = on;
    if (key === "axes") axes.visible = on;
    if (key === "part" && partMesh) partMesh.visible = on;
  }

  const listeners = new Set<(a: Angles) => void>();
  function onChange(fn: (a: Angles) => void) {
    listeners.add(fn);
    return () => {
      listeners.delete(fn);
    };
  }

  function angles(): Angles {
    const p = camera.position.clone().sub(controls.target);
    const az = (Math.atan2(p.x, -p.y) * 180) / Math.PI;
    const el = (Math.asin(p.z / p.length()) * 180) / Math.PI;
    return { az, el };
  }

  controls.addEventListener("change", () => listeners.forEach((fn) => fn(angles())));

  const size = () => {
    const w = container.clientWidth || 1;
    const h = container.clientHeight || 1;
    renderer.setSize(w, h);
    persp.aspect = w / h;
    persp.updateProjectionMatrix();
    ortho.left = -orthoHalfH * (w / h);
    ortho.right = orthoHalfH * (w / h);
    ortho.top = orthoHalfH;
    ortho.bottom = -orthoHalfH;
    ortho.updateProjectionMatrix();
  };
  const ro = new ResizeObserver(size);
  ro.observe(container);
  size();
  frameObjects();
  setView("iso", true);

  let raf = 0;
  const tick = () => {
    if (anim) {
      const f = Math.min(1, (performance.now() - anim.start) / anim.dur);
      anim.place(f * f * (3 - 2 * f));
      if (f >= 1) anim = null;
    }
    controls.update();
    renderer.render(scene, camera);
    raf = requestAnimationFrame(tick);
  };
  tick();

  return {
    setMesh,
    setView,
    setViewDir,
    orbitBy,
    orbitNow,
    setProjection,
    setMode,
    fit,
    setDisplay,
    onChange,
    angles,
    dispose() {
      cancelAnimationFrame(raf);
      ro.disconnect();
      controls.dispose();
      if (partMesh) disposeObject(partMesh);
      clearGroup(grid);
      clearGroup(axes);
      renderer.dispose();
      renderer.domElement.remove();
    },
  };
}
