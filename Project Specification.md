# ToolpathCraft — Technical Specification (v3.11)

> **Status:** Active, pre-implementation. Replaces the Fusion-based design (archived in `archive/Project Specification - Fusion Archive (v2.2).md`).
> **Project name:** `ToolpathCraft` (alias `tpc`)
> **Companion CAD:** SolidCraft (upstream `tangency-labs/solidcraft`, pinned per Section 14.1)
> **Target stack:** Tauri v2 + Rust + Vue 3 (TypeScript / Pinia) + Three.js
> **Current focus:** milling. Lathe turning is deferred (OD-10).
> **Decisions:** Section 13. Open items are listed in Section 13.1.

**Revision notes (v3):**
- Split the Fusion-era content into an archive. This file now describes only ToolpathCraft.
- Added scope stages (S1–S4), non-goals, and ToolpathCraft-owned milestones.
- Revised the cutter-location IR: no longer described as 6-DOF. It carries a rotary coordinate and full arc and cycle payloads.
- Replaced `truck-stepio` (STEP input not available) with an OCCT binding.
- Removed Fusion-only logic: rapid restoration, Fusion tool-library fields, and the Fusion golden comparison.
- Fixed the rotary-angle range and tolerance definitions, the arc validation, and the travel check.
- Made retract-below-stock a reject, not a warning.
- The stock model exists only for collision checks.

**Revision notes (v3.1):**
- Pinned `cavalier_contours` 0.7.0 and recorded its bulge limit, which makes arc splitting mandatory before offsets.
- Added the Centroid CNC12 dialect rules (Section 7.3), checked against the local manuals.
- Resolved the SolidCraft pin (OD-8) and the upstream CAM overlap (OD-9).

**Revision notes (v3.2):**
- Removed non-engineering content. This spec covers engineering only.
- Set milling as the current focus. Lathe turning and threading are deferred (OD-10). Rotary milling (3+1 and 4th-axis wrapping) remains in scope.
- Renumbered Section 14.

**Revision notes (v3.3):**
- Added Section 15, a parked tool-setup sync idea (OD-11), with a review of the three reference providers in `Scrapbook/`. Not scheduled. Nothing in S1–S4 depends on it.

**Revision notes (v3.5, M0 results):**
- OCCT binding chosen: `cadrum` 0.9.3, with prebuilt OCCT 8.0.2 (Section 5.1, D-14). The earlier 0.7.x / 8.0.0-beta1 note is superseded.
- SolidCraft exports AP242, not AP214. The reader accepts it (Section 5.1).
- Tool-change syntax is `T<number> M6`, verified against the Centroid manual. The earlier `M6 T<number>` was wrong (Section 7.1).
- Golden F1 written by hand and checked against the manual (`tpc/testdata/f1/`). Section 11.2.

**Revision notes (v3.4):**
- Rhai is the post engine for all controller flavours, from S1 (D-13). It is no longer tied to S4 or to 4th-axis work.
- The Rust core emits neutral motion blocks. A Rhai script per flavour formats them.
- Renamed the Centroid dialect script to `centroid.rhai` (Section 7.3).

**Revision notes (v3.6, rename):**
- The project is renamed from CraftCAM to ToolpathCraft, alias `tpc`. The name CraftCAM was already in use.
- Mechanical changes: folder `craftcam/` → `tpc/`; crates `craftcam-*` → `tpc-*` (Rust identifiers `tpc_*`); app crate `tpc-app`; project file `project.tpc.json`; Tauri identifier `app.tpc.desktop`.
- Design and decisions are unchanged. Earlier revision notes keep the name used at the time.

**Revision notes (v3.7, tool numbers):**
- Added D-15: the tool number stays on the tool, and the pocket is controller state that the library does not store (Sections 4.3 and 13).
- Clarified that `number` is the control's tool number (the T word), not a pocket.

**Revision notes (v3.8, operation model; draft):**
- Persistence decided (D-16): CAM data stays in `project.tpc.json` beside the part. It is not stored in SolidCraft's `.sc` container, and no SolidCraft plugin route is used.
- An operation now carries a `strategy` block (id, schemaVersion, parameters) in place of the fixed `type` and per-field entries. Each strategy declares its parameters, and the operation dialog is generated from those declarations (Sections 4.4 and 8.4, D-19).
- Defaults resolve from four layers: built-in, user preset, project defaults, operation. Each operation stores its resolved values (D-19).
- Unknown keys are preserved on save at every level. A higher `schemaVersion` is rejected (Sections 4.4, 4.5, 6.1).
- Strategy scope: S1 is contour-parallel only. Adaptive and trochoidal clearing move to S2 (D-20).
- M6 stops the spindle and coolant, so no separate M9 is emitted before it. The CNC12 profile uses `per_axis` rapids (D-17, D-18).
- F1 crescent loops are kept and cut. The narrow-loop reject is removed, and a sharp-corner residual is reported as a warning (D-21, resolves OD-14).
- The golden is recorded as hand-written and owner-reviewed by a non-expert, not expert-validated (Section 11.2).
- The M1 code in the working tree follows v3.7. It is reworked to this revision before any commit (Section 12).

**Revision notes (v3.9, wishlist):**
- Placed the items from `WishList.md` in the sections they belong to. None is scheduled. Each is marked "wish, unscheduled" and gets no stage or milestone: rest machining (Section 5.2), workholding library (Section 5.5), UI settings and menus (Section 8.5), and MCP server (Section 9.4).
- No decisions changed.

**Revision notes (v3.11, rapids and M6; M1 golden):**
- Z-only rapids are one move under `per_axis` (D-23). The Centroid G0 convention is that Z moves separately: Z up first, then XY, Z down last (GandMcodes G00 and the G28 note; CNC12 mill manual 10.7.1). A move with no XY change has nothing to clear.
- The planner no longer emits a retract move before each XY rapid. Under `per_axis` the emitter lifts. Under `linear` the planner lifts to retract first, so a diagonal G0 never runs low over the part.
- No M9 before M6 (D-17). The planner had emitted one, and it is removed.
- F1 golden regenerated by hand (11.2). The live golden comparison passes.

