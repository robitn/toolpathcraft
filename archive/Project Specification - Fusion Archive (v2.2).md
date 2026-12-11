# Archive: Fusion-era design (v2.2)

> Archived 2026-12-11 when the project pivoted to ToolpathCraft. Superseded by `Project Specification.md`. Kept for reference only. Not normative.



# Prior Project - May Contain Useful Notes: Project Specification: Push-Driven Fusion-to-Tauri 2.5D CAM Stitcher & Simulator

**Status note (2026-12-10): pending rework, not yet started.** The project owner has decided to drop Autodesk Fusion as the upstream CAM source, because they believe the Fusion-based design conflicts with the Autodesk EULA. The stitcher is to be reworked to take its input from SolidCraft instead. Sections 1, 2 (Fusion add-in and `json_cl_export.cps`), 6.1 (Fusion field mapping) and 11 describe the superseded Fusion design and are kept for reference only. The rework is planned to start in a new session on 2026-12-11. Nothing in this document has been changed to match the SolidCraft design yet.

Version 2.2

**Revision notes (v2.2):**
- Documented the verified posting routes, output-folder limits, and the built-in `json.cps` format gaps (no rapid flag, modal feed, different arc records, personal fields in output).
- Documented verified WCS, stock, height, and unit behavior, and that relative-size stock has no stock solid.
- Added open decisions for the posting route, stock export, and WCS unit cross-check.

**Revision notes (v2.1):**
- Replaced the retired `CAM.postProcess` with the `NCProgram` posting route.
- Mapped tool fields to Fusion's tool JSON. Holder data confirmed as available.
- Added unverified-field items that need a sample document.

**Revision notes (changes from v1 to v2.0):**
- Collision and gouge verification moved entirely to Fusion. The stitcher no longer performs geometric collision, gouge, or holder checks, and no longer depends on parry3d.
- Fixed the A-axis angle formula and the 3+1 mode trigger.
- Tools are identified by Fusion GUID, not by tool number.
- Rapid restoration has a defined rule.
- Tool geometry, Fusion heights, and stock bounds are now exported and used.
- Platform-neutral staging, completion marker, and macOS/Windows targets.
- Added data contracts, machine profile, output rules, testing and acceptance criteria, and open decisions.

---

## 1. System Overview & Push Architecture

This system pairs Autodesk Fusion (upstream CAM planner, toolpath generator, and collision/gouge verifier) with a standalone Tauri + Rust + Vue desktop application that acts as a multi-tool stitcher, 3D viewer, and controller G-code post-processor.

**Responsibility split**
* **Fusion** generates toolpaths and performs all collision, holder, and gouge verification. Verification happens before push.
* **Fusion add-in** exports geometry, metadata, and per-operation motion data, and refuses to push unverified or stale operations.
* **Stitcher** orders and merges operations as Fusion produced them, restores rapid moves, inserts tool-change and setup-change blocks, and emits controller G-code. It does not re-check toolpath geometry for collisions or gouges.
* **Stitcher-generated motion** (transition retracts and A-axis indexing in 3+1 mode) is produced by conservative construction rules (Section 3.4), not by geometric checks. See Open Decisions.

**Operating modes**
* **Standard 3-Axis 2.5D (default):** For single-orientation parts (plates, enclosures, brackets, pockets, contours, hole cycles). No A-axis words, UI elements, or rotary geometry are emitted.
* **Indexed 3+1:** Entered automatically when any Setup is rotated about the machine X axis (Section 3.3). Inserts safe retracts and G0 A-index moves between setups.

### End-to-End Push Pipeline

