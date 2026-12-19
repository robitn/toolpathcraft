// Picking of geometry for the operation card (spec 8.4, D-81). A click on a model face picks it.
// A horizontal floor face picks the outline (its outer boundary), its islands (its inner
// boundaries) and the floor Z. A vertical hole face picks a drill point at its centre and the
// hole's bottom. The picks are staged here and sent with OK, as one undo step (D-39). The backend
// builds the loops from the model (pick_floor, pick_hole), so the bulges come from the model.
import { reactive } from "vue";
import { pickFloor, pickHole, type FloorPick, type Geometry, type HolePick } from "./session";

export type PickMode = "outline" | "island" | "point";

// A picked loop: model-frame vertices as [x, y, bulge] (spec 4.5). Its floor is `picking.bottom`.
export interface PickedLoop {
  vertices: [number, number, number][];
}

// A drill point: the hole's centre, and its radius (0 for a point stored in the file, which has
// no hole to measure).
export interface PickedPoint {
  x: number;
  y: number;
  radius: number;
}

export const picking = reactive<{
  // Picking is on while the card shows the Geometry tab.
  enabled: boolean;
  kind: "loops" | "points";
  mode: PickMode;
  outline: PickedLoop | null;
  islands: PickedLoop[];
  points: PickedPoint[];
  // The Z of the picked floor, or of the picked holes' bottom. One per operation. Null until picked.
  bottom: number | null;
  // True once a pick has changed the staged geometry.
  touched: boolean;
  error: string;
}>({
  enabled: false,
  kind: "loops",
  mode: "outline",
  outline: null,
  islands: [],
  points: [],
  bottom: null,
  touched: false,
  error: "",
});

// Two Z values or two XY points within this distance are the same, in mm.
const SAME_MM = 1e-3;

// Starts a picking session on an operation's stored geometry.
export function startPicking(stored: Geometry, kind: "loops" | "points") {
  picking.kind = kind;
  picking.mode = kind === "points" ? "point" : "outline";
  picking.outline = stored.outline ? { vertices: stored.outline.vertices } : null;
  picking.islands = stored.islands.map((l) => ({ vertices: l.vertices }));
  picking.points = stored.points.map((p) => ({ x: p.x, y: p.y, radius: 0 }));
  picking.bottom = stored.bottom ?? null;
  picking.touched = false;
  picking.error = "";
}

// Ends the session: the viewport stops highlighting, and the staged picks are dropped by the
// card, which owns them until OK.
export function stopPicking() {
  picking.enabled = false;
  picking.error = "";
}

export function clearPicks() {
  if (picking.kind === "points") {
    picking.points = [];
  } else {
    picking.outline = null;
    picking.islands = [];
  }
  picking.bottom = null;
  picking.touched = true;
  picking.error = "";
}

// Drops the islands and keeps the outline and the floor. A contour needs this when its outline
// face carries a pocket as an inner loop (spec 8.4, D-82).
export function clearIslands() {
  picking.islands = [];
  picking.touched = true;
  picking.error = "";
}

// The geometry the staged picks would store, in the shape the backend takes (spec 4.5).
export function pickedGeometry(): Geometry {
  return {
    outline: picking.kind === "loops" && picking.outline ? { vertices: picking.outline.vertices } : null,
    islands: picking.kind === "loops" ? picking.islands.map((l) => ({ vertices: l.vertices })) : [],
    points: picking.kind === "points" ? picking.points.map((p) => ({ x: p.x, y: p.y })) : [],
    bottom: picking.bottom,
  };
}

function sameLoop(a: [number, number, number][], b: [number, number, number][]): boolean {
  return a.length === b.length && a.length > 0 && Math.hypot(a[0][0] - b[0][0], a[0][1] - b[0][1]) < SAME_MM;
}

// A click on a model face, or null when the pointer was not over one. The face number is the
// viewport's (see the mesh's face numbers, D-81).
export async function clickFace(face: number | null): Promise<void> {
  if (!picking.enabled) return;
  if (face === null) {
    picking.error = "No model face under the pointer. Click on a face.";
    return;
  }
  if (picking.kind === "points") {
    await clickHole(face);
    return;
  }
  let floor: FloorPick;
  try {
    floor = await pickFloor(face);
  } catch (err) {
    picking.error = String(err);
    return;
  }
  picking.error = "";
  picking.touched = true;
  if (picking.mode === "outline") {
    // The face's outer boundary is the outline, its inner boundaries are islands, and its Z is the floor.
    picking.outline = { vertices: floor.outline };
    picking.islands = floor.islands.map((v) => ({ vertices: v }));
    picking.bottom = floor.bottom;
    return;
  }
  // Island mode: this face's outline becomes an island. Clicking an island again removes it. The
  // floor is not changed, because the island is not cut to a depth.
  const at = picking.islands.findIndex((l) => sameLoop(l.vertices, floor.outline));
  if (at >= 0) picking.islands.splice(at, 1);
  else picking.islands.push({ vertices: floor.outline });
}