**Revision notes (v3.10, libraries and user folder):**
- Libraries and user settings live in the OS user folder, not in the project (D-22): macOS `~/Library/Application Support/ToolpathCraft/`, Windows `%APPDATA%\ToolpathCraft\`. D-16 still holds for operations and the project file.
- Projects keep a snapshot of each library tool and of the machine profile they use (Section 4.5). The program is generated from the snapshot.
- "Scope" in the wishlist entries meant which content a library holds and whom it serves. It is now an open item (OD-16 and OD-17).

---

## 1. Strategic Pivot & Rationale

### 1.1 Why ToolpathCraft replaces the Fusion add-in
* **Architecture:** The Fusion design was a push pipeline: a Fusion add-in exported geometry and posted operations, and Fusion performed toolpath generation and verification. ToolpathCraft is a standalone application that generates, verifies, and posts its own toolpaths.
* **No Fusion dependency (D-11):** ToolpathCraft has no runtime, API, file-format, or post-processor dependency on Fusion.
* **Own contracts (D-2):** tool library, project, and operation schemas are ToolpathCraft-native. No Fusion field names are used.
* **Inputs:** geometry enters through STEP (AP203/AP214) or SolidCraft's MCP/JSON interface.
* **Companion, not dependency:** SolidCraft is a companion application. ToolpathCraft does not link against SolidCraft code.
* **Overlap with SolidCraft:** SolidCraft's roadmap lists a Manufacturing / CAM milestone, with "Send to Slicer" and a first toolpath slice in review (issues #1153 and #1621). ToolpathCraft is a separate app (OD-9).

### 1.2 Why Tauri v2 + Vue 3 + Three.js (instead of `egui` / `wgpu`)
* **macOS GPU reliability:** SolidCraft's native UI uses `egui` + `wgpu`, which brings AppKit/Metal main-thread initialization, Retina DPI scaling, and fast-moving API changes on macOS.
* **WKWebView + Three.js:** Tauri v2 provides the window and Metal-backed WebGL2 rendering through `WKWebView`. All CAD/CAM geometry, toolpaths, collision checks, and post-processing stay in platform-agnostic Rust.

---

## 2. Scope & Delivery Stages

### 2.1 Stage map

| Stage | Scope | Exit gate |
|---|---|---|
| **S1** | 3-axis milling. Operations: contour, pocket (contour-parallel offsets), drill. Native tool library. Rhai post engine with the Centroid CNC12 dialect script (OD-2). G-code emitter with arcs. Viewport with toolpaths. STEP file import. | Golden test F1 passes (Section 11.2). |
| **S2** | Stock model (voxel heightfield, OD-4). Collision and holder checks. Cycle-time estimate. Full ingest validation. Retract and flute checks. SolidCraft live sync (OD-3). Adaptive and trochoidal clearing (D-20). | F1 passes. Collision fixture passes. |
| **S3** | 3+1 milling for setups rotated about machine X. Transition retracts. A-index emission. | F2 and F3 pass unit and fixture tests. Machine dry run passes (Section 11.4). |
| **S4** | 4th-axis cylindrical wrapping (milling). | Per-feature fixture tests. |

Lathe turning and threading are not staged. They are deferred until OD-10 is reopened.

### 2.2 Non-goals (all stages)
* Toolpath strategies beyond those listed for each stage (adaptive clearing, trochoidal, and others) until a later revision adds them.
* Multi-axis motion beyond 3+1. Rotation about any axis other than machine X.
* Lathe turning and threading (OD-10).
* Automatic feature recognition in S1 (OD-6).
* Material-removal simulation for display. The stock model exists only for collision checks (D-6).
* Probing and direct controller communication.
* Importing other CAM tool libraries.

---

## 3. Repository & Cargo Workspace

```text
tpc/
├── Cargo.toml                  # Virtual Rust workspace root
├── crates/
│   ├── tpc-core/          # ClPoint IR, Setups, native tool library, operation and project schemas, WCS
│   ├── tpc-geom/          # OCCT STEP ingest and display meshing, persistent face selection,
│   │                           #   2D offsets (cavalier_contours), pocket generation
│   ├── tpc-bridge/        # PartSource trait: STEP file import (S1), SolidCraft client (S2, OD-3)
│   ├── tpc-sim/           # Stock heightfield, collision and holder checks (S2, parry3d)
│   └── tpc-post/          # Neutral motion-block emitter (Rust), Rhai post engine, dialect scripts (S1)
├── src-tauri/                  # Tauri v2 host, file dialogs, binary IPC mesh/toolpath streaming
└── src/                        # Vue 3 + TypeScript + Pinia + Three.js frontend
    ├── styles/
    │   └── solidcraft-dark.css # #2e3440 / #242933 tokens and 1px hairline borders
    ├── components/
    │   ├── TitleBar.vue        # App menu, Undo/Redo, document tabs, sync status badge (S2+)
    │   ├── RibbonBar.vue       # Operation tabs (labelled/compact); Milling mode only (Turning deferred, OD-10)
    │   ├── BrowserTree.vue     # Left docked tree (Setups, Stock, Operations, Tool Library)
    │   ├── OperationPanel.vue  # Right docked card below View Cube; generated from strategy declarations (Section 8.4)
    │   ├── Viewport3D.vue      # Three.js canvas: B-rep faces/edges, stock, toolpaths, View Cube
    │   └── TimelineBar.vue     # Bottom operation strip, playback scrubber, G-code line sync
    └── stores/
        └── camStore.ts         # Pinia state synchronized via Rust IPC
```

---

## 4. Core Contracts (`tpc-core`)

### 4.1 Cutter-Location IR (`ClPoint`)
All operations emit a stream of cutter locations. The stream is shared by simulation, viewport, and post-processing. It is not "6-DOF": 3-axis and 3+1 milling need at most a position plus one rotary coordinate.

```rust
pub struct ClPoint {
    pub setup: SetupId,            // setup (WCS) this point belongs to
    pub pos: [f64; 3],             // tool tip in the setup WCS, mm
    pub a_deg: Option<f64>,        // rotary A coordinate in machine degrees; None for 3-axis (S3+)
    pub motion: Motion,
    pub feed: FeedMode,
    pub op: OpId,
}

pub enum Motion {
    Rapid,
    Linear,
    /// Arc ending at `pos`. The start is the previous point.
    Arc { plane: Plane, cw: bool, center: [f64; 3], radius: f64 },
    Cycle(CannedCycle),
}

pub struct CannedCycle {
    pub kind: CycleKind,           // G81 | G82 | G83 | G84 | G85 (S1)
    pub xy: [f64; 2],
    pub r_plane: f64,
    pub z_bottom: f64,
    pub peck: Option<f64>,         // G83
    pub dwell: Option<f64>,        // G82, G84
    pub retract: RetractMode,      // G98 | G99
    pub feed: f64,                 // mm/min
}