```
[Autodesk Fusion — Manufacture Workspace]
   │  (User clicks "Send to CAM Stitcher"; Fusion verification must be current)
   ▼
[Fusion Python Add-In (Push Exporter)]
   ├── Validates every operation has a current, verified toolpath
   ├── Exports B-Rep Part & Stock ──► part.step, stock.step (AP214)
   ├── Extracts Setups, WCS, Tools, Heights & Stock Bounds ──► manifest.json
   ├── Posts each operation via json_cl_export.cps ──► op_01.json, op_02.json …
   ├── Writes completion marker last ──► push.complete
   └── Launches / Notifies Tauri App (passes staging directory path)
          │
          ▼
[Tauri Backend — Rust + OpenCascade (OCCT)]
   ├── Validates manifest and operation files
   ├── Tessellates STEP for display
   ├── Detects Mode: Standard 3-Axis vs. Indexed 3+1
   ├── Restores Rapids (G0), inserts Tool Changes (M6) and Setup/WCS changes
   ├── Inserts Transition Retracts & A-Axis Indexing (3+1 only)
   └── Emits Controller G-Code (.nc)
          │  (Binary IPC buffers & JSON state)
          ▼
[Tauri Frontend — Vue 3 + Three.js]
   ├── 3D Viewport (Part, Stock, Vise, Color-Coded Toolpaths, Cutter Playback)
   ├── Operation & Tool Tree
   ├── Timeline & DRO Bar
   └── Post-Processor Drawer & Validation Warnings
```

---

## 2. Component 1: Fusion Push Add-In & Custom Post-Processor

### 2.1 Manufacturing Toolbar Add-In (FusionPushCAM)

* **UI integration:** Adds a "Send to CAM Stitcher" button to Fusion's CAM Environment, under the CAM Action Panel toolbar.
* **Push execution flow:**
  1. **Validate.** Every operation in the document's setups must have a generated toolpath that is still valid (`Operation.hasToolpath` and `Operation.isToolpathValid`). If any operation fails this check, abort and list the operations by name. Nothing is exported.
  2. **Create staging folder.** Use the platform temp directory (`tempfile.gettempdir()` in Python), for example `<temp>/fusion_cam_push/<timestamp>/`. Do not hardcode `%TEMP%`.
  3. **Export geometry.** Write `part.step` (AP214). Write `stock.step` only when the Setup has stock solids (`Setup.stockSolids` is non-empty). A relative-size stock box has none (verified on `S1 Top`), so in that case the stock is described only by its box in the manifest.
  4. **Write manifest.** Write `manifest.json` (schema in Section 6.1).
     * **WCS:** `Setup.workCoordinateSystem` is a 4×4 matrix in cm. Operation coordinates in the post output are already WCS-relative (verified: the section record has identity axes and origin 0), so the stitcher uses those coordinates directly.
     * **Stock box:** Setup stock parameters `stockXLow`, `stockXHigh`, `stockYLow`, `stockYHigh`, `stockZLow`, `stockZHigh` (mm, WCS). The post output's `stock-lower-*` and `stock-upper-*` fields match them.
     * **Heights:** Each height has a `_mode`, `_offset`, and `_value` (for example, `retractHeight_mode = 'from stock top'`, `retractHeight_offset = 5mm`). The add-in resolves each one to an absolute WCS Z from its reference (`from stock top`, `from surface top`, `from top`, or `from retract height`) plus the offset, and writes the result. Heights are `clearanceHeight_*`, `retractHeight_*`, `feedHeight_*`, `topHeight_*`, and `bottomHeight_*`.
     * **Units:** The API works in cm. Parameter expressions without a unit suffix are in mm. The add-in converts everything to mm.
     * **Tools:** Tool geometry comes from `Tool.toJson()` (Section 6.1). The operation's tool GUID matches its library entry (verified).
     * **Estimated time:** `CAM.getMachiningTime(operations, feedScale, rapidFeed, toolChangeTime)`. `rapidFeed` comes from the machine profile. The call returns a `MachiningTime` object (its fields are not yet read).
  5. **Post operations.** Verified in Fusion build 2707.1.23:
     * **Legacy route (use for Milestone 1):** `CAM.postProcess` is marked retired, but it still runs. With a `PostProcessInput`, it writes to a chosen output folder and runs `json.cps` correctly. Re-test it after every Fusion update.
     * **NCProgram route (not yet usable for the custom post):** `NCProgram.postProcess` runs, but it writes `<program number>.nc` into the user's default NC Programs folder, with no output-folder control. It posts through the setup's machine, and the test setup had no machine. Whether a machine can be set to `json_cl_export.cps` is untested.
     * Write `op_01.json`, `op_02.json`, and so on, zero-padded, in operation order.
  6. **Write completion marker.** Write an empty `push.complete` file last. The stitcher ignores any staging folder that lacks this marker.
  7. **Launch or notify.** Launch the Tauri binary with `--import <staging_dir>`. If it is already running, `tauri-plugin-single-instance` forwards the arguments and the app emits a `fusion-push-received` event to reload the active project.
