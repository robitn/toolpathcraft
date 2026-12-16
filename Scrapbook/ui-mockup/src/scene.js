// Three.js viewport for the mockup. Z is up. Orbit, pan, zoom and view presets.
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { STOCK, STOCK_TOP, STOCK_BOTTOM, PART } from './paths.js';

export function createScene(container) {
  const renderer = new THREE.WebGLRenderer({ antialias: true });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
  container.appendChild(renderer.domElement);

  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x1d2228);

  const FOV = 38;
  const persp = new THREE.PerspectiveCamera(FOV, 1, 0.5, 2000);
  persp.up.set(0, 0, 1);
  const ortho = new THREE.OrthographicCamera(-1, 1, 1, -1, -2000, 2000);
  ortho.up.set(0, 0, 1);
  let camera = persp;
  let orthoHalfH = 100;       // half of the visible height at zoom 1

  const controls = new OrbitControls(camera, renderer.domElement);
  controls.enableDamping = true;

  scene.add(new THREE.AmbientLight(0xffffff, 0.75));
  const key = new THREE.DirectionalLight(0xffffff, 0.7);
  key.position.set(60, -40, 140);
  scene.add(key);

  const grid = new THREE.GridHelper(180, 36, 0x3b4550, 0x29313a);
  grid.rotation.x = Math.PI / 2; // lie on the XY plane (Z up)
  grid.position.z = STOCK_BOTTOM;
  scene.add(grid);

  const axes = new THREE.AxesHelper(20);
  axes.position.set(-STOCK.hx - 6, -STOCK.hy - 6, STOCK_BOTTOM);
  scene.add(axes);

  const height = STOCK_TOP - STOCK_BOTTOM;
  const zMid = (STOCK_TOP + STOCK_BOTTOM) / 2;

  const stock = new THREE.LineSegments(
    new THREE.EdgesGeometry(new THREE.BoxGeometry(2 * STOCK.hx, 2 * STOCK.hy, height)),
    new THREE.LineBasicMaterial({ color: 0x7c8a99 }),
  );
  stock.position.z = zMid;
  scene.add(stock);

  const part = new THREE.Mesh(
    new THREE.BoxGeometry(2 * PART.hx, 2 * PART.hy, height - 0.2),
    new THREE.MeshStandardMaterial({ color: 0x4f7a9a, transparent: true, opacity: 0.22, depthWrite: false }),
  );
  part.position.z = zMid;
  scene.add(part);

  const pathGroup = new THREE.Group();
  scene.add(pathGroup);

  const marker = new THREE.Mesh(
    new THREE.SphereGeometry(1.1, 16, 12),
    new THREE.MeshBasicMaterial({ color: 0xffb347 }),
  );
  marker.visible = false;
  scene.add(marker);

  let points = [];       // points of the selected operation (drives the marker)
  const listeners = new Set();

  function clearPath() {
    while (pathGroup.children.length) {
      const c = pathGroup.children.pop();
      c.geometry.dispose();
      c.material.dispose();
    }
  }

  // list: [{ pts, selected }]. Selected path is bright, the others are dimmed.
  function setPaths(list) {
    clearPath();
    const sel = list.find((e) => e.selected);
    points = sel ? sel.pts : [];
    for (const e of list) {
      const cut = [];
      const rap = [];
      for (let i = 1; i < e.pts.length; i++) {
        const a = e.pts[i - 1];
        const b = e.pts[i];
        (b.rapid ? rap : cut).push(a.x, a.y, a.z, b.x, b.y, b.z);
      }
      if (cut.length) {
        const g = new THREE.BufferGeometry();
        g.setAttribute('position', new THREE.Float32BufferAttribute(cut, 3));
        pathGroup.add(new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color: e.selected ? 0x5ec8ff : 0x3f6a85 })));
      }
      if (rap.length) {
        const g = new THREE.BufferGeometry();
        g.setAttribute('position', new THREE.Float32BufferAttribute(rap, 3));
        const ls = new THREE.LineSegments(g, new THREE.LineDashedMaterial({ color: e.selected ? 0x9aa3ad : 0x5b6470, dashSize: 1.5, gapSize: 1.5 }));
        ls.computeLineDistances();
        pathGroup.add(ls);
      }
    }
    marker.visible = displayOn.toolpath && points.length > 0;
  }

  // i is a fractional index into the selected path: the marker sits between block ends.
  function setPos(i) {
    if (!points.length) return;
    const c = Math.min(Math.max(0, i), points.length - 1);
    const k = Math.floor(c);
    const a = points[k];
    const b = points[Math.min(k + 1, points.length - 1)];
    const f = c - k;
    marker.position.set(a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f, a.z + (b.z - a.z) * f);
  }

  const VIEWS = {
    top: [0, 0, 1], bottom: [0, 0, -1], front: [0, -1, 0.12], back: [0, 1, 0.12],
    right: [1, 0, 0.12], left: [-1, 0, 0.12], iso: [1, -1, 0.85],
  };
  let anim = null;

  // dir: [x, y, z] world direction from the target to the camera. Animated unless `now`.
  function setViewDir(dir, now = false, keepTarget = false) {
    const d1 = new THREE.Vector3(...dir).normalize();
    if (Math.abs(d1.x) < 1e-3 && Math.abs(d1.y) < 1e-3) { d1.y = -1e-3; d1.normalize(); } // keep a defined 'up'
    const t = keepTarget ? controls.target.clone() : controls.target.clone().set(0, 0, zMid);
    const rel = camera.position.clone().sub(controls.target);
    const dist = rel.length() > 1 ? rel.length() : 260;
    const d0 = rel.lengthSq() > 1e-9 ? rel.clone().normalize() : d1.clone();
    const q = new THREE.Quaternion().setFromUnitVectors(d0, d1);
    const t0 = controls.target.clone();
    const place = (f) => {
      const qf = new THREE.Quaternion().slerp(q, f);
      const dir_f = d0.clone().applyQuaternion(qf);
      const tg = t0.clone().lerp(t, f);
      controls.target.copy(tg);
      camera.position.copy(tg).addScaledVector(dir_f, dist);
      camera.lookAt(tg);
      controls.update();
    };
    if (now) { anim = null; place(1); return; }
    anim = { start: performance.now(), dur: 280, place };
  }
  // Step the camera around the target by dAz / dEl degrees (azimuth about Z, elevation above the XY plane).
  function orbitBy(dAz, dEl) {
    const a = angles();
    const az = ((a.az + dAz) * Math.PI) / 180;
    const el = (Math.max(-89, Math.min(89, a.el + dEl)) * Math.PI) / 180;
    setViewDir([Math.sin(az) * Math.cos(el), -Math.cos(az) * Math.cos(el), Math.sin(el)], false, true);
  }
  // Immediate orbit for dragging: no animation, the pan target is kept.
  function orbitNow(dAz, dEl) {
    const a = angles();
    const az = ((a.az + dAz) * Math.PI) / 180;
    const el = (Math.max(-89, Math.min(89, a.el + dEl)) * Math.PI) / 180;
    setViewDir([Math.sin(az) * Math.cos(el), -Math.cos(az) * Math.cos(el), Math.sin(el)], true, true);
  }
  function setView(name, now = false) { setViewDir(VIEWS[name] ?? VIEWS.iso, now); }

  // 'persp' | 'ortho'. The visible size is kept the same at the target distance.
  function setProjection(kind) {
    const want = kind === 'ortho' ? ortho : persp;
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
    controls.object = camera;
    size();
    camera.lookAt(controls.target);
    controls.update();
    listeners.forEach((fn) => fn(angles()));
  }

  // Left-button mode: 'orbit' | 'pan' | 'zoom'. Right and middle buttons keep their defaults.
  function setMode(mode) {
    const act = { orbit: THREE.MOUSE.ROTATE, pan: THREE.MOUSE.PAN, zoom: THREE.MOUSE.DOLLY }[mode] ?? THREE.MOUSE.ROTATE;
    controls.mouseButtons.LEFT = act;
    controls.touches.ONE = mode === 'pan' ? THREE.TOUCH.PAN : mode === 'zoom' ? THREE.TOUCH.DOLLY_PAN : THREE.TOUCH.ROTATE;
  }

  // Re-centre on the stock and reset the distance, keeping the current viewing direction.
  function fit() {
    const dir = camera.position.clone().sub(controls.target);
    if (dir.lengthSq() < 1e-9) dir.set(1, -1, 1);
    dir.normalize().multiplyScalar(260);
    controls.target.set(0, 0, zMid);
    camera.position.copy(controls.target).add(dir);
    if (camera === ortho) ortho.zoom = 1;
    camera.lookAt(controls.target);
    controls.update();
  }

  const displayOn = { grid: true, axes: true, stock: true, part: true, toolpath: true };
  function setDisplay(key, on) {
    displayOn[key] = on;
    const t = { grid, axes, stock, part, toolpath: pathGroup }[key];
    if (t) t.visible = on;
    if (key === 'toolpath') marker.visible = on && points.length > 0;
  }

  function onChange(fn) {
    listeners.add(fn);
    return () => listeners.delete(fn);
  }

  function angles() {
    const p = camera.position.clone().sub(controls.target);
    const az = (Math.atan2(p.x, -p.y) * 180) / Math.PI;
    const el = (Math.asin(p.z / p.length()) * 180) / Math.PI;
    return { az, el };
  }

  controls.addEventListener('change', () => listeners.forEach((fn) => fn(angles())));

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
  setView('iso', true);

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
    setPaths,
    setPos,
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
      clearPath();
      controls.dispose();
      renderer.dispose();
      renderer.domElement.remove();
    },
  };
}