async function clickHole(face: number): Promise<void> {
  let hole: HolePick;
  try {
    hole = await pickHole(face);
  } catch (err) {
    picking.error = String(err);
    return;
  }
  if (picking.bottom !== null && Math.abs(hole.bottom - picking.bottom) > SAME_MM) {
    picking.error =
      `This hole's bottom is Z ${hole.bottom}, but the operation's bottom is Z ${picking.bottom}. ` +
      "One operation cuts to one bottom, so pick holes that share a bottom.";
    return;
  }
  picking.touched = true;
  picking.error = "";
  const at = picking.points.findIndex((p) => Math.hypot(p.x - hole.x, p.y - hole.y) < SAME_MM);
  if (at >= 0) {
    picking.points.splice(at, 1);
    if (picking.points.length === 0) picking.bottom = null;
  } else {
    picking.points.push({ x: hole.x, y: hole.y, radius: hole.radius });
    picking.bottom = hole.bottom;
  }
}

// The outline's loop as a polyline in model mm, at the floor Z. Each arc is sampled from its bulge
// (tan of a quarter of its sweep), so a picked arc is drawn as the model's arc.
export function loopPolyline(vertices: [number, number, number][], z: number): [number, number, number][] {
  const out: [number, number, number][] = [];
  const n = vertices.length;
  for (let i = 0; i < n; i++) {
    const [x0, y0, bulge] = vertices[i];
    const [x1, y1] = vertices[(i + 1) % n];
    out.push([x0, y0, z]);
    if (bulge === 0) continue;
    const chord = Math.hypot(x1 - x0, y1 - y0);
    if (chord < SAME_MM) continue;
    const sweep = 4 * Math.atan(bulge);
    const radius = chord / (2 * Math.sin(Math.abs(sweep) / 2));
    const ux = (x1 - x0) / chord;
    const uy = (y1 - y0) / chord;
    const nx = -uy;
    const ny = ux;
    const side = Math.sign(sweep) * radius * Math.cos(sweep / 2);
    const cx = (x0 + x1) / 2 + nx * side;
    const cy = (y0 + y1) / 2 + ny * side;
    const a0 = Math.atan2(y0 - cy, x0 - cx);
    const steps = Math.max(4, Math.ceil(Math.abs(sweep) / (Math.PI / 24)));
    for (let k = 1; k < steps; k++) {
      const a = a0 + (sweep * k) / steps;
      out.push([cx + radius * Math.cos(a), cy + radius * Math.sin(a), z]);
    }
  }
  if (n > 0) out.push([out[0][0], out[0][1], z]);
  return out;
}

// A drill point's mark: its circle when the hole's radius is known, else a small cross.
export function pointPolyline(p: PickedPoint, z: number): [number, number, number][] {
  if (p.radius > 0) {
    const steps = 48;
    return Array.from({ length: steps + 1 }, (_, k) => {
      const a = (2 * Math.PI * k) / steps;
      return [p.x + p.radius * Math.cos(a), p.y + p.radius * Math.sin(a), z] as [number, number, number];
    });
  }
  const s = 1;
  return [
    [p.x - s, p.y, z],
    [p.x + s, p.y, z],
    [p.x, p.y - s, z],
    [p.x, p.y + s, z],
  ];
}

// What the viewport draws for the staged picks: polylines in model mm.
export interface Highlight {
  outline: [number, number, number][] | null;
  islands: [number, number, number][][];
  points: [number, number, number][][];
}

export function highlighted(): Highlight {
  const z = picking.bottom ?? 0;
  return {
    outline: picking.outline ? loopPolyline(picking.outline.vertices, z) : null,
    islands: picking.islands.map((l) => loopPolyline(l.vertices, z)),
    points: picking.points.map((p) => pointPolyline(p, z)),
  };
}
