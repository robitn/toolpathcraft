// Mockup geometry. Not the real planner: simple zigzag, contour loop and drill cycles
// that are enough to show how the viewport and playback bar behave.
export const STOCK = { hx: 30, hy: 22 };      // half sizes, mm
export const STOCK_TOP = 10;                  // Z of the stock top (mockup)
export const STOCK_BOTTOM = -8;
export const PART = { hx: 26, hy: 18 };       // outline half sizes, mm
export const REGIONS = {                      // pocket regions by op id
  OP01: { cx: -8, cy: 0, hx: 12, hy: 8 },
  OP05: { cx: 14, cy: 0, hx: 8, hy: 6 },
};
export const HOLES = [{ x: -14, y: 6 }, { x: -14, y: -6 }, { x: 10, y: 0 }, { x: 22, y: 12 }];

const r3 = (v) => Math.round(v * 1000) / 1000;
const pt = (x, y, z, rapid) => ({ x: r3(x), y: r3(y), z: r3(z), rapid });

function layersOf(p) {
  const step = Math.max(0.1, p.stepdown ?? 2);
  const zs = [];
  for (let z = p.depthTop - step; z > p.depthBottom + 1e-9; z -= step) zs.push(r3(z));
  zs.push(p.depthBottom);
  return zs;
}

function pocketPath(op, r) {
  const p = op.params;
  const R = REGIONS[op.id] ?? { cx: 0, cy: 0, hx: 14, hy: 10 };
  const hx = R.hx - r;
  const hy = R.hy - r;
  const step = Math.max(0.5, p.stepover);
  const rows = [];
  for (let y = -hy; y < hy - 1e-6; y += step) rows.push(R.cy + y);
  rows.push(R.cy + hy);
  const pts = [];
  layersOf(p).forEach((z, li) => {
    rows.forEach((y, ri) => {
      const fwd = (ri + li) % 2 === 0;
      const xa = fwd ? R.cx - hx : R.cx + hx;
      const xb = fwd ? R.cx + hx : R.cx - hx;
      if (ri === 0) {
        pts.push(pt(xa, y, p.retract, true));
        pts.push(pt(xa, y, z, false));
      } else {
        pts.push(pt(xa, y, z, false));
      }
      pts.push(pt(xb, y, z, false));
    });
    const last = pts[pts.length - 1];
    pts.push(pt(last.x, last.y, p.retract, true));
  });
  return pts;
}

function contourPath(op, r) {
  const p = op.params;
  const hx = PART.hx + r;
  const hy = PART.hy + r;
  const corners = [[-hx, -hy], [hx, -hy], [hx, hy], [-hx, hy], [-hx, -hy]];
  const pts = [pt(-hx, -hy, p.retract, true)];
  layersOf(p).forEach((z) => {
    corners.forEach(([x, y]) => pts.push(pt(x, y, z, false)));
    pts.push(pt(-hx, -hy, p.retract, true));
  });
  return pts;
}

function drillPath(op) {
  const p = op.params;
  const bottom = p.zBottom ?? STOCK_BOTTOM;
  const peck = p.peck > 0 ? p.peck : Infinity;
  const pts = [];
  HOLES.forEach((h) => {
    pts.push(pt(h.x, h.y, p.retract, true));
    let z = STOCK_TOP;
    while (z > bottom + 1e-9) {
      z = Math.max(bottom, z - peck);
      pts.push(pt(h.x, h.y, z, false));
      if (z > bottom + 1e-9) pts.push(pt(h.x, h.y, p.retract, true));
    }
    pts.push(pt(h.x, h.y, p.retract, true));
  });
  return pts;
}

// Returns [{x, y, z, rapid}] in program order for one operation.
export function buildPath(op, tool) {
  const r = (tool?.diameter ?? 6) / 2;
  if (op.kind === 'pocket') return pocketPath(op, r);
  if (op.kind === 'contour') return contourPath(op, r);
  return drillPath(op);
}