* **Failure handling:** If any step fails, delete the partial staging folder and show an error in Fusion. Do not launch the app.

### 2.2 Custom JSON Post-Processor (json_cl_export.cps)

Captures raw cutter-location (CL) events before any arc approximation.

**Conventions**
* All coordinates are absolute, in the operation's Setup WCS. Every move carries full X, Y, and Z. There is no modal state to reconstruct downstream.
* Feeds are in mm/min. Values are in mm.
* **Rapids must be tagged explicitly.** Fusion's built-in `json.cps` (verified) writes rapid and linear moves as the same record type, uses modal `f` records for feed, and writes arcs as `c`/`e`/`n`/`a` records. The custom post must emit the primitives below with the feed on each move. Do not reuse the built-in format.
* **Personal fields are stripped.** Fusion's built-in `json.cps` writes the user's email, display name, username, hostname, and document web URL into every output file. The custom post omits all of them, since the stitcher does not need them.

**Motion primitives**
* `rapid`: `{ "type": "rapid", "end": [x, y, z] }`
* `linear`: `{ "type": "linear", "end": [x, y, z], "feed": f64 }`
* `arc`: `{ "type": "arc", "plane": "XY" | "XZ" | "YZ", "cw": bool, "end": [x, y, z], "center": [i, j, k], "radius": f64, "feed": f64 }`. `center` is absolute in WCS. Preserves true circular arcs.
* `cycle`: `{ "type": "cycle", "cycle": "G81" | "G82" | "G83" | "G84" | "G85", "position": [x, y], "rPlane": f64, "zBottom": f64, "peck": f64, "dwell": f64, "retractMode": "G98" | "G99", "feed": f64 }`

**Per-operation header** (fields written at the top of each `op_XX.json`)
* `opId`, `name`, `setupId`, `toolGuid`
* `spindleRpm`, `coolant` (`"off" | "flood" | "mist" | "through" | "air"`)
* `heights`: `clearance`, `retract`, `feed`, `top`, `bottom` (from Fusion operation heights)

Tool geometry is stored once in the manifest and referenced by `toolGuid`. It is not repeated per operation.

---

## 3. Component 2: Tauri Rust Backend (src-tauri)

### 3.1 Core Rust Crate Stack

* **Desktop & IPC:** `tauri` (v2), `tauri-plugin-single-instance`, and binary `tauri::ipc::Response` for raw buffer transfer.
* **B-Rep & Meshing:** `opencascade` or `cadrum` to ingest `part.step` and `stock.step` and generate display meshes (`BRepMesh_IncrementalMesh`). Used for **display only**. Not used for collision or gouge checks.
* **Math & Transforms:** `nalgebra` for WCS-to-machine transforms and the A-axis rotation.
* **Serialization:** `serde` and `serde_json` for `manifest.json` and `op_XX.json`.
* **Not used:** `parry3d` and any BVH or collision library. Geometric verification is Fusion's responsibility.

### 3.2 Ingest & Validation

On import, the stitcher must reject the push with a specific error if any of the following fail:
* `push.complete` is missing.
* `manifest.json` `schemaVersion` is unknown.
* Any operation references a `setupId` not present in `setups`, or a `toolGuid` not present in `tools`.
* Any operation `type` is not in `allowed_op_types` (Section 5). The error names the operation.
* Any cycle is not in the supported set (G81 through G85).
* Any arc plane is not XY, XZ, or YZ.
* Any arc's `end` and `center` distances from the center differ by more than 0.001 mm.
* The same tool `number` maps to more than one `toolGuid` in the push. Tool number is a machine slot, and two tools cannot share one.

Warnings (push proceeds):
* Engaged length exceeds flute length minus `flute_margin_mm` (Section 3.5).

### 3.3 Mode Detection & Indexing Geometry

For each Setup, take the Z-axis of its WCS in machine frame, `n = (n_x, n_y, n_z)`, from the manifest.

