// Picking of geometry for the operation card (spec 8.4, D-63, D-81, D-88). A contour is picked by an
// edge loop on the bottom perimeter (an outside profile, D-88) or by a floor face (a clear inside its
// outline with the islands standing, D-81, D-88). A pocket is picked by its floor face, a drill
// by its hole face, and a facing by the part's top face (D-94). The picks are staged here and sent with OK, as one undo step (D-39). The backend
// builds the loops from the model (pick_floor, pick_loop, pick_hole), so the bulges come from the model.
import { reactive } from "vue";
import {
  modelEdges,
  pickFloor,
  pickHole,
  pickTopFace,
  pickLoop,
  type EdgeView,
  type FloorPick,
  type Geometry,
  type HolePick,
  type LoopPick,
} from "./session";

export type PickMode = "outline" | "island" | "point";
// How a contour is picked (D-88): an edge loop on the bottom perimeter, or a floor face.
export type PickKind = "edge" | "floor";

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
  kind: "loops" | "points" | "face" | "bore";
  // The contour's pick (D-88). A pocket is always a floor pick.
  pickKind: PickKind;
  mode: PickMode;
  outline: PickedLoop | null;
  islands: PickedLoop[];
  points: PickedPoint[];
  // The Z of the picked floor, or of the picked holes' bottom, or of the picked edge loop. One per
  // operation. Null until picked.
  bottom: number | null;
  // The top Z of each island, parallel to `islands` (D-88).
  islandTops: number[];
  // No raised wall stands on the outline of a floor pick, so the clear runs to the stock edge (D-88).
  outlineOpen: boolean;
  // The model's edges, read while an edge pick is on (D-63, D-88).
  edges: EdgeView[];
  // True once a pick has changed the staged geometry.
  touched: boolean;
  // The operation being edited, and whether Clear has been pressed since picking started. A cleared
  // operation hides its stored toolpath until OK or Cancel, because that path no longer matches.
  opId: string | null;
  cleared: boolean;
  error: string;
}>({
  enabled: false,
  kind: "loops",
  pickKind: "edge",
  mode: "outline",
  outline: null,
  islands: [],
  points: [],
  bottom: null,
  islandTops: [],
  outlineOpen: false,
  edges: [],
  touched: false,
  opId: null,
  cleared: false,
  error: "",
});

// Two Z values or two XY points within this distance are the same, in mm.
const SAME_MM = 1e-3;

// Starts a picking session on an operation's stored geometry. A contour with no stored pick plans as
// an edge loop (D-88); a pocket is always a floor pick.
export function startPicking(stored: Geometry, kind: "loops" | "points" | "face" | "bore", strategy: string, opId: string) {
  picking.opId = opId;
  picking.cleared = false;
  picking.kind = kind;
  picking.pickKind = strategy === "contour" ? (stored.pick === "floor" ? "floor" : "edge") : "floor";
  picking.mode = kind === "points" || kind === "bore" ? "point" : "outline";
  picking.outline = stored.outline ? { vertices: stored.outline.vertices } : null;
  picking.islands = stored.islands.map((l) => ({ vertices: l.vertices }));
  picking.points = stored.points.map((p) => ({ x: p.x, y: p.y, radius: p.radius ?? 0 }));
  picking.bottom = stored.bottom ?? null;
  picking.islandTops = stored.islandTops ? [...stored.islandTops] : [];
  picking.outlineOpen = stored.outlineOpen ?? false;
  picking.touched = false;
  picking.error = "";
}

// Ends the session: the viewport stops highlighting, and the staged picks are dropped by the
// card, which owns them until OK.
export function stopPicking() {
  picking.enabled = false;
  picking.cleared = false;
  picking.error = "";
}

// True while the operation being edited has been cleared: its stored toolpath is hidden (see `cleared`).
export function toolpathHeldBackBy(opId: string): boolean {
  return picking.enabled && picking.cleared && picking.opId === opId;
}

export function clearPicks() {
  if (picking.kind === "points" || picking.kind === "bore") {
    picking.points = [];
  } else if (picking.kind === "face") {
    // A facing has no loops: only its picked top face.
  } else {
    picking.outline = null;
    picking.islands = [];
    picking.islandTops = [];
    picking.outlineOpen = false;
  }
  picking.bottom = null;
  picking.touched = true;
  picking.cleared = true;
  picking.error = "";
}

// Drops the islands and keeps the outline and the floor. A contour needs this when its outline
// face carries a pocket as an inner loop (spec 8.4, D-82).
export function clearIslands() {
  picking.islands = [];
  picking.islandTops = [];
  picking.touched = true;
  picking.cleared = true;
  picking.error = "";
}

