// Three.js viewport (spec 8.9). Z is up. Orbit, pan, zoom, view presets and projection.
// Ported from the mockup's scene.js. The part is the real display mesh from the open project
// (get_model_mesh). Each setup's stock box is drawn as a translucent amber box (spec 8.9). The
// toolpaths are drawn from the packed segments of get_operation_toolpath (M1b step 5).
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { DecodedMesh } from "../meshCodec";
import type { EdgeView } from "../session";
import { SEG_STRIDE } from "../toolpathCodec";
import { pickNearestVisible, type PickSegment } from "./pick";

export type ViewName = "top" | "bottom" | "front" | "back" | "right" | "left" | "iso";
export type Projection = "persp" | "ortho";
export type NavMode = "orbit" | "pan" | "zoom";
export type DisplayKey = "grid" | "axes" | "part" | "toolpath";
export type Vec3 = [number, number, number];
// One setup's stock box in model mm. visible defaults to true.
export interface StockBox {
  min: Vec3;
  max: Vec3;
  visible?: boolean;
}
export interface Angles {
  az: number;
  el: number;
}
// One operation's toolpath: `count` segments of SEG_STRIDE floats in `data`. The selected one is
// drawn bright, the others dimmed.
export interface ToolpathLayer {
  selected: boolean;
  data: Float32Array;
  count: number;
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
  // Model edges and picking (spec 8.4, D-63). The edges show while picking is on. A click that
  // does not drag reports the nearest visible pickable edge.
  setEdges(edges: EdgeView[]): void;
  setPicking(on: boolean, onClick: ((edge: number | null) => void) | null): void;
  setHighlight(h: { outline: number[]; islands: number[][]; points: number[] }): void;
  // Toolpaths (spec 8.2): the drawn operations' paths, and the playback cursor on the path
  // (null hides it).
  setToolpaths(layers: ToolpathLayer[]): void;
  setCursor(p: { x: number; y: number; z: number } | null): void;
  // The stock boxes, one per setup, in model mm (spec 8.9). An empty box is not drawn. A box with
  // visible false is kept but hidden.
  setStock(boxes: StockBox[]): void;
  dispose(): void;
}

// The stock box colour: the amber of the mockup and of the cursor marker.
const STOCK_COLOR = 0xffb347;

// Screen distance, in px, within which an edge counts as under the pointer.
const PICK_PX = 10;
// A ray to an edge point may stop this much short of it and still count as unhidden, in mm.
const OCCLUSION_TOL_MM = 0.2;

