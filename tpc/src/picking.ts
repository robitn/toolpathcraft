// Picking of geometry for the operation card (spec 8.4, D-63). A click on a model edge picks
// the closed loop through it, for the outline or an island. A click on a circle picks a drill
// point at its centre. The picks are staged here and sent with OK, as one undo step (D-39). The
// viewport shows them and reports clicks. The loops are built by the backend (pick_loop), so
// the bulges and the arc splits come from the model edges, not from the screen.
import { reactive } from "vue";
import { modelEdges, pickLoop, type EdgeView, type Geometry } from "./session";

export type PickMode = "outline" | "island" | "point";

export interface PickedLoop {
  // The model edges the loop uses. Empty for a loop that was stored in the file, which is
  // shown without highlight.
  members: number[];
  vertices: [number, number, number][];
}

export interface PickedPoint {
  // The circle's edge, or -1 for a point stored in the file.
  edge: number;
  x: number;
  y: number;
}

export const picking = reactive<{
  // Picking is on while the card shows the Geometry tab.
  enabled: boolean;
  kind: "loops" | "points";
  mode: PickMode;
  edges: EdgeView[];
  outline: PickedLoop | null;
  islands: PickedLoop[];
  points: PickedPoint[];
  // True once a pick has changed the staged geometry.
  touched: boolean;
  error: string;
}>({
  enabled: false,
  kind: "loops",
  mode: "outline",
  edges: [],
  outline: null,
  islands: [],
  points: [],
  touched: false,
  error: "",
});

// Starts a picking session on an operation's stored geometry. The stored loops have no edges
// to highlight, so they show as stored.
export function startPicking(stored: Geometry, kind: "loops" | "points") {
  picking.kind = kind;
  picking.mode = kind === "points" ? "point" : "outline";
  picking.outline = stored.outline ? { members: [], vertices: stored.outline.vertices } : null;
  picking.islands = stored.islands.map((l) => ({ members: [], vertices: l.vertices }));
  picking.points = stored.points.map((p) => ({ edge: -1, x: p.x, y: p.y }));
  picking.touched = false;
  picking.error = "";
}

// Ends the session: the viewport stops showing edges, and the staged picks are dropped by the
// card, which owns them until OK.
export function stopPicking() {
  picking.enabled = false;
  picking.error = "";
}

export function clearPicks() {
  if (picking.kind === "points") picking.points = [];
  else {
    picking.outline = null;
    picking.islands = [];
  }
  picking.touched = true;
  picking.error = "";
}

// The edges are read once per project state. The card and the viewport both use them.
export async function loadEdges(): Promise<void> {
  try {
    picking.edges = await modelEdges();
    picking.error = "";
  } catch (err) {
    picking.edges = [];
    picking.error = String(err);
  }
}

// The geometry the staged picks would store, in the shape the backend takes (spec 4.5).
export function pickedGeometry(): Geometry {
  return {
    outline: picking.kind === "loops" && picking.outline ? { vertices: picking.outline.vertices } : null,
    islands: picking.kind === "loops" ? picking.islands.map((l) => ({ vertices: l.vertices })) : [],
    points: picking.kind === "points" ? picking.points.map((p) => ({ x: p.x, y: p.y })) : [],
  };
}

const SAME_POINT = 1e-3;

// A click on a model edge while picking is on. A click that missed every edge says so.
export async function clickEdge(id: number | null): Promise<void> {
  if (!picking.enabled) return;
  if (id === null) {
    picking.error = "No model edge under the pointer. Click closer to an edge.";
    return;
  }
  const edge = picking.edges.find((e) => e.id === id);
  if (!edge) return;

  if (picking.kind === "points") {
    if (!edge.pickable || !edge.circle) {
      picking.error = "A drill point is picked on a horizontal circle.";
      return;
    }
    const [x, y] = edge.circle.centre;
    const at = picking.points.findIndex((p) => Math.hypot(p.x - x, p.y - y) < SAME_POINT);
    if (at >= 0) picking.points.splice(at, 1);
    else picking.points.push({ edge: id, x, y });
    picking.touched = true;
    picking.error = "";
    return;
  }

  let pick: Awaited<ReturnType<typeof pickLoop>>;
  try {
    pick = await pickLoop(id);
  } catch (err) {
    picking.error = String(err);
    return;
  }
  picking.error = "";
  picking.touched = true;
  if (picking.mode === "outline") {
    picking.outline = pick;
    return;
  }
  // An island click on a loop already picked as an island removes it.
  const at = picking.islands.findIndex((l) => l.members.some((m) => pick.members.includes(m)));
  if (at >= 0) picking.islands.splice(at, 1);
  else picking.islands.push(pick);
}

// The circle at a drill point's centre, for a point stored in the file (it has no edge yet).
function circleAt(x: number, y: number): number {
  const hit = picking.edges.find((e) => e.circle && Math.hypot(e.circle.centre[0] - x, e.circle.centre[1] - y) < SAME_POINT);
  return hit ? hit.id : -1;
}

// The edges to highlight: the outline, the islands and the drill points (for the viewport).
export function highlighted(): { outline: number[]; islands: number[][]; points: number[] } {
  return {
    outline: picking.outline?.members ?? [],
    islands: picking.islands.map((l) => l.members),
    points: picking.points.map((p) => (p.edge >= 0 ? p.edge : circleAt(p.x, p.y))).filter((e) => e >= 0),
  };
}