// Switches a contour between its two picks (D-88). The staged picks are dropped, since the other
// kind cannot use them.
export function setPickKind(kind: PickKind) {
  if (picking.pickKind === kind) return;
  picking.pickKind = kind;
  picking.mode = "outline";
  clearPicks();
}

// The mode a click picks in (D-88): an edge loop for an outside contour, a face otherwise.
export function pickMode(): "edge" | "face" {
  return picking.kind === "loops" && picking.pickKind === "edge" ? "edge" : "face";
}

// The geometry the staged picks would store, in the shape the backend takes (spec 4.5, D-88).
export function pickedGeometry(): Geometry {
  const loops = picking.kind === "loops";
  // A bore is stored as the hole's centre with its radius (D-97); a drill point is the centre only.
  const points =
    picking.kind === "bore"
      ? picking.points.map((p) => ({ x: p.x, y: p.y, radius: p.radius }))
      : picking.kind === "points"
        ? picking.points.map((p) => ({ x: p.x, y: p.y }))
        : [];
  return {
    outline: loops && picking.outline ? { vertices: picking.outline.vertices } : null,
    islands: loops ? picking.islands.map((l) => ({ vertices: l.vertices })) : [],
    points,
    bottom: picking.bottom,
    pick: loops ? picking.pickKind : null,
    islandTops: loops ? [...picking.islandTops] : [],
    outlineOpen: loops && picking.pickKind === "floor" ? picking.outlineOpen : false,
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
  if (picking.kind === "points" || picking.kind === "bore") {
    await clickHole(face);
    return;
  }
  if (picking.kind === "face") {
    // A facing cuts the whole stock top. The picked face only sets how deep (D-94).
    try {
      picking.bottom = await pickTopFace(face);
    } catch (err) {
      picking.error = String(err);
      return;
    }
    picking.error = "";
    picking.touched = true;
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
    picking.islandTops = floor.islandTops;
    picking.outlineOpen = floor.outlineOpen;
    picking.bottom = floor.bottom;
    return;
  }
  // Island mode: this face's outline becomes an island, standing to this face's Z (D-88). Clicking an
  // island again removes it. The floor is not changed, because the island is not cut to a depth. The
  // tops stay parallel to the islands; a change they cannot follow drops them, which plans every
  // island at full height.
  const at = picking.islands.findIndex((l) => sameLoop(l.vertices, floor.outline));
  const parallel = picking.islandTops.length === picking.islands.length;
  if (at >= 0) {
    picking.islandTops = parallel ? picking.islandTops.filter((_, i) => i !== at) : [];
    picking.islands.splice(at, 1);
  } else {
    picking.islandTops = parallel ? [...picking.islandTops, floor.bottom] : [];
    picking.islands.push({ vertices: floor.outline });
  }
}

// A click on a model edge, or null when the pointer missed every visible edge (D-63, D-88). The edge's
// loop is the outline, and its Z is the floor: an outside profile from the stock top down to it.
export async function clickEdge(id: number | null): Promise<void> {
  if (!picking.enabled) return;
  if (id === null) {
    picking.error = "No model edge under the pointer. Click closer to an edge.";
    return;
  }
  let loop: LoopPick;
  try {
    loop = await pickLoop(id);
  } catch (err) {
    picking.error = String(err);
    return;
  }
  picking.error = "";
  picking.touched = true;
  picking.outline = { vertices: loop.vertices };
  picking.islands = [];
  picking.islandTops = [];
  picking.outlineOpen = false;
  picking.bottom = loop.z;
}

// The viewport's click: an edge for an outside contour, a face otherwise (D-88).
export function clickPick(id: number | null): Promise<void> {
  return pickMode() === "edge" ? clickEdge(id) : clickFace(id);
}

// The model's edges are read while an edge pick is on, and again when the model changes (D-63).
export async function loadEdges(): Promise<void> {
  try {
    picking.edges = await modelEdges();
  } catch (err) {
    picking.edges = [];
    picking.error = String(err);
  }
}

// A click on a hole's wall adds or removes a hole (a drill point, or a bore, D-97): the wall gives the centre, the
// radius and the floor. A bore keeps the radius.
async function clickHole(face: number): Promise<void> {
  let hole: HolePick;
  try {
    hole = await pickHole(face);
  } catch (err) {
    picking.error = picking.kind === "bore" ? "Click the wall of a round hole. " + String(err) : String(err);
    return;
  }
  if (picking.bottom !== null && Math.abs(hole.bottom - picking.bottom) > SAME_MM) {
    picking.error =
      `This hole's bottom is Z ${hole.bottom}, but the operation's bottom is Z ${picking.bottom}. ` +
      `One operation cuts to one bottom, so pick ${picking.kind === "bore" ? "bores" : "holes"} that share a bottom.`;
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