1. **Top-down Setup:** `|n_y| ≤ tol` and `n_z ≥ 1 − tol`, where `tol` is derived from `angle_tolerance_deg` in the machine profile.
2. **A-angle:** `θ_A = atan2(−n_y, n_z)`, in degrees, in the range (−180°, 180°]. This gives 0° for the default orientation and a positive value for a right-hand rotation about +X. Multiply by `a_axis_sign` from the machine profile to match the controller's A convention.
3. **Mode rules:**
   * All Setups top-down → **3-Axis mode.** No A words, rotary geometry, or A readouts are emitted.
   * Any Setup with `|n_x| > tol` (rotation about Y or an arbitrary axis) → **reject the push.** Message: "Only rotation about the machine X axis is supported."
   * Otherwise, if any Setup has `|θ_A| > angle_tolerance_deg` → **Indexed 3+1 mode.** A single rotated Setup is sufficient to enter this mode. See Open Decisions.
4. **Travel check:** Every non-zero `θ_A` must fall within the machine's A travel in the profile. Otherwise reject the push.

**Coordinate convention (adopted for v2):** Each Setup's WCS origin lies on the rotary axis when the table is at that Setup's A angle. Operation coordinates are therefore emitted unchanged in WCS coordinates. Between Setups, only the A word and the WCS selection (G54–G59) change. The rotary centerline position in machine coordinates is stored in the machine profile. This convention must be confirmed for the specific machine (Open Decisions).

### 3.4 Stitching Engine

**Ordering**
* Operations are emitted in the Fusion sequence order. The stitcher never reorders operations.

**Tool identity and changes**
* Tool identity is `toolGuid`. The controller slot is the tool's `number`.
* Emit `M6 T<number>` and `G43 H<number>` when the `toolGuid` changes between consecutive operations, and before the first operation.
* Consecutive operations with the same `toolGuid` do not emit a tool change, even across a Setup change in 3+1 mode.
* Spindle speed (`S`) and spindle start (`M3`/`M4`) are emitted on tool change or when `spindleRpm` changes. Coolant (`M7`/`M8`/`M9`) is emitted when `coolant` changes.

**Rapid restoration rule**
* A `linear` move is converted to `G0` only if all of the following are true:
  1. `feed ≥ rapid_feed_threshold` (machine profile).
  2. Both endpoints have Z ≥ the operation's `heights.retract`.
* Conversion changes only the feed mode. It does not change the endpoints or the path geometry.
* Fusion's native `rapid` moves are always emitted as `G0`.

**Setup changes**
* A Setup change emits, in order: transition retract, A index (3+1 only, and only when `θ_A` changes), WCS selection, then the first move of the next operation.

**Transition retract (3+1 only)**
* Before any A move, the tool retracts to a machine Z height of:
  `z_transition = rotary_center_z + R_max + retract_margin_mm`
* `R_max` is the largest distance from the rotary axis to any stock corner, across all Setups. The distance is computed in the YZ plane from the rotary axis, using the stock box from each Setup.
* Because rotation about the rotary axis preserves that distance, `z_transition` clears the stock at every A angle. This is a conservative construction, not a geometric check.
* The retract is emitted using the profile's `retract_style` (`G53 G0 Z0` or clearance plane).

**Canned cycles**
* Emit `G98` or `G99` according to `retractMode`, then the cycle word with `R`, `Z`, `Q`, `P`, and `F`. Emit `G80` after the cycle group.

**Arcs**
* Emit `G17`, `G18`, or `G19` before arcs according to the arc's `plane`. Return to `G17` after any non-XY arc.
* Arc format (`I/J/K` or `R`) is set by `arc_format` in the machine profile.

**Program structure**
* Program header, footer, and modal reset blocks are generated from the selected dialect (Section 5).

### 3.5 2.5D Parameter Validation

These are parameter sanity checks, not geometric checks.

* **Flute engagement:** For each operation, `engaged_length = stock_top_z − min_cut_z`, where `min_cut_z` is the lowest Z of any cutting move in the operation and `stock_top_z` is the top of the Setup's stock box, in WCS. If `engaged_length > flute_length − flute_margin_mm`, emit a warning naming the operation.
* **Retract sanity:** `heights.retract` must be at or above `stock_top_z`. If not, emit a warning naming the operation.

### 3.6 Binary Streaming