// Overlays that lie on the model's faces (the stock faces and edges, the model's edge lines) are
// pulled towards the camera. The default stock is the model's box, so its faces coincide with the
// part's, and the depth test alone flickers there.
function pullTowardCamera(m: THREE.Material) {
  m.polygonOffset = true;
  m.polygonOffsetFactor = -1;
  m.polygonOffsetUnits = -4;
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
  const displayOn: Record<DisplayKey, boolean> = { grid: true, axes: true, part: true, toolpath: true };

  // Toolpaths and the playback cursor (spec 8.2). Cuts are solid, rapids dashed. The cursor is a
  // small sphere on the selected path.
  const pathLayer = new THREE.Group();
  const cursorMarker = new THREE.Mesh(
    new THREE.SphereGeometry(1, 16, 12),
    new THREE.MeshBasicMaterial({ color: 0xffb347 }),
  );
  cursorMarker.visible = false;
  scene.add(pathLayer, cursorMarker);
  let cursorPoint: { x: number; y: number; z: number } | null = null;

  // The stock boxes (spec 8.9). Translucent faces with a thin edge outline. The faces write no
  // depth, so the part and the toolpaths show through them.
  const stockLayer = new THREE.Group();
  scene.add(stockLayer);

  let partMesh: THREE.Mesh | null = null;

  // Model edges (spec 8.4). Pickable edges are light, the rest dim, and the picked ones are
  // highlighted above them. Points are flat arrays, [x, y, z] per point, in model mm.
  interface EdgeGeo {
    id: number;
    pickable: boolean;
    pts: number[][];
  }
  let edgeGeo: EdgeGeo[] = [];
  const edgeLayer = new THREE.Group();
  const highlightLayer = new THREE.Group();
  scene.add(edgeLayer, highlightLayer);
  let pickOn = false;
  // Called with the edge id, or null when the click missed every visible pickable edge.
  let onPickClick: ((edge: number | null) => void) | null = null;
  let hoverId: number | null = null;
  let picked = { outline: [] as number[], islands: [] as number[][], points: [] as number[] };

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

  function lineObject(positions: number[], color: number, opacity: number, onTop = false): THREE.LineSegments {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
    const m = new THREE.LineBasicMaterial({ color, transparent: opacity < 1, opacity });
    if (onTop) {
      m.depthTest = false;
    } else {
      // Lines sit on the faces they bound.
      pullTowardCamera(m);
    }
    return new THREE.LineSegments(g, m);
  }

  function segmentsOf(ids: EdgeGeo[]): number[] {
    const out: number[] = [];
    for (const e of ids) {
      for (let i = 0; i < e.pts.length - 1; i++) {
        out.push(...e.pts[i], ...e.pts[i + 1]);
      }
    }
    return out;
  }

  function lineGeometry(positions: number[]): THREE.BufferGeometry {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
    return g;
  }

  function placeCursor() {
    if (!cursorPoint) {
      cursorMarker.visible = false;
      return;
    }
    cursorMarker.position.set(cursorPoint.x, cursorPoint.y, cursorPoint.z);
    cursorMarker.scale.setScalar(Math.max(0.6, radius * 0.012));
    cursorMarker.visible = displayOn.toolpath;
  }

  function rebuildPaths(layers: ToolpathLayer[]) {
    clearGroup(pathLayer);
    for (const layer of layers) {
      const cut: number[] = [];
      const rapid: number[] = [];
      const d = layer.data;
      for (let i = 0; i < layer.count; i++) {
        const o = i * SEG_STRIDE;
        const target = d[o + 7] === 1 ? rapid : cut;
        target.push(d[o], d[o + 1], d[o + 2], d[o + 3], d[o + 4], d[o + 5]);
      }
      // The paths are drawn over the part (depthTest off). The part is solid, so a cut below its
      // top face would otherwise be hidden inside it (architect's call, v4.57).
      if (cut.length) {
        const m = new THREE.LineBasicMaterial({ color: layer.selected ? 0x5ec8ff : 0x3f6a85, depthTest: false });
        const ls = new THREE.LineSegments(lineGeometry(cut), m);
        ls.renderOrder = 2;
        pathLayer.add(ls);
      }
      if (rapid.length) {
        const m = new THREE.LineDashedMaterial({
          color: layer.selected ? 0x9aa3ad : 0x5b6470,
          dashSize: 1.5,
          gapSize: 1.5,
          depthTest: false,
        });
        const ls = new THREE.LineSegments(lineGeometry(rapid), m);
        ls.computeLineDistances();
        ls.renderOrder = 2;
        pathLayer.add(ls);
      }
    }
    pathLayer.visible = displayOn.toolpath;
  }

  function rebuildStock(boxes: StockBox[]) {
    clearGroup(stockLayer);
    for (const b of boxes) {
      const size = [b.max[0] - b.min[0], b.max[1] - b.min[1], b.max[2] - b.min[2]];
      if (!size.every((v) => v > 0)) continue;
      const box = new THREE.Group();
      box.visible = b.visible !== false;
      const geo = new THREE.BoxGeometry(size[0], size[1], size[2]);
      const centre: Vec3 = [(b.min[0] + b.max[0]) / 2, (b.min[1] + b.max[1]) / 2, (b.min[2] + b.max[2]) / 2];
      const faceMat = new THREE.MeshBasicMaterial({
        color: STOCK_COLOR,
        transparent: true,
        opacity: 0.12,
        depthWrite: false,
        side: THREE.DoubleSide,
      });
      pullTowardCamera(faceMat);
      const faces = new THREE.Mesh(geo, faceMat);
      faces.position.set(...centre);
      faces.renderOrder = 0;
      const edgeMat = new THREE.LineBasicMaterial({ color: STOCK_COLOR, transparent: true, opacity: 0.7, depthWrite: false });
      pullTowardCamera(edgeMat);
      const edges = new THREE.LineSegments(new THREE.EdgesGeometry(geo), edgeMat);
      edges.position.set(...centre);
      // The faces and edges share a centre, so their order is set here, not left to the sort's tie-break.
      edges.renderOrder = 1;
      box.add(faces, edges);
      stockLayer.add(box);
    }
  }

  function rebuildEdges() {
    clearGroup(edgeLayer);
    if (!pickOn) return;
    const pickable = edgeGeo.filter((e) => e.pickable);
    const other = edgeGeo.filter((e) => !e.pickable);
    edgeLayer.add(lineObject(segmentsOf(pickable), 0x8fa6b8, 0.9));
    edgeLayer.add(lineObject(segmentsOf(other), 0x3b4550, 0.7));
  }

  function rebuildHighlight() {
    clearGroup(highlightLayer);
    if (!pickOn) return;
    const byId = (ids: number[]) => edgeGeo.filter((e) => ids.includes(e.id));
    const groups: [number[], number][] = [
      [picked.outline, 0xffb020],
      [picked.islands.flat(), 0xc77dff],
      [picked.points, 0x4fc3f7],
      [hoverId === null ? [] : [hoverId], 0xffffff],
    ];
    for (const [ids, color] of groups) {
      if (ids.length === 0) continue;
      // The picks are drawn over the part: a loop's far side is hidden, and the pick must show.
      const obj = lineObject(segmentsOf(byId(ids)), color, 1, true);
      obj.renderOrder = 1;
      highlightLayer.add(obj);
    }
  }

  // The visible edge nearest the pointer, within PICK_PX. Each segment is measured at its closest
  // point to the pointer, and the hidden ones are skipped (pick.ts).
  function nearestEdge(p: { x: number; y: number }): number | null {
    if (!pickOn || edgeGeo.length === 0) return null;
    const w = container.clientWidth || 1;
    const h = container.clientHeight || 1;
    const toScreen = (v: THREE.Vector3) => {
      const q = v.clone().project(camera);
      return { x: ((q.x + 1) / 2) * w, y: ((1 - q.y) / 2) * h, z: q.z };
    };
    const segments: PickSegment[] = [];
    for (const e of edgeGeo) {
      if (!e.pickable) continue;
      for (let i = 0; i < e.pts.length - 1; i++) {
        const a = toScreen(new THREE.Vector3(...e.pts[i]));
        const b = toScreen(new THREE.Vector3(...e.pts[i + 1]));
        segments.push({ id: e.id, screen: [a, b], world: [e.pts[i] as Vec3, e.pts[i + 1] as Vec3] });
      }
    }
    return pickNearestVisible(p, segments, PICK_PX, (at) => visibleFromCamera(new THREE.Vector3(...at)));
  }

  const ray = new THREE.Raycaster();
  function visibleFromCamera(point: THREE.Vector3): boolean {
    if (!partMesh) return true;
    const dir = point.clone().sub(camera.position);
    const dist = dir.length();
    ray.set(camera.position, dir.normalize());
    const hit = ray.intersectObject(partMesh, false)[0];
    return !hit || hit.distance > dist - OCCLUSION_TOL_MM;
  }

  const canvas = renderer.domElement;
  const localXY = (e: PointerEvent) => {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  let downAt: { x: number; y: number } | null = null;
  const onDown = (e: PointerEvent) => {
    downAt = localXY(e);
  };
  const onUp = (e: PointerEvent) => {
    if (!pickOn || !downAt) return;
    const p = localXY(e);
    const moved = Math.hypot(p.x - downAt.x, p.y - downAt.y);
    downAt = null;
    // A drag orbits and does not pick (spec 8.4).
    if (moved > 4) return;
    onPickClick?.(nearestEdge(p));
  };
  const onMove = (e: PointerEvent) => {
    if (!pickOn) return;
    const id = nearestEdge(localXY(e));
    if (id !== hoverId) {
      hoverId = id;
      rebuildHighlight();
    }
  };
  canvas.addEventListener("pointerdown", onDown);
  canvas.addEventListener("pointerup", onUp);
  canvas.addEventListener("pointermove", onMove);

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
    if (key === "toolpath") {
      pathLayer.visible = on;
      placeCursor();
    }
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
    setEdges(edges: EdgeView[]) {
      edgeGeo = edges.map((e) => ({ id: e.id, pickable: e.pickable, pts: e.points }));
      hoverId = null;
      rebuildEdges();
      rebuildHighlight();
    },
    setPicking(on: boolean, onClick: ((edge: number | null) => void) | null) {
      pickOn = on;
      onPickClick = onClick;
      hoverId = null;
      rebuildEdges();
      rebuildHighlight();
    },
    setHighlight(h: { outline: number[]; islands: number[][]; points: number[] }) {
      picked = h;
      rebuildHighlight();
    },
    setToolpaths(layers: ToolpathLayer[]) {
      rebuildPaths(layers);
      placeCursor();
    },
    setCursor(p: { x: number; y: number; z: number } | null) {
      cursorPoint = p;
      placeCursor();
    },
    setStock(boxes: StockBox[]) {
      rebuildStock(boxes);
    },
    dispose() {
      cancelAnimationFrame(raf);
      ro.disconnect();
      canvas.removeEventListener("pointerdown", onDown);
      canvas.removeEventListener("pointerup", onUp);
      canvas.removeEventListener("pointermove", onMove);
      controls.dispose();
      if (partMesh) disposeObject(partMesh);
      clearGroup(grid);
      clearGroup(axes);
      clearGroup(pathLayer);
      clearGroup(stockLayer);
      disposeObject(cursorMarker);
      renderer.dispose();
      renderer.domElement.remove();
    },
  };
}