pub enum FeedMode {
    UnitsPerMin(f64),              // G94, mm/min (S1–S4)
    InverseTime(f64),              // G93 (S4 wrapping)
}
```

Rules:
* All units are mm and mm/min unless a field says otherwise.
* `center` is absolute in WCS. Emitters convert it to I/J/K relative to the start point.
* `tool_axis` is always WCS +Z in S1–S3. It is not stored. It is reserved for a future 5-axis revision (D-7).
* Threading (G76) and the lathe feed modes (G95/G96) are deferred with lathe (OD-10). They are not in this enum until reopened.

### 4.2 Arc rules
* An arc sweeps at most 180°. Full circles and larger arcs are split at generation time (D-5).
* Ingest checks, for the start point (previous `pos`), the end point, and the center: each is within 0.001 mm of `radius` from `center`. Start and end must differ.

### 4.3 Native tool library (`tool-library.json`, schemaVersion 1)
Owned by ToolpathCraft. No Fusion field names (D-2).

**Location (D-22):** the library is a user file in the OS user folder, not in a project:
* macOS: `~/Library/Application Support/ToolpathCraft/tool-library.json`
* Windows: `%APPDATA%\ToolpathCraft\tool-library.json` (not yet verified; to be confirmed at the Windows build check, OD-7)

The folder name is set explicitly. Tauri's default app data folder is named after the bundle identifier (`app.tpc.desktop`), so the code must set the path itself. This was checked in the Tauri 2.13 source, not tested on a machine.
A project does not reference the library by path. It keeps a snapshot of each tool it uses (Section 4.5).

```json
{
  "schemaVersion": 1,
  "units": "mm",
  "tools": [
    {
      "id": "t-6mm-flat",
      "number": 3,
      "name": "6 mm flat endmill",
      "type": "flat_endmill",
      "diameter": 6.0,
      "cornerRadius": 0.0,
      "fluteLength": 18.0,
      "shoulderLength": 12.0,
      "overallLength": 50.0,
      "shankDiameter": 6.0,
      "holder": {
        "gaugeLength": 38.1,
        "segments": [ { "height": 17.46, "lowerDiameter": 47.0, "upperDiameter": 47.0 } ]
      }
    }
  ]
}
```

Rules:
* `id` is unique. `number` is the control's tool number (the T word), unique within the library, and at least 1. It is not a pocket. The pocket is controller state (D-15).
* Tool types in S1: `flat_endmill`, `ball_endmill`, `drill`. Others are added with their stage.
* Lengths are entered in mm. Inch input is converted on entry.

### 4.4 Operations and strategy parameters
Each operation has identity fields and one `strategy` block. The strategy block holds a resolved value for every parameter the operation uses (D-19). The example is pocket-specific; the other strategies follow the same shape.

```json
{
  "id": "OP01",
  "name": "Pocket 1",
  "setupId": "S1",
  "toolId": "t-6mm-flat",
  "geometry": { "faceName": "Pocket floor" },
  "strategy": {
    "id": "pocket.contour_parallel",
    "schemaVersion": 1,
    "parameters": {
      "depthTop": 10,
      "depthBottom": -8,
      "stepdown": 2,
      "stepover": 2.4,
      "stockToLeave": 0,
      "feedXY": 1200,
      "feedZ": 400,
      "spindleRpm": 12000,
      "coolant": "flood",
      "heights": { "clearance": 25, "retract": 15, "feed": 12 }
    }
  }
}
```

**Identity fields**

| Field | Rule |
|---|---|
| `id`, `name` | `id` is unique in the project. `name` is free text. |
| `setupId` | Required. Must match a setup. |
| `toolId` | Required. Must match a tool in the library. |
| `geometry` | Required: a persistent SolidCraft face name, or an explicit edge loop picked in the viewport (D-8). |
| `strategy.id` | Required. Must be a strategy allowed for the active stage (Section 7.2). |
| `strategy.schemaVersion` | Required. The version of that strategy's declaration. |
| `strategy.parameters` | Every parameter the strategy declares, with a resolved value. |

**Strategies (S1)**

| Strategy id | Parameters, by group |
|---|---|
| `contour` | Geometry: `depthTop`, `depthBottom`. Passes: `stepdown`, `stockToLeave`. Linking: `leadIn` (`none` \| `arc` \| `line`), `leadInLength` (mm; used when `leadIn` is not `none`). Plus Tool & Speeds and Heights. M1 accepts `leadIn` = `none` only; the planner rejects other values. |
| `pocket.contour_parallel` | Geometry: `depthTop`, `depthBottom`. Passes: `stepdown`, `stepover`, `stockToLeave`. Plus Tool & Speeds and Heights. |
| `drill.cycle` | Cycle: `cycle` (`G81` \| `G83`), `peck` (G83 only), `dwell` (default 0), `zBottom`. Plus Tool & Speeds and Heights. |

**Common groups (S1)**

| Group | Parameters | Rule |
|---|---|---|
| Tool & Speeds | `feedXY`, `feedZ` (mm/min), `spindleRpm`, `coolant` (values as defined by the dialect, Section 7.3) | No built-in default. Required. |
| Heights | `heights.clearance`, `heights.retract`, `heights.feed` | `retract` defaults to stock top + 5 mm and must stay at or above stock top (D-3). `clearance` and `feed` have no default. |
| Geometry (contour, pocket) | `depthTop`, `depthBottom` | `depthTop` defaults to stock top. `depthBottom` is required. |

**Parameter declarations**

Each strategy and common group declares its parameters in `tpc-core`. A declaration gives the key, group, type, unit, default, range, allowed values, help text, and an optional visibility rule. The operation dialog is built from these declarations (Section 8.4). Example, for illustration:

```json
{
  "key": "heights.retract",
  "group": "Heights",
  "type": "length",
  "unit": "mm",
  "default": { "rule": "stockTop + 5" },
  "min": { "rule": "stockTop" },
  "help": "Height the tool returns to between passes. Must be at or above the stock top (D-3)."
}
```

* **Types:** `length` (mm), `feed` (mm/min), `speed` (rpm), `integer`, `number`, `enum` (allowed values listed), `boolean`, `text`, `geometry` (face name or loop reference).
* **Named rules (S1):** `stockTop`, `toolDiameter`, `stockTop + 5`, and `0.4 * toolDiameter` (default `stepover`).
* **Visibility:** `visibleWhen` hides a field when its condition is false (for example, `peck` only when `cycle` is `G83`). Hidden fields keep their values.
* **Ranges** are initial values for review (for example, `stepover` above 0 and at most the tool diameter). They are initial values (D-19), open to revision on review.

#### Defaults layers
A value resolves from four layers, lowest first:

1. **Built-in:** the declarations in `tpc-core`.
2. **User preset:** `presets/<strategy-id>.json` in the user folder (D-22). Values only. Not part of any project. Read in S1. Writing presets from the dialog is S2.
3. **Project defaults:** the optional `defaults` block in `project.tpc.json` (Section 4.5). Values only.
4. **Operation:** `strategy.parameters`. This is the value the program uses.

When an operation is created, or a field is reset, its value is resolved from layers 1 to 3 at that moment and written to layer 4. The file therefore holds every value the program uses, and the program can be regenerated from the file alone. Changing a preset or the project defaults later does not change existing operations. The dialog marks each field as "default" (equal to the value resolved from layers 1 to 3 now) or "edited".

#### Unknown keys, versions and validation
* **Unknown keys** are kept in place and written back unchanged on save. This applies to the project, setups, operations, the strategy block, parameters, tool library entries, and presets. The app never drops a key on save.
* **A declared key with a bad value** (wrong type, outside range, or not an allowed value) is a reject on load (Section 6.1). The dialog refuses the edit and shows the allowed range.
* **A key the strategy does not declare** is preserved, ignored by the generator, and listed as a warning (Section 6.2).
* **Versions:** a lower `schemaVersion` is migrated on load and written only when the user saves. A higher one is a reject: the file is not loaded or saved.

### 4.5 Project file (`project.tpc.json`, schemaVersion 1)

```json
{
  "schemaVersion": 1,
  "units": "mm",
  "source": { "kind": "step", "path": "part.step" },
  "tools": [
    {
      "id": "t-6mm-flat",
      "number": 1,
      "name": "6 mm flat endmill",
      "type": "flat_endmill",
      "diameter": 6.0,
      "cornerRadius": 0.0,
      "fluteLength": 18.0,
      "overallLength": 50.0,
      "shankDiameter": 6.0,
      "holder": { "gaugeLength": 38.1, "segments": [] }
    }
  ],
  "machine": {
    "profileId": "centroid-cnc12",
    "snapshot": { "dialect": "centroid.rhai", "g0_interpolation": "per_axis", "clearance_z": 25 }
  },
  "setups": [
    {
      "id": "S1",
      "name": "Top",
      "wcsSlot": "G54",
      "wcs": { "origin": [0, 0, 0], "x": [1, 0, 0], "y": [0, 1, 0], "z": [0, 0, 1] },
      "stockBox": { "min": [-50, -30, -10], "max": [50, 30, 10] }
    }
  ],
  "defaults": {
    "pocket.contour_parallel": { "stepover": 2.4 }
  },
  "operations": [
    {
      "id": "OP01",
      "name": "Pocket 1",
      "setupId": "S1",
      "toolId": "t-6mm-flat",
      "geometry": { "faceName": "Pocket floor" },
      "strategy": {
        "id": "pocket.contour_parallel",
        "schemaVersion": 1,
        "parameters": {
          "depthTop": 10,
          "depthBottom": -8,
          "stepdown": 2,
          "stepover": 2.4,
          "stockToLeave": 0,
          "feedXY": 1200,
          "feedZ": 400,
          "spindleRpm": 12000,
          "coolant": "flood",
          "heights": { "clearance": 25, "retract": 15, "feed": 12 }
        }
      }
    }
  ]
}
```

Rules:
* **Location (D-16):** `project.tpc.json` sits beside the part file. It is the only store for CAM data. Paths inside it are relative to the project folder. It is not stored in SolidCraft's `.sc` container.
* **Snapshots (D-22):** `tools` holds a copy of each library tool the operations use, as the full library entry (Section 4.3), in first-use order. `machine` holds the profile id and a copy of the machine profile. The example abbreviates the holder and the profile. The program is generated from these copies alone. Changing the library or the user folder does not change an existing project. Refreshing a copy is an explicit user action (`Project::snapshot_tools`, `Project::snapshot_machine`).
* Each tool's `id` is the `toolId` that operations use. `load_project` reads no file outside the project folder.
* **`defaults`** (optional): values by strategy id. This is the project layer of the defaults in Section 4.4. Absent means no project defaults.
* **`operations`:** list order is program order.
* **Unknown keys and versions:** Section 4.4.
* The example's stock top is 10 mm, so the retract of 15 mm is at or above it (D-3).

When `source.kind` is `solidcraft`, the file also stores the SolidCraft commit, export path, and design hash (Section 9.2).

---

## 5. Geometry, Toolpaths & Motion (`tpc-geom`, `tpc-sim`)

### 5.1 Ingest and display [S1]
* STEP is read through an OCCT binding. **`truck-stepio` is not used**: its docs state that STEP input is not yet available (checked 2026-12-11).
* Binding: `cadrum` 0.9.3 (chosen in M0, D-14). `cargo build` downloads a prebuilt OCCT 8.0.2 for the target (macOS arm64 verified; Windows and Linux listed by the crate). Pin the crate version and record the OCCT version. `opencascade-rs` was not evaluated.
* STEP input: SolidCraft exports AP242 with face names and a design-hash stamp. The reader accepts it, and the M0 fixture reads with the expected volume and bounds. AP203 and AP214 files are not yet tested.
* Geometry is selected by persistent SolidCraft face name when the source is SolidCraft, or by an explicit edge loop picked in the viewport. Automatic feature recognition is out of scope for S1 (OD-6).
* Display meshes come from OCCT `BRepMesh_IncrementalMesh`. Display only; not used for collision.

### 5.2 2D offsets and pocketing [S1]
* `cavalier_contours` provides offsets of closed polylines with arc segments. It does not provide pocketing strategies.
* Pinned to **0.7.0** (docs checked). Arc segments are stored as bulge `tan(θ/4)`, which the library limits to [−1, 1], i.e. at most 180° per segment (Section 14.4). Split longer arcs and full circles before calling `parallel_offset()` (D-5). A positive offset distance moves a counter-clockwise polyline inward.
* **Contour:** one offset loop at tool radius + `stockToLeave`, on the side set by the operation and the profile.
* **Pocket (contour-parallel):** repeated inward offsets by `stepover` until the offset set is empty. Islands are treated as holes in the offset set.
* Pocket validity: no self-intersecting loop (a reject, Section 6.1). A loop narrower than the tool diameter is valid. Its centre path lies inside the allowed region by construction (D-21).
* Sharp inside corners of the pocket outline are not reached by a round tool. They leave a residual that S1 reports (Section 6.2). S1 does not clear it.
* **Rest machining (wish, unscheduled):** a later pass that clears material left by the pocket levels, such as the corner residual (D-21). It needs a residual map from the offset set. It is a strategy with its own parameter declarations (Section 4.4). It is a candidate for after S1, alongside the strategies in OD-13 (D-20).
* Zig-zag and adaptive pocketing are deferred (OD-5).

### 5.3 Rotary indexing (3+1) [S3]

#### Mode detection
Let `n = (n_x, n_y, n_z)` be the setup's WCS Z axis expressed in machine coordinates. Let `s = sin(angle_tolerance_deg)` and `c = cos(angle_tolerance_deg)`.

1. **Top-down setup:** `|n_y| ≤ s` and `n_z ≥ c`.
2. **Reject:** if `|n_x| > s`. Message: "Only rotation about the machine X axis is supported."
3. **Angle:** `θ = atan2(−n_y, n_z)` in degrees, normalised to (−180, 180]. Values ≤ −180 + 1e-9 are increased by 360.
4. **Sign:** `a_deg = a_axis.sign × θ`.
5. **Mode:** if every setup is top-down, the project is 3-axis. Otherwise, a single rotated setup enters 3+1 (D-9).

#### WCS validation
Each setup's WCS axes `x`, `y`, `z` must be orthonormal within 1e-6 and right-handed (determinant +1). Otherwise the project is rejected: "WCS is not a rotation." This check runs before mode detection.

#### Travel check
A commanded angle is valid if some integer `k` gives `a_deg + 360k` within `[travel_min, travel_max]`. The emitted value is that shifted angle. If no `k` works, reject.

#### Transition retract
`z_transition = rotary_center_z + R_max + retract_margin_mm`, where `R_max` is the largest distance from the rotary axis to any stock corner in the YZ plane, across all setups.
* The bound holds for every A angle, because rotation preserves distance from the axis. It is a conservative construction, not a geometric check.
* Reject if `z_transition` exceeds `z_max_mm` in the machine profile.
* The spindle head, table, and chuck are not checked by this rule. The machine dry run covers them (Section 11.4).

#### Setup change order
Transition retract → A index (only if `a_deg` changes) → WCS selection (G54–G59) → first move of the next operation.

### 5.4 Lathe (XZ) [deferred, OD-10]
Not in scope for S1–S4. When lathe is reopened, its rules are specified then. Rules already decided for that work: nose-radius compensation by pre-offsetting paths, not G41/G42 (D-4). Insert relief angles are clearance inputs, not offset inputs. Threading (G76) takes a `ThreadSpec` and is checked against the lathe dialect.

### 5.5 Stock model and collision [S2]
* **Stock model:** a top-down voxel heightfield per setup, updated after each operation (OD-4). Grid resolution is a profile setting, default 0.1 mm.
* **Tool and holder sweeps:** the tool and holder are swept along each linear segment. Each sweep is a convex hull of the tool at its two ends. Arcs are sampled at a chord tolerance from the profile. Sweeps are built in ToolpathCraft; `parry3d` supplies the distance and intersection queries.
* **Checks:**
  * Tool and holder sweep against the stock heightfield, reporting the operation and segment.
  * Holder against the final part tessellation.
  * Rapid-plane clearance against the stock top and the fixture bounds.
* These checks verify ToolpathCraft's own output.
* **Workholding and fixturing library (wish, unscheduled):** named fixture definitions. The fixture-bounds check above and setup planning would use them. The file format would follow Section 4.3 (schemaVersion, unknown keys preserved). Location: the user folder (D-22). Projects would snapshot the fixtures they use, as they do tools (Section 4.5). **Scope:** which fixture types the library holds (vises, clamp kits, plates, parallels), and which fields it records for each (bounds, height, clamp zones). Open as OD-16.

---

## 6. Ingest Validation, Rejects & Warnings

### 6.1 Rejects (the project or a toolpath does not load or emit)
* A setup WCS matrix that is not a rotation (Section 5.3).
* An operation references an unknown `setupId` or `toolId`.
* Two tools in the library share a `number`.
* An operation `strategy.id` that is unknown, or not allowed for the active stage (Section 7.2).
* A strategy parameter that is missing (no default and no value), or has a value outside its type, range, or allowed values. This applies to presets and project defaults too (Section 4.4).
* A `schemaVersion` above the version the app supports, in the project, an operation's strategy, or a preset (Section 4.4).
* A cycle outside the supported set: G81–G85 in S1. Threading is deferred (OD-10).
* An arc whose plane is not XY, XZ, or YZ. An arc whose start, end, or center radius differs by more than 0.001 mm. An arc sweeping more than 180° (the generator should have split it).
* **Retract below stock top** for any operation (D-3).
* A pocket loop that self-intersects.
* Rotation about an axis other than machine X. A commanded angle outside travel. `z_transition` above `z_max_mm`.
* A stock box with zero or negative extent.
* A rotated setup in a project with `a_axis.enabled = false`.

### 6.2 Warnings (the project loads and emits)
* Engaged length (`stockTop − min cut Z`) exceeds `flute_length − flute_margin_mm`. Default margin 1.0 mm.
* The SolidCraft source file has changed since its export (`file.verify_export` returns `changed`, S2+). The user is warned, not blocked, so editing can continue.
* A key the operation's strategy does not declare. It is kept and ignored by the generator (Section 4.4).
* **Pocket corner residual:** sharp inside corners of a pocket outline leave material that the tool radius cannot reach. The warning gives the residual area per level (F1: about 7.7 mm² per level). S1 does not clear it. Clearing it is a later rest-machining strategy (D-21).

---

## 7. Post-Processing & G-code (`tpc-post`)

### 7.1 Emitter [S1]
* The Rhai script for the active dialect (OD-2) provides the header, footer, and modal reset blocks. The Rust emitter core produces neutral motion blocks, and the script formats them as G-code (D-13). Other flavours, for example LinuxCNC and Mach4, are added as further scripts when they are scoped.
* **Rapids:** ToolpathCraft emits G0 for its own rapid motions. The Fusion-era "rapid restoration" rule is removed (D-1).
* **Rapid path geometry:** depends on the controller. The machine profile declares `g0_interpolation`:
  * `linear`: G0 is emitted as a single move. Use only where the controller's own G0 path is known to be safe.
  * `per_axis`: a G0 that changes XY is emitted as Z to clearance, then XY at clearance, then Z to target. A G0 with no XY change is one Z move (D-23).
  * **CNC12 (D-18):** the profile uses `per_axis`. The CNC12 G-code notes (GandMcodes, the G28 note, which refers to G0) say the control moves Z separately: Z up first, Z down last. The emitter does not rely on that order.
* **Arcs:** G2/G3 with G17, G18, or G19 selected by plane. Return to G17 after a non-XY arc. I/J/K are relative to the start point. R format cannot express sweeps over 180°, so such arcs are split (Section 4.2).
* **Feeds:** G94 (mm/min) in S1–S3. G93 for rotary wrapping (S4).
* **Canned cycles:** G98 or G99 per `retract`, then the cycle word with R, Z, Q, P, and F. G80 after each cycle group.
* **Tool change:** `T<number> M6`, then `G43 H<number>`, when `toolId` changes and before the first operation. The T word comes before M6 (Centroid manual, GandMcodes §M06; verified). M6 also moves Z home and stops the spindle and coolant (GandMcodes §M06), so the emitter re-issues the spindle and coolant words after it. No separate M9 is emitted before M6 (D-17).
* **Spindle and coolant:** `S` with `M3`/`M4` on tool change or RPM change. `M7`/`M8`/`M9` on coolant change.

### 7.2 Machine profile (user library, snapshotted per Section 4.5)

| Field | Purpose | Default |
|---|---|---|
| `dialect` | Name of the Rhai dialect script (OD-2) | — |
| `rapid_feed` | Machine max rapid, for cycle-time estimates | — |
| `g0_interpolation` | `linear` \| `per_axis` (Section 7.1) | `per_axis` (conservative) |
| `clearance_z` | Z used for `per_axis` rapids and rapid-plane checks | — |
| `z_max_mm` | Machine Z travel top, for transition checks | — |
| `retract_style` | `G53_G0_Z0` \| `clearance_plane` | `G53_G0_Z0` |
| `arc_format` | `IJK` \| `R` | `IJK` |
| `a_axis.enabled` | Allows 3+1 (S3) | `false` |
| `a_axis.sign` | `+1` or `-1`, controller A convention | — |
| `a_axis.travel_deg` | `[min, max]` A travel | — |
| `rotary_center_mm` | Machine XYZ of the rotary axis at A0 (S3) | — |
| `retract_margin_mm` | Margin above the stock for transition retracts | `5.0` |
| `flute_margin_mm` | Margin for the flute-engagement warning | `1.0` |
| `angle_tolerance_deg` | Tolerance for top-down and A = 0 tests | `0.1` |
| `grid_mm` | Stock heightfield resolution (S2) | `0.1` |
| `allowed_strategies` | Strategy ids accepted, per stage | S1: `contour`, `pocket.contour_parallel`, `drill.cycle` |

### 7.3 Centroid CNC12 dialect (`centroid.rhai`, S1)
Checked against the local Centroid documentation in `~/Developer/CentroidDocumentation_MD` (Section 14.3).

* **Planes:** G17 = XY (mill default), G18 = ZX, G19 = YZ. G18 is used only for non-XY arcs.
* **Arcs:** G2/G3 with incremental I, J, K from the start point. The emitter never writes R (D-5, Section 4.2).
* **Absolute mode:** G90 in the header.
* **Units:** G21 in the header. G20/G21 select how the job file is read and do not change the control's native units. The profile must record the native units.
* **Inverse time (S4):** G93 with `F = 1.0 / block_time_min` on every simultaneous rotary block. G94 restores mm/min on 3-axis blocks.
* **Tool and cycles (S1):** M6, G43/H, M3/M4/M5, M7/M8/M9, G80–G85, G98/G99 are all in the mill manual's G-code table. Tool change (`T<n> M6`) and the G81/G83 word syntax (R, Q, G98, G80) are verified against the manual's examples.

---

## 8. Data Flow & Frontend

### 8.1 Pipeline

```
[SolidCraft] ──export_step (face_names, stamp)──► part.step          (S1: file; S2: live, OD-3)
[ToolpathCraft UI] ──► project.tpc.json (with tool and machine snapshots) + operations   [libraries: user folder, D-22]
      │
      ▼