* Tessellated meshes are sent to Vue as Float32Array vertex and normal buffers.
* Toolpath vertex buffers are sent in the same raw binary response format.
* Transfers use binary `tauri::ipc::Response` to avoid JSON encoding overhead. Each transfer still copies into a JavaScript ArrayBuffer, so it should not be described as zero-copy.

---

## 4. Component 3: Vue 3 + Three.js Frontend (src/)

### 4.1 3D Simulation Viewport

* **Default 3-Axis view:** `part.step` (solid shaded), `stock.step` (semi-transparent box or solid), and an optional vise or workholding reference plane. Rotary chuck geometry is hidden unless 3+1 mode is active.
* **Toolpath layer:**
  * G0 rapids: dashed yellow.
  * G1 cuts: solid blue.
  * G2/G3 arcs: green, drawn as sampled 3D points on the arc's plane. `EllipseCurve` is 2D and is not used.
  * Lines are batched into a single `BufferGeometry` per operation for performance.
* **Validation overlay:** Warnings from Section 3.2 and 3.5 are shown as markers at the affected operation's first move. These are not collision indicators.
* **Animated cutter:** Tracks a tool and holder assembly along the active path during playback. This is visualization only.

### 4.2 Vue UI Panels

* **Operation & Tool Tree (left):** Operations grouped by tool (`toolGuid`, labeled with number and name), estimated cycle time, and visibility toggles. A-axis angle badges appear only in 3+1 mode.
* **Timeline & DRO Bar (bottom):** Play/pause, speed multiplier, single-block stepping, and live X/Y/Z readout. A readout appears only in 3+1 mode.
* **Playback linkage:** Each output G-code line maps to a segment with a line index and operation ID. Scrubbing highlights the corresponding G-code line, and selecting a G-code line moves the scrubber.
* **Cycle time:** Sum of Fusion's per-operation `estimatedTime`, plus stitcher-inserted moves at `rapid_feed` from the profile. Labeled "estimate."
* **Post-Processor Drawer (right):** Dialect, retract style (`G53 G0 Z0` vs. clearance plane), arc format, and export of the final `.nc` file.

---

## 5. Machine & Post Profile

A JSON file per machine, selected in the Post-Processor Drawer. Fields:

| Field | Purpose | Default |
|---|---|---|
| `dialect` | `centroid_cnc12` \| `linuxcnc` \| `mach4` | — |
| `rapid_feed` | Machine max rapid, used for cycle-time estimates | — |
| `rapid_feed_threshold` | Minimum feed for a linear move to be restored to G0 | `rapid_feed` |
| `retract_style` | `G53_G0_Z0` \| `clearance_plane` | `G53_G0_Z0` |
| `arc_format` | `IJK` \| `R` | `IJK` |
| `a_axis.enabled` | Allows 3+1 mode | `false` |
| `a_axis.sign` | `+1` or `-1`, controller A convention | — |
| `a_axis.travel_deg` | `[min, max]` A travel | — |
| `rotary_center_mm` | Machine XYZ of the rotary axis centerline at A0 | — |
| `retract_margin_mm` | Margin above stock for transition retracts | `5.0` |
| `flute_margin_mm` | Margin for flute-engagement warning | `1.0` |
| `angle_tolerance_deg` | Tolerance for top-down and A = 0 tests | `0.1` |
| `allowed_op_types` | Fusion operation types accepted (2.5D) | 2D Contour, 2D Pocket, 2D Adaptive, Face, Slot, Drilling, Tapping, Bore |

---

## 6. Data Contracts

### 6.1 manifest.json (schemaVersion 1)

```json
{
  "schemaVersion": 1,
  "units": "mm",
  "part": "part.step",
  "stock": "stock.step",
  "tools": [
    {
      "guid": "…",
      "number": 3,
      "type": "flat_endmill",
      "diameter": 6.0,
      "cornerRadius": 0.0,
      "fluteLength": 18.0,
      "shoulderLength": 12.0,
      "overallLength": 50.0,
      "shankDiameter": 6.0,
      "holder": {
        "gaugeLength": 38.1,
        "segments": [
          { "height": 17.46, "lowerDiameter": 47.0, "upperDiameter": 47.0 }
        ]
      }
    }
  ],
  "setups": [
    {
      "id": "S1",
      "name": "Top",
      "wcsSlot": "G54",
      "wcs": { "origin": [0, 0, 0], "x": [1, 0, 0], "y": [0, 1, 0], "z": [0, 0, 1] },
      "stockBox": { "min": [-50, -30, -10], "max": [50, 30, 20] }
    }
  ],
  "operations": [
    {
      "id": "OP01",
      "name": "Pocket 1",
      "setupId": "S1",
      "toolGuid": "…",
      "type": "2D Pocket",
      "file": "op_01.json",
      "estimatedTime": 312.5,
      "heights": { "clearance": 25, "retract": 22, "feed": 21, "top": 20, "bottom": 5 }
    }
  ]
}
```

