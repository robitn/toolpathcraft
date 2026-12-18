// Picking of a model edge under the pointer (spec 8.4, D-63). A pure function: the scene projects
// the edges to the screen and supplies the visibility test, so this file has no Three.js and can
// be tested on its own (src/viewport/pick.test.ts).
//
// Each polyline segment is measured by its closest point to the pointer, not by its start
// vertex. A segment counts when that closest point is within the radius and is not hidden by the
// part. The candidates are tried nearest first, and every one within the radius is tried, so a
// crowd of hidden segments cannot push a visible edge out of reach.

export type Pt2 = { x: number; y: number };
export type Pt3 = [number, number, number];

export interface PickSegment {
  id: number;
  // Screen position of each end, in px. `z` is the NDC depth: above 1 is beyond the far plane.
  screen: [Pt2 & { z: number }, Pt2 & { z: number }];
  // The same ends in model mm.
  world: [Pt3, Pt3];
}

// The closest point on a screen segment to the pointer: its parameter (0 to 1) and distance.
export function closestOnSegment(p: Pt2, a: Pt2, b: Pt2): { t: number; d: number } {
  const abx = b.x - a.x;
  const aby = b.y - a.y;
  const len2 = abx * abx + aby * aby;
  const t = len2 > 0 ? Math.max(0, Math.min(1, ((p.x - a.x) * abx + (p.y - a.y) * aby) / len2)) : 0;
  return { t, d: Math.hypot(a.x + abx * t - p.x, a.y + aby * t - p.y) };
}

export function lerp3(a: Pt3, b: Pt3, t: number): Pt3 {
  return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
}

// The id of the visible edge nearest the pointer within `radius` px, or null. `visible` is called
// with the model point nearest the pointer on each candidate, nearest candidate first.
export function pickNearestVisible(
  p: Pt2,
  segments: PickSegment[],
  radius: number,
  visible: (at: Pt3) => boolean,
): number | null {
  const candidates: { id: number; d: number; at: Pt3 }[] = [];
  for (const s of segments) {
    if (s.screen[0].z > 1 || s.screen[1].z > 1) continue;
    const { t, d } = closestOnSegment(p, s.screen[0], s.screen[1]);
    if (d <= radius) candidates.push({ id: s.id, d, at: lerp3(s.world[0], s.world[1], t) });
  }
  candidates.sort((x, y) => x.d - y.d);
  for (const c of candidates) {
    if (visible(c.at)) return c.id;
  }
  return null;
}