[Rust: validate (§6)] ──► toolpaths (ClPoint stream) ──► stock + collision (S2)
      │                                   │
      ▼                                   ▼
[G-code emitter (dialect)]          [binary IPC: meshes + toolpath vertices]
      │                                   │
      ▼                                   ▼
   .nc file                       [Vue 3 + Three.js viewport]
```

### 8.2 Frontend panels
* **Operation & tool tree (left):** operations grouped by `toolId`, labelled with tool number and name. Estimated cycle time. Visibility toggles. A-angle badges appear only in 3+1 mode (S3).
* **Timeline & DRO bar (bottom):** play/pause, speed multiplier, single-block stepping, live X/Y/Z readout. An A readout appears only in 3+1 mode.
* **Playback linkage:** each G-code line maps to a segment with a line index and operation ID. Scrubbing highlights the G-code line, and selecting a line moves the scrubber.
* **Cycle time:** labelled "estimate." Computed by ToolpathCraft from move lengths and feeds, plus rapids at `rapid_feed`, plus tool-change time (D-10).
* **Post-processor drawer (right):** dialect, retract style, arc format, `g0_interpolation`, and export of the `.nc` file.

### 8.3 Binary streaming
* Tessellated meshes go to Vue as Float32Array vertex and normal buffers. Toolpath vertices use the same binary response format.
* Transfers use binary `tauri::ipc::Response`. Each transfer still copies into a JavaScript ArrayBuffer, so it is not zero-copy.

---

### 8.4 Operation dialog [S1; D-19]
* Generated from the strategy's parameter declarations (Section 4.4). No form is written by hand for each strategy.
* One tab per parameter group (Tool & Speeds, Geometry, Heights, Passes, Linking, Cycle).
* Each field shows its value and whether it is "default" or "edited". A reset action resolves that field again from the built-in, preset, and project layers.
* An edit is checked against type, range, and allowed values before it is accepted.
* S1 reads presets and project defaults. Writing presets from the dialog is S2.

### 8.5 UI settings and menus (wish, unscheduled)
* **Window and dialog position** persist between sessions. They are stored in a settings file in the user folder (D-22), not in the project. The four-layer defaults (Section 4.4) do not apply to UI state.
* **Minimal OS menus:** the app window carries the tool ribbon and menus (TitleBar and RibbonBar, Section 3). The OS menu bar keeps only what the platform requires.

---

## 9. Platform & SolidCraft Bridge

### 9.1 Platform
* **Targets:** macOS and Windows. The order is set by OD-7.
* **Staging:** project files and imported STEP files are referenced relative to the project folder.
* **User data (D-22):** the tool library, machine profiles, presets, and UI settings (and the workholding library, once scheduled) live in the OS user folder named in Section 4.3. A project folder holds only project data.
* **User folder layout** (`tpc-core::userdir`): `tool-library.json`, `profiles/<id>.json`, `settings.json`, `ui-state.json`, and `presets/` (not yet read or written). `TPC_USER_DIR` overrides the folder. Missing defaults are seeded (the CNC12 profile and an empty library). Existing files are never overwritten. Writes go to a temp file and are then renamed.
* **Startup:** a bad settings file, profile, or tool library stops the app with a message. A bad UI state file is logged and ignored. A window position is restored only when its top-left corner is on a connected monitor.
* **Build:** the chosen OCCT binding must build on both targets before M1 closes.

### 9.2 `PartSource` trait (`tpc-bridge`)
1. **`StepFile` (S1, baseline).** Re-imports on file change. Associates operations with faces by persistent face name when the STEP file carries one. Falls back to topological matching (face normal, area, centroid).
2. **`SolidCraftLive` (S2+, transport per OD-3).**
   * Export through SolidCraft's `file.export_step` with `face_names` for persistent face names and `stamp: true` for the design hash.
   * Staleness check through `file.verify_export`, which returns `match`, `changed`, or `not_stamped`.
   * The pinned upstream commit is recorded in `bridge-version.toml` (OD-8, Section 14.1). The project file records the commit used for each export and its design hash.

### 9.3 Launch
* The Fusion push handoff (`--import`, single-instance forwarding, `push.complete`) is removed.
* S1 opens files through the file dialog or drag-and-drop. `tauri-plugin-single-instance` is not required for the MVP.

### 9.4 MCP server (wish, unscheduled)
* An MCP server would let an AI assistant drive ToolpathCraft, in the same way SolidCraft exposes its own MCP tools. Its shape, and whether it is a separate server or part of the app, are not designed.
* **Auto setup of operations:** propose operations (strategy, tool, depths, feeds) from the geometry, using the defaults layers in Section 4.4. Proposals only. The user accepts them into the project file.
* **Optimise operations:** adjust parameters within their declared ranges (Section 4.4) toward a stated goal, such as cycle time or tool load. Changes are shown as edits and are not applied silently. Cycle-time goals need the cycle-time estimate, which is in M2 (Section 12).

---

## 10. Out of Scope

* Automatic feature recognition (S1). Explicit geometry selection is used instead (OD-6).
* Material-removal simulation for display or cycle verification. The stock model is used only for collision checks (D-6).
* Multi-axis beyond 3+1. Rotation about any axis other than machine X.
* Lathe turning and threading (OD-10).
* 3D toolpath strategies beyond those listed in Section 2.
* Probing, and direct communication with the machine controller.
* Importing other CAM tool libraries.
* Tool holder vendor catalogues.

---

## 11. Testing & Acceptance

### 11.1 Fixtures
* **F1 — 3-axis (S1):** one contour, one pocket with an island, one drill group (G81 and G83), two tools (one tool change), single setup.
* **F2 — 3+1 (S3):** two setups, one at A0 and one at A90, two tools across them.
* **F3 — Rejections:** a 3D operation; an unsupported cycle; an unknown `toolId`; a duplicate tool `number`; a setup rotated about Y; an arc with mismatched radius; retract below stock top; `z_transition` above `z_max_mm`; a non-orthonormal WCS; a commanded angle outside travel; an unknown strategy id; an out-of-range parameter; a `schemaVersion` above the supported one.

### 11.2 Golden test (F1)
* **Reference:** a hand-written `.nc` for F1 at `tpc/testdata/f1/F1-golden.nc`, with the fixture definition in `F1.md`. Checked against the Centroid CNC12 mill manual. Arc radii and sweeps were checked mechanically (12 arcs, no failures).
* **Review status: owner-reviewed (non-expert).** The owner is a hobbyist, not a CNC expert. This is not expert validation. Before the golden becomes the acceptance gate, a second review by someone experienced with the Centroid CNC12 is needed.
* **Regenerated (2026-12-11):** the golden is hand-written from `F1.md` and the rules in 7.1. It has the crescent loops (D-21), no M9 before M6 (D-17), and one rapid per move, expanded per axis (D-18). It is not copied from planner output. The live comparison passes (`f1_matches_golden`, 2026-12-11). Two planner defects found by the comparison are fixed:
  * the planner emitted a retract move (`G0 Z5`) before each clearance move, so every XY rapid had a redundant up-and-down pair. With `per_axis`, the emitter now does the lift. With `linear`, the planner still lifts to retract first, so a diagonal G0 never runs low over the part;
  * the planner emitted `M9` before `T2 M6`. D-17 rules this out. M6 stops coolant, and coolant is re-issued after it.
* **Comparison:** parse the reference and the output into motion segments (position, feed, modal G-code state).
* **Allowed differences:** header and footer text; G80 placement after cycles; tool-change block placement; arc format (I/J/K versus R, if the reference uses one and the output uses the other).

### 11.3 Unit tests
* **Arcs:** start, end, and center radius within and outside 0.001 mm; full circle is split; sweep over 180° is split; I/J/K sign and relative conversion.
* **Rotary angle:** θ at 0°, 90°, −90°, and 180°, including 180° with `n_y` of ±1e-16. All must normalise to 180°. Both `a_axis.sign` values. Travel check accepts equivalent angles (θ ± 360) and rejects out-of-travel angles.
* **WCS:** orthonormal and right-handed passes; a reflected matrix (determinant −1) is rejected.
* **Mode detection:** top-down, rotated about X, rejected about Y.
* **Tool change:** same tool (no change), tool change, tool change across a setup change.
* **Retract:** below stock top is rejected; at stock top is accepted.
* **Transition height:** `z_transition` is at or above the maximum YZ distance across all angles; above `z_max_mm` is rejected.
* **Pocket offsets:** no self-intersection; islands are respected; narrow loops are kept, not rejected (F1 crescents); the corner residual is reported as a warning.
* **Rapids:** `per_axis` emits the three-move sequence for an XY move and one move for a Z-only move (D-23); `linear` emits one move.
* **Cycles:** G98/G99 selection; G80 after each group.
* **Tool library:** duplicate `number` rejected; inch input converted to mm.
* **User folder:** seeding creates defaults and does not overwrite a user's edits. Profile ids cannot leave `profiles/`. Unknown keys in settings and UI state survive a save. A newer `schemaVersion` is refused.
* **Snapshots:** a project loads from its own copies alone. Refresh copies only the tools the operations use, in first-use order. A missing library tool is an error.
* **Parameters:** type, range, and allowed-value checks. A missing parameter with no default is rejected.
* **Defaults layers:** built-in, then preset, then project, then operation. Reset re-resolves a field. A later change to a preset does not alter a saved operation.
* **Round trip:** unknown keys at project, setup, operation, strategy, parameter, tool, and preset level survive load and save unchanged.
* **Versions:** a higher `schemaVersion` is rejected. A lower one is migrated on load.
* **Visibility:** `peck` is hidden for `G81` and is not validated for it.

### 11.4 Machine dry run (S3)
Every 3+1 program is dry-run on the machine (air cut, spindle off, or stock removed) before any cutting. The dry run verifies retract heights, A-index direction, and clearance of the spindle head, table, and chuck. The last of these is not covered by the stock-based transition rule (Section 5.3).

---

## 12. Implementation Milestones

**M0 — Feasibility spike**
* **Done:** OCCT binding pinned (`cadrum` 0.9.3). Builds on macOS. Loads and tessellates a STEP file. 8 geometry tests pass, including exact volume and a SolidCraft AP242 fixture.
* **Done:** SolidCraft `file.export_step` with `face_names` exports and reads back. The cylinder face names `F2:side` and `F3:side` are unchanged after H 20 → 24 mm, and the geometry follows. Planar face names were not checked.
* **Done (owner confirmed):** the Tauri v2 + Vue scaffold builds and `tauri dev` launches. It sends one mesh over binary IPC and draws it, and the on-screen PASS panel is confirmed.
* **Done (owner reviewed):** the hand-written golden `.nc` for F1 (`tpc/testdata/f1/`).
* OD-2, OD-8, and OD-9 are resolved (Section 14).

**M1 — Stage 1**
* Tool library, project file, contour, pocket (offsets), drill, G-code emitter with the Rhai post engine and the Centroid dialect script, viewport with toolpaths.
* Operation dialogs generated from parameter declarations (Section 8.4), with built-in defaults and per-operation edits. Presets and project defaults are read (Section 4.4, D-19).
* **Status (v3.10, M1 rework to 4.4):** not committed. Done: the user folder, profile and tool-library snapshots, settings and UI state (D-22). Done: strategy declarations and four-layer defaults (`strategy.rs`), load-time fill and validation, unknown keys kept at every level, the typed view the planner reads, and `new_operation`. F1 is split into one G81 and one G83 operation (OP03, OP04). No migrations exist yet: a lower `schemaVersion` is refused, not migrated. Presets are read by `load_preset` but the app does not call it yet. Not done: the operation dialog (8.4), and writing presets (S2). The golden is regenerated (11.2). The golden test passes after the two planner defects in 11.2 were fixed. Startup errors show only in the terminal, not in a dialog.
* Exit: F1 golden test passes (Section 11.2).
* Windows build check at M1 exit (OD-7).

**M2 — Stage 2**
* Stock heightfield, collision and holder checks, cycle-time estimate, full ingest validation, live SolidCraft sync (OD-3).
* Exit: F1 passes. Collision fixture passes.

**M3 — Stage 3**
* 3+1: mode detection, WCS and travel checks, transition retract, A-index emission, dry-run procedure.
* Exit: F2 and F3 pass unit and fixture tests. F2 passes the machine dry run.

**M4 — Stage 4**
* 4th-axis cylindrical wrapping (milling).
* Exit: per-feature fixtures.
* Lathe is not in M4 (OD-10).

---

## 13. Open Decisions

### 13.1 Open

| ID | Question | Status and default |
|---|---|---|
| **OD-3** | Live SolidCraft sync on macOS | Owner answer: STEP file only for now. Live sync is deferred until its transport is chosen. The `SolidCraftLive` implementation is blocked on this. |
| **OD-10** | Lathe turning and threading scope | Open. Default: deferred. Milling is the current focus. Lathe rules, Centroid lathe codes (G95/G96/G97), and G76 are unverified against lathe documentation. |
| **G18 arc sense** | Direction of G2/G3 in the ZX plane | Open. The Centroid manual notes that G2 in G18 runs counter-clockwise in XZ. Test before any non-XY arc is emitted (Section 14.3). |
| **OD-16** | Workholding library scope: which fixture types it holds, and which fields it records for each | Open. Decided when the item is scheduled (Section 5.5). Location is fixed by D-22. |
| **OD-17** | MCP server shape: separate server or part of the app, and which operations it exposes | Open. Decided when the item is scheduled (Section 9.4). |
| **OD-11** | Tool-setup sync with controller tool tables | Parked. Not scheduled. Evaluate after the S1 golden test. Samples in `Scrapbook/`; see Section 15. |

### 13.2 Answered (2026-12-11)

| ID | Question | Answer | Consequence in this spec |
|---|---|---|---|
| **OD-1** | Fusion's role | No Fusion dependency. | D-11. Golden references are hand-written. |
| **OD-2** | Stage 1 controller dialect | Centroid CNC12. | Rhai dialect script `centroid.rhai` (Section 7.3). |
| **OD-4** | Stock model and collision in S2 | Voxel heightfield, 0.1 mm grid. | Section 5.5. |
| **OD-5** | Pocketing strategies in S1 | Contour-parallel only. | Section 5.2. Zig-zag and adaptive are deferred. |
| **OD-6** | Geometry input in S1 | Explicit selection. | D-8. No feature recognition in S1. |
| **OD-7** | Platform order | macOS first. | Windows build check at M1 exit. |
| **OD-8** | SolidCraft repo pin | Pin `tangency-labs/solidcraft` to the M0 baseline SHA (or latest tag at M0 freeze). | Section 14.1. |
| **OD-9** | Overlap with SolidCraft's planned CAM | Separate app. | Section 14.2. |

### 13.3 Decided

| ID | Decision |
|---|---|
| **D-1** | ToolpathCraft emits its own G0. Fusion-style rapid restoration is removed. |
| **D-2** | The tool library is ToolpathCraft-native. No Fusion field names in any contract. |
| **D-3** | Retract below stock top is a reject for every operation. |
| **D-4** | Nose-radius compensation, when lathe is scoped, is applied by pre-offsetting paths. G41/G42 are not emitted. |
| **D-5** | Arcs sweeping more than 180°, and full circles, are split into pieces of at most 180° before emission. |
| **D-6** | The stock model is used only for collision checks. It is not a material-removal display. |
| **D-7** | `tool_axis` is fixed to WCS +Z until 5-axis is in scope. |
| **D-8** | Geometry references use SolidCraft persistent face names (SolidCraft source) or explicit picks (other sources). |
| **D-9** | A single rotated setup enters 3+1 mode. |
| **D-10** | Cycle time is ToolpathCraft's own estimate. The Fusion `estimatedTime` is not used. |
| **D-11** | ToolpathCraft has no runtime, API, file-format, or post-processor dependency on Autodesk Fusion. |
| **D-12** | The S1 dialect is Centroid CNC12. Arcs are emitted as incremental I, J, K only. |
| **D-13** | All controller flavours are Rhai scripts, from S1. The Rust core emits neutral motion blocks and does not format G-code. |
| **D-14** | The OCCT binding is `cadrum` 0.9.3, with a pinned crate version and prebuilt OCCT. |
| **D-15** | The tool number (`number`, the T word) stays on the tool. The pocket or bin is controller state and is not stored in the tool library. The S1 target is a carousel ATC, so the post emits `T<n> M6` and `G43 H<n>` with no pocket data. Random ATC (`Tnn M107` prefetch) is out of scope until decided. |
| **D-16** | Owner decision, 2026-12-11. CAM data stays in `project.tpc.json` beside the part (option A). It is not stored in SolidCraft's `.sc` container, and no SolidCraft plugin route is used. A later export or sync may revisit this. Libraries are covered by D-22. |
| **D-17** | M6 stops the spindle and coolant (GandMcodes §M06). No separate M9 is emitted before M6. The emitter re-issues spindle and coolant after M6 (Section 7.1). Architect's decision, 2026-12-11; the owner may override. Resolves the M9 part of OD-15. |
| **D-18** | The CNC12 profile uses `per_axis` rapids. The CNC12 G-code notes say the control moves Z separately (Z up first, Z down last). The emitter does not rely on that order, and `per_axis` keeps each rapid explicit. The F1 golden's rapid blocks change to match. Architect's decision, 2026-12-11; the owner may override. Closed 2026-12-11: the clearance hop at loop starts is kept. XY travel then runs at clearance height (25 mm, above every stock and fixture height), not at retract (5 mm, 5 mm above the stock top, which a fixture or clamp could reach). The hop does not rely on the controller's Z order. Resolves the rapid part of OD-15. |
| **D-19** | Operation model (Sections 4.4, 4.5, 8.4): per-strategy parameter declarations, dialogs generated from them, four-layer defaults, resolved values stored per operation, unknown keys preserved. Architect's decision, 2026-12-11; the owner may override. Resolves OD-12. Ranges are initial values. |
| **D-21** | F1 pocket crescent loops (OD-14) are kept and cut. A coverage check (stdlib script, scratch, not in the repo, 0.05 mm grid) found that the golden's loops leave 4.44 mm² of inner slivers per level. With the crescents added, the slivers are 0.00 mm². The crescents' tool envelope stays 2.4 mm inside the walls and 2.4 mm clear of the island, so the cut is legal. The narrow-loop reject (Sections 5.2, 6.1, 11.3) is removed. A centre loop is valid when it lies inside the allowed region, which the offset construction guarantees. Self-intersection stays a reject. Sharp inside corners leave a residual of about 7.7 mm² per level for the F1 pocket (grid check 8.4 mm², theory 7.73). S1 reports it as a warning (Section 6.2) and does not clear it. The golden's crescent blocks are written by hand from `F1.md`, then checked against the coverage result. Architect's decision, 2026-12-11; the owner may override. Resolves OD-14. |
| **D-23** | Z-only G0 is one move under `per_axis`. A G0 with no XY change has nothing to clear. Convention: the Centroid G0 description and the G28 note say Z moves separately (Z up first, Z down last), and the CNC12 mill manual (10.7.1) says the cutter rises first and plunges last. Clarifies the `per_axis` rule in D-18. Owner direction, 2026-12-11 ("follow the conventions"). |
| **D-22** | Owner direction, 2026-12-11. The tool library, machine profiles, presets, UI settings, and (once scheduled) the workholding library live in the OS user folder, not in a project: macOS `~/Library/Application Support/ToolpathCraft/`, Windows `%APPDATA%\ToolpathCraft\`. The folder name is set explicitly, not taken from the bundle identifier. A project keeps a snapshot of each tool and of its machine profile (Section 4.5), and the program is generated from the snapshot. This supersedes D-16 for libraries only. D-16 still holds for operations and the project file. |
| **D-20** | S1 pocketing is contour-parallel only (OD-5). Adaptive and trochoidal clearing come in S2, each with its own generator and parameter declaration. They need the S2 stock model for engagement checks. Architect's decision, 2026-12-11; the owner may override. Resolves OD-13. |

---

## 14. Resolution Record (2026-12-11)

### 14.1 OD-8: SolidCraft pin
* Pin `tangency-labs/solidcraft` to the exact M0 baseline commit SHA, or to the latest tagged release at M0 freeze.
* Record the SHA in `bridge-version.toml`.
* `Cargo.lock` records the SHA only if a SolidCraft crate is added as a git dependency. The bridge is MCP/JSON-RPC and adds no SolidCraft crate, so no `Cargo.lock` entry is expected.

### 14.2 OD-9: upstream CAM overlap (checked 2026-12-11)
* **#1153** "[RFC] Manufacture/CAM: 2.5D milling, toolpaths and G-code posts": open, RFC, labelled `priority:P3`.
* **#1621** "Research Request for Plugin: CAM (Machining & G-code)": open.
* **#9649** "A 2.5D CAM module for SolidCraft (starting with LinuxCNC)": open, `needs-triage`. An outside proposal. It is not accepted scope.
* There is no `crates/cam` upstream. `crates/engine-cam` and `crates/feature-cam` exist. Their contents were not reviewed.
* Upstream CAM is at proposal stage, not accepted scope. The overlap is real for 2.5D milling and G-code posts. ToolpathCraft's differentiators (4th-axis A rotary milling, a standalone Tauri/Vue workspace, and Rhai posts) do not appear in any upstream proposal reviewed.
* **Watch:** if #9649 or #1153 is accepted before M1, revisit OD-9.

### 14.3 Centroid CNC12 dialect: checked against local manuals
Sources: `CentroidDocumentation_MD/GandMcodes_md/GandMcodes.md` and `CentroidDocumentation_MD/centroid-cnc12-5.42+_mill-operator-manual_md`.

**Verified (milling):**
* G17 = XY, G18 = ZX, G19 = YZ.
* I, J, K are incremental from the start point: I = Xc − Xs (G17, G18), J = Yc − Ys (G17, G19), K = Zc − Zs (G18, G19).
* G93 inverse time: F = 1 / (minutes for the block). Modal until G94 (manual §12.41).
* G20 and G21 select the units the job file is read in, and do not change the control's native units.
* Mill G-code table includes G80–G85, G98, G99, G90, G93, G94, M3–M9, M6, and G43/G44 with H offsets.

**Open or conflicting:**
* **Lathe codes (OD-10):** G95, G96, and G97 do not appear in any local Centroid document. Lathe is deferred.
* **G76:** the mill manual lists G76 as Fine Bore (canned cycle), not threading. Threading is deferred with lathe (OD-10). G76 is not emitted in S1–S4.
* **G18 arc sense:** the manual notes that G2 in G18 moves counter-clockwise in the XZ plane. The `cw` flag mapping for any non-XY arc must follow this note. Test it before any non-XY arc is emitted.
* **Tool-change syntax:** verified (`T<n> M6`, GandMcodes §M06 and the 5.42+ manual's tool-change example).

### 14.4 `cavalier_contours` arc limit (docs.rs 0.7.0, checked)
* Bulge `tan(θ/4)` is limited to [−1, 1], i.e. at most 180° per segment. The 0.7.0 docs list this as a known limitation. The documented workaround is to chain segments.
* `parallel_offset()` requires every arc to be split before the call (D-5).
* Pin `cavalier_contours` 0.7.0. The README example calls `parallel_offset(0.2)` on a CCW polyline, and a positive value offsets inward. The full signature was not checked beyond that example.

---

## 15. Parked Idea: Tool-Setup Sync (OD-11, not scheduled)

**Status:** idea only. It is not in S1–S4 or M0–M4. Evaluate it after the S1 golden test passes (OD-11).

### 15.1 Idea
Sync the ToolpathCraft tool library with the tool table or tool library a controller already holds. Pull the pocket, offset, and description data a machine has. Push ToolpathCraft's tool definitions back, so the machine and the project agree on tool numbers, pockets, and offsets.

Sync would be file exchange (export and import of the controller's table or a snapshot file). It is not a live controller connection, so it does not conflict with the Section 2.2 non-goal on direct controller communication. It does touch the non-goal on importing other CAM tool libraries (see question 5 in 15.4).

### 15.2 Reference samples (`Scrapbook/`)
Three Rust fragments. None is compiled or wired in. All implement one trait with the same shape:
* `provider_id() -> &str`
* `pull_tools() -> Result<ToolLibraryDoc, ToolSyncError>`
* `push_tools(&ToolLibraryDoc) -> Result<(), ToolSyncError>`

| Sample | Provider | Format |
|---|---|---|
| `CentroidBridgeProvider.rs` | `centroid_cnc12` | JSON snapshot file (ToolpathCraft's own JSON, not a controller format) |
| `LinuxCncToolTableProvider.rs` | `linuxcnc_tbl` | LinuxCNC `.tbl` text (`T`, `P`, `D`, `Z`, `X`, `Q` words, `;` comments) |
| `Mach4TlsProvider.rs` | `mach4_tls` | `[ToolN]` sections with `Desc`, `Pocket`, `Height`, `HeightWear`, `Dia`, `DiaWear` keys |

The shared types (`ToolLibraryDoc`, `ToolEntry`, `ControllerOffsets`, `ToolCategory`, `Units`, `SyncSourceMeta`, `ToolSyncError`) are not defined in the samples. Section 4.3 defines ToolpathCraft's tool library. A sync would map `ToolEntry` onto that library plus a `controllerOffsets` block.

### 15.3 Review of the samples (2026-12-11)
1. **Centroid H and D numbers are not the tool number.** The Centroid sample sets `length_offset_num` and `diameter_offset_num` to `tool_num`. The CNC12 mill manual says the H and D numbers can be used independently, and the Tool Library holds a per-tool default H and D number (1–200). The provider must read these associations from the source. It must not infer them.
2. **The Centroid "push" writes ToolpathCraft's JSON, not a controller format.** It is a snapshot exchange only. The name should say so, or a real controller format is needed. The sample's header says the Centroid tool library format is "not well documented." The local CNC12 manual now documents the Tool Library and Offset Library fields. The snapshot file format is still undefined.
3. **LinuxCNC `X` sets the category to Turning.** In a `.tbl` file, `X` is an X-axis offset that any tool can carry. `Q` (orientation) is lathe-specific. Category should come from the library entry, not be inferred from which words are present.
4. **Pull and push are lossy.** The LinuxCNC push writes only `T`, `P`, `D`, `Z`, `X`, and `Q`. Other `.tbl` words are dropped on the next push. Mach4 writes only its six known keys. A sync must preserve fields it does not understand, or refuse to overwrite them.
5. **Errors are handled inconsistently.** Mach4 uses `unwrap_or` on numeric fields, so a malformed value becomes `0.0` without a message. LinuxCNC returns a parse error with a line number. The rule should be one: a parse error reports the line and field, and the pull is rejected.
6. **Push overwrites the controller file in place.** All three use `std::fs::write` on the target. There is no backup, atomic write, diff, or confirmation. A failed write can leave a truncated table. Before any push ships: a timestamped backup, a write to a temp file followed by rename, and a diff shown to the user for confirmation.
7. **Identity is the slot number.** Matching is by `tool_number`, the controller slot. Section 4.3 requires that number to be unique in the library. A sync must define a merge policy for two conflicts: a controller slot with no library entry, and two library entries claiming one slot.
8. **Unverified formats.** The Mach4 key names and the LinuxCNC word meanings were not checked against their documentation (none reviewed). The LinuxCNC parser slices the first byte of each token (`split_at(1)`), which panics on a non-ASCII first character. Use char-based splitting.
9. **Units.** The Centroid snapshot does not record its units. The caller passes `Units` in. The sync must record the units of the source file and convert on import.

### 15.4 Questions to evaluate later
1. **Transport for Centroid:** the CNC12 keeps its tool library on the control. What file export or transport does the control offer? Is a manual export enough for S1–S2, or is a live pull needed?
2. **Scope of the first version:** read-only import of a controller export, or two-way sync?
3. **Merge policy:** which side wins when a tool number, offset, or description conflicts? Which fields belong to ToolpathCraft (geometry, cutting data) and which to the controller (H and D values, wear, pocket)?
4. **Interaction with the non-goal:** if sync is adopted, Section 2.2's "importing other CAM tool libraries" becomes "importing and exporting controller tool tables only." The wording would need to change.
5. **Controller choice:** Centroid first (OD-2), or LinuxCNC or Mach4 as the first target?

### 15.5 Suggested first step (when picked up)
1. Confirm the Centroid CNC12 tool library export format from the manual and from a real export off the machine.
2. Build a pull-only, read-only prototype for one controller. Diff its output against the ToolpathCraft library. Do not write to the controller yet.
3. Add the backup and atomic write (point 6) before any push code exists.