* **Field mapping from `Tool.toJson()`:** `diameter` ← `geometry.DC`, `cornerRadius` ← `geometry.RE`, `fluteLength` ← `geometry.LCF`, `shoulderLength` ← `geometry.LB`, `overallLength` ← `geometry.OAL`, `shankDiameter` ← `geometry.SFDM`, `guid` ← `guid`. The tool `number` comes from the post-process settings (`post-process`, field to be confirmed in Milestone 0).
* **Units:** Library values can be in inches (`unit` field). The add-in converts everything to mm before writing the manifest.
* **Holder:** `holder` is present when the tool has a holder assigned. Confirmed in the local tool library: it carries `gaugeLength` and a stepped `segments` profile. Holder data is used only for the viewport's cutter and holder display. It is never used for collision checks, which are Fusion's responsibility.
* `stockBox` is expressed in the Setup's WCS.

### 6.2 op_XX.json (schemaVersion 1)

```json
{
  "schemaVersion": 1,
  "opId": "OP01",
  "spindleRpm": 12000,
  "coolant": "flood",
  "moves": [
    { "type": "rapid", "end": [0, 0, 25] },
    { "type": "linear", "end": [0, 0, 20], "feed": 500 },
    { "type": "arc", "plane": "XY", "cw": true, "end": [10, 0, 5], "center": [5, 0, 5], "radius": 5.0, "feed": 800 },
    { "type": "cycle", "cycle": "G83", "position": [10, 10], "rPlane": 2, "zBottom": -15, "peck": 3, "dwell": 0, "retractMode": "G98", "feed": 300 }
  ]
}
```

---

## 7. Testing & Acceptance

### 7.1 Fixtures
* **F1 — 3-axis:** One pocket, one contour, one drilling operation, one tool change, single Setup.
* **F2 — 3+1:** Two Setups, one at A0 and one at A90, with two tools across them.
* **F3 — Rejections:** A 3D operation, an unsupported cycle, an unknown `toolGuid`, a tool number mapped to two GUIDs, a Setup rotated about Y, and a push without `push.complete`.

### 7.2 Golden comparison (F1)
* Post F1 natively in Fusion with the same dialect and compare the stitched `.nc` against Fusion's native output.
* Parse both into motion segments (position, feed, and modal G-code state).
* The only allowed differences are: converted rapids (linear → G0, same endpoints), tool-change blocks, `G80` after cycles, and header and footer text.

### 7.3 Unit tests
* `θ_A` at 0°, 90°, −90°, and 180°, with both `a_axis.sign` values.
* Mode detection across top-down, rotated, and rejected Setups.
* Tool-change emission: consecutive same GUID (no change), GUID change (change), GUID change across a Setup change.
* Rapid predicate: below threshold (not converted), above retract (converted), below retract (not converted).
* Arc endpoint radius validation: within and outside 0.001 mm.
* Transition height: `z_transition` is at or above the stock's maximum YZ-distance across all angles.

### 7.4 Machine dry run
* Every 3+1 program is dry-run on the machine (air cut, with the stock removed or the spindle off) before any cutting. The dry run verifies retract heights and A-index direction.

---

## 8. Platform Requirements

* **Targets:** macOS and Windows, matching Fusion's supported hosts.
* **Staging paths:** Platform temp directory via `tempfile.gettempdir()`. All manifest file references are relative to the staging folder.
* **Launch:** The add-in launches the app through the path appropriate to each OS. On macOS, the bundle is launched, not the inner binary, so the single-instance handoff works with the bundle identifier. Both paths are verified in Milestone 0.
* **Build:** OCCT must build for both targets (Milestone 0).

---

## 9. Out of Scope

* Collision, holder, and gouge verification (performed in Fusion).
* 3D toolpath strategies (anything outside the allowed 2.5D operation types).
* Probing, multi-axis beyond 3+1, and rotation about axes other than X.
* Material-removal simulation.
* Direct communication with the machine controller.
* Toolpath generation (performed in Fusion).

---

## 10. Implementation Milestones

0. **Milestone 0 — Feasibility Spike**
   * Build OCCT and load and tessellate one STEP file on macOS and Windows.
   * Test the `--import` handoff and single-instance forwarding on both platforms.
   * Confirm the manifest fields against a sample document with a generated operation. Done for `S1 Top` / `Face Top` in the NEMA_34 Mount Adapter document (Section 11). Remaining: a stock solid for `stock.step`, and the custom post through the chosen route.
   * Run `json_cl_export.cps` on one operation and confirm the output.

1. **Milestone 1 — Fusion Push Bundle**
   * Build the FusionPushCAM add-in button and `json_cl_export.cps`.
   * Export `part.step`, `stock.step`, `manifest.json`, and `op_XX.json` to the staging folder on click.
   * Acceptance: a push produces a complete staging folder with the marker. Stale or unverified operations block the push.

2. **Milestone 2 — Tauri Single-Instance & 2.5D Stitcher**
   * Scaffold the Tauri v2 + Vue app and ingest the staging folder.
   * Implement validation (Section 3.2), rapid restoration, tool and WCS changes, canned cycles, and G2/G3 output with G17–G19.
   * Acceptance: F1 passes the golden comparison (Section 7.2).

3. **Milestone 3 — Three.js Binary Viewport**
   * Stream meshes and toolpaths over binary IPC into Vue.
   * Implement cutter playback, the G-code linkage, and validation overlays.
   * Acceptance: F1 renders with correct arc orientation in all three planes.

4. **Milestone 4 — 3+1 Auto-Indexing & Parameter Validation**
   * Implement mode detection, A-angle computation, transition retracts, and A-index emission.
   * Implement the flute-engagement and retract-sanity warnings.
   * Acceptance: F2 and F3 pass their unit and fixture tests (Section 7). F2 passes a machine dry run (Section 7.4).

---

## 11. Open Decisions

These need confirmation before or during Milestone 4. Defaults are used until changed.

1. **Single rotated Setup.** Default: a single rotated Setup enters 3+1 mode. Alternative: require two or more.
2. **Rotary convention.** Default: each Setup's WCS origin lies on the rotary axis at that Setup's A angle, so op coordinates are emitted unchanged. Confirm for the target machine, along with `a_axis.sign` and `rotary_center_mm`.
3. **Verification of transition moves.** The transition retracts and A-index moves are not checked by Fusion. Default: conservative construction (Section 3.4) plus a machine dry run. Alternative: add them to Fusion's verification, which would require Fusion-side operations.
4. **Display mesh source.** Default: OCCT tessellation. Alternative: export a mesh from Fusion alongside the STEP files.
5. **Holder data.** Resolved. The operation tool carries the same holder data as its library entry, including `holder` segments and `tool_holderGaugeLength` (verified on `Face Top`).
6. **Rapid feed threshold.** Default: `rapid_feed` from the profile. Confirm the value per machine.
7. **Verified manifest fields.** Checked on `S1 Top` / `Face Top` (2.5" face mill, Face strategy, generated and valid): height parameter names, modes, and offsets; the WCS matrix; the stock box; tool GUID and holder data; the post output's stock and section fields; and a per-operation post to JSON through the legacy route. The test setup used a relative-size stock box, so no stock solid exists.
8. **Posting route.** Default: legacy `CAM.postProcess` for Milestone 1. Alternative: `NCProgram` once a setup can select the custom post and set an output folder. Decide before Milestone 1.
9. **Stock export.** Default: describe stock by its box in the manifest and skip `stock.step` for relative-size stock. Alternative: give the Setup a stock solid so `stock.step` can be exported.
10. **Unit cross-check.** The Setup WCS origin from the API (cm) and the `fcs` origin in the post's section record are not yet reconciled. The stitcher uses the post's WCS-relative coordinates, so this does not block Milestone 1, but the manifest's WCS origin should be checked before it is relied on.
