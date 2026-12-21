# Contour pick modes Implementation Plan

> **For agentic workers:** Executed inline in this session (native), task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A contour takes one of two picks. A bottom perimeter edge loop cuts the outside profile from the stock top to that Z. A floor face clears everything inside its outline down to that Z, keeping islands standing, with each island avoided only at the levels where it stands (spec D-88).

**Architecture:** The pick kind is stored on the geometry (`pick`: `edge` or `floor`). The floor pick is planned by the pocket's level planner, now given per-level island footprints. Each island stores its top Z from the model. The edge pick keeps today's outside offset, with a new model check that refuses an overhang above the loop.

**Tech Stack:** Rust (tpc-core, tpc-geom, src-tauri), Vue 3 + TypeScript (`tpc/src`), cargo test, cargo clippy, vue-tsc.

**Spec:** `Project Specification.md`, D-88 (v4.89), with D-81 and D-87 item 3 superseded for contour.

## Global Constraints

- Tolerance for loop and model comparisons: 0.01 mm (spec 4.6, check 2).
- Stored key names are camelCase: `pick` (`"edge"` | `"floor"`), `islandTops` (array of Z, parallel to `islands`).
- A geometry with no `pick` plans as `edge` (today's outside cut). A geometry with no `islandTops` treats every island as full height (today's behaviour). No existing file's output changes.
- The F1 golden (`tpc/testdata/f1`, `golden_f1.rs`) stays green with no change to its expected file.
- Keep the uncommitted D-87 edits in `plan.rs`, `strategy.rs`, `project.rs`, `tpc-geom/src/offset.rs`. Build on them.
- No commit unless asked. No file in `testdata/` is created or changed except what the golden needs (none).

## Review Focus

1. A floor-picked island whose top is below the stock top: the stock above it is cut to the floor. Test in Task 3.
2. An island that stands to the stock top: it is avoided at every level. Test in Task 3.
3. An edge-picked contour with the model wider above the bottom loop: refused with a reason naming the overhang. Test in Task 5.
4. A legacy contour with no `pick` key: outside cut, output unchanged. Test in Task 3 and the golden.
5. A floor pick on a face with no islands: the whole outline is cleared to the floor. Test in Task 3.

---

### Task 1: Spec entry D-88

**Files:**
- Modify: `Project Specification.md` (header version, revision note v4.89, Section 5.2 contour line, Section 7 `contour` row, Section 13 D-81, D-87 item 3, new D-88)

**Interfaces:**
- Consumes: none.
- Produces: D-88 text, which Tasks 2 to 6 implement.

- [ ] **Step 1: Write D-88** as the decision row in Section 13, after D-87. Text: contour pick modes (edge = outside profile, floor = clear with islands, island tops, overhang refusal, legacy default `edge`). Mark it "Owner direction, 2026-12-19" and "owner chose A, 2026-12-19".
- [ ] **Step 2: Supersede** D-81's contour rules and D-87 item 3 by a one-line amendment in each row ("Amended by D-88").
- [ ] **Step 3: Version** header to v4.89 and a revision note at the top of the notes list.
- [ ] **Step 4: Verify** with `grep -n "D-88" "Project Specification.md"` and `grep -n "v4.89" "Project Specification.md"`. Expected: each prints the new lines.

---

### Task 2: Geometry fields

**Files:**
- Modify: `tpc/crates/tpc-core/src/project.rs` (struct `Geometry`, near line 216)
- Modify: every `Geometry { ... }` literal (grep `Geometry {` in `tpc/crates`, `tpc/src-tauri`); `command.rs` test helpers at ~1700 and ~1705 need the new fields.
- Test: `project.rs` tests module

**Interfaces:**
- Produces:
  - `pub enum PickKind { Edge, Floor }`, serde `rename_all = "lowercase"`, so `"edge"` and `"floor"`.
  - `Geometry.pick: Option<PickKind>`, `#[serde(default, skip_serializing_if = "Option::is_none")]`.
  - `Geometry.island_tops: Vec<f64>`, `#[serde(default, skip_serializing_if = "Vec::is_empty")]`, camelCase `islandTops`.

- [ ] **Step 1: Write the failing test**: a `Geometry` JSON with no `pick` or `islandTops` deserializes to `pick == None` and `island_tops` empty; one with `"pick":"floor","islandTops":[2.0]` round-trips.
- [ ] **Step 2: Run** `cargo test -p tpc-core project` and confirm it fails to compile or fails.
- [ ] **Step 3: Add** the enum and fields; fix the struct literals.
- [ ] **Step 4: Run** `cargo test -p tpc-core` and confirm it passes.

---

### Task 3: Planner: floor clearing, per-level islands, legacy default

**Files:**
- Modify: `tpc/crates/tpc-core/src/plan.rs` (`loops_for_op` at ~263, the emit loop at ~170)
- Modify: `tpc/crates/tpc-core/src/strategy.rs` only if the Passes visibility rule needs `stepover` shown for a floor-picked contour (see Step 4).
- Test: `plan.rs` tests module

**Interfaces:**
- Consumes: `Geometry.pick`, `Geometry.island_tops` (Task 2); `pocket_levels_sided` (tpc-geom).
- Produces:
  - `struct Pass { z: f64, loops: Vec<Pline> }` (private to `plan.rs`).
  - `fn loops_for_op(...) -> Result<Vec<Pass>, String>`, one pass per depth, in depth order.
  - The emit loop iterates passes; `is_last` is the last loop of the last pass.

- [ ] **Step 1: Write failing tests** in `plan.rs`:
  - `a_floor_contour_clears_inside_and_keeps_the_island`: outline 30 × 20, one island circle r 3, `islandTops` = [stock top], floor Z -4, stepdown 2, stepover 2.4. Assert the tool path at Z -2 and Z -4 never enters the island footprint + tool radius, and that the cut covers the centre of the outline outside the island.
  - `an_island_below_the_stock_top_is_cut_above_its_top`: same, island top Z -2. Assert the level at Z 0 cuts through the island footprint (path enters it), and the level at Z -2 does not.
  - `a_floor_pick_with_no_islands_clears_the_whole_outline`: no islands; assert the path reaches the outline centre at each level.
  - `a_contour_with_no_pick_key_cuts_outside_as_before`: outline only, no `pick`; assert the path lies outside the outline (existing test shape).
- [ ] **Step 2: Run** `cargo test -p tpc-core plan` and confirm the new tests fail.
- [ ] **Step 3: Implement.** For `Kind::Contour` with `pick == Some(Floor)`: `loops_for_op` builds, per depth `z`, the pocket levels using only the islands with `island_top > z + 0.01` (missing `islandTops` entry counts as full height). Reuse `pocket_levels_sided`, which takes the islands for one call; call it once per distinct active-island set. `Pick None` or `Edge`: the existing outside offset, one pass per depth. `Kind::Pocket`: the same per-level island rule as a floor contour, so both share one planner.
- [ ] **Step 4: Visibility.** Show `stepover` on the Passes group for a contour whose `pick` is `floor`, as well as for `roughing == stockEdge`. If the current visibility rule is in `strategy.rs` (~line 662), extend it there; `roughing` is not offered for a floor pick.
- [ ] **Step 5: Run** `cargo test -p tpc-core` and `cargo test -p tpc-core --test golden_f1` (or the golden's package if it lives in tpc-post: `cargo test -p tpc-post golden`). Expected: all pass; the F1 golden unchanged.

---

### Task 4: Picks: floor island tops, edge loop pick

**Files:**
- Modify: `tpc/crates/tpc-geom/src/faces.rs` (new `island_top(...)`)
- Modify: `tpc/src-tauri/src/project_commands.rs` (`FloorPick` at ~1127, `pick_floor_in` at ~1161; new `pick_edge_loop_in` and `pick_edge_loop` command)
- Modify: `tpc/src-tauri/src/main.rs` (register `pick_edge_loop` near line 261)
- Restore from git: `git show 6f3bc81:tpc/src-tauri/src/project_commands.rs` (the removed edge-pick function) and `git show 6f3bc81:tpc/crates/tpc-geom/src/edges.rs` (`chain_of`, `loop_vertices`). Use them as the base; do not reintroduce the removed face-free code paths.
- Test: `project_commands.rs` tests module

**Interfaces:**
- Produces:
  - `tpc_geom::faces::island_top(faces: &[ModelFace], island: &[[f64; 3]], bottom: f64) -> Option<f64>`: the maximum `z_max` of the model faces with `z_max > bottom + 0.01` whose edge points all lie inside or on the island loop (0.01 mm); `None` when no face qualifies.
  - `FloorPick` gains `island_tops: Vec<f64>`; `pick_floor_in` fills it (`None` maps to the stock top, which the caller supplies; if the caller has no stock top, `f64::INFINITY`, which keeps the island at every level).
  - `pub fn pick_edge_loop_in(slot: &Option<Session>, edge: usize) -> Result<EdgeLoopPick, String>` with `EdgeLoopPick { outline: Vec<[f64; 3]>, bottom: f64 }`, where `bottom` is the lowest Z of the loop. Refuses a non-pickable edge with the reason.
  - Tauri command `pick_edge_loop(edge: usize, state) -> Result<EdgeLoopPick, String>`.

- [ ] **Step 1: Write failing tests**:
  - `a_floor_pick_on_a_boss_face_stores_the_boss_top_as_its_island_top` (use the F1 or a boss fixture already in `testdata`; assert `island_tops[0]` equals the boss top Z within 0.01).
  - `an_edge_pick_on_the_bottom_perimeter_gives_the_outline_and_the_bottom_z`.
  - `an_edge_pick_on_a_non_loop_edge_is_refused`.
- [ ] **Step 2: Run** `cargo test -p app project_commands` (the src-tauri package name: check `tpc/src-tauri/Cargo.toml`) and confirm they fail.
- [ ] **Step 3: Implement** the pieces above. Edge picks use `model_edges` and `chain_of` as in 6f3bc81.
- [ ] **Step 4: Run** the same test command and confirm they pass.

---

### Task 5: Model check: overhang above an edge-picked contour

**Files:**
- Modify: `tpc/crates/tpc-core/src/update.rs` (`check_op` at ~105; check numbering in the stored failed-check strings)
- Test: `update.rs` tests module

**Interfaces:**
- Consumes: `Geometry.pick`, `Geometry.outline`, `Geometry.bottom`; the model's edge points from `tpc_geom::faces::model_faces`.
- Produces: `fn overhangs(outline: &[(f64, f64)], bottom: f64, model_points: &[(f64, f64, f64)], tol: f64) -> Option<(f64, f64)>`: the first model point above `bottom + tol` that lies outside the outline by more than `tol` in XY, as `(x, y)`; `None` if none. Use a crossing-number test on the outline vertices.

- [ ] **Step 1: Write failing tests**: an edge-picked contour on a block whose walls are vertical passes; on a model that is wider above the bottom loop (a flange), it fails with a message containing "overhang".
- [ ] **Step 2: Run** `cargo test -p tpc-core update` and confirm they fail.
- [ ] **Step 3: Implement** the check for `pick == Edge` (and a missing `pick`, since that plans as `edge`). Floor picks are not checked this way.
- [ ] **Step 4: Run** `cargo test -p tpc-core update` and confirm they pass.

---

### Task 6: Frontend: pick kind on the contour card

**Files:**
- Modify: `tpc/src/session.ts` (add `pickEdgeLoop` wrapper, `Geometry` gains `pick?` and `islandTops?`, `FloorPick` gains `islandTops`)
- Modify: `tpc/src/picking.ts` (state `pickKind: "edge" | "floor"`; `clickEdge` restored from 6f3bc81; `pickedGeometry` includes `pick` and `islandTops`; `startPicking` reads them)
- Modify: the contour Geometry tab component (find it with `grep -rln "Clear islands" tpc/src`)

**Interfaces:**
- Consumes: `pick_edge_loop`, `pick_floor` (Tauri).
- Produces: a two-choice control on a contour's Geometry tab: "Outside profile: pick a bottom edge loop" and "Floor: pick a floor face". A pick sets `picking.pickKind`; a clicked edge in edge mode sets the outline and `bottom`; a clicked face in floor mode sets outline, islands, `islandTops`, `bottom`.

- [ ] **Step 1: Write** no new unit test (no Vue test runner in this repo; confirm with `grep -n '"test"' tpc/package.json`). Verification is `vue-tsc`.
- [ ] **Step 2: Implement** as above; keep the Clear islands button for floor mode only.
- [ ] **Step 3: Run** `cd tpc && npx vue-tsc --noEmit`. Expected: exit 0.

---

### Task 7: Verification and log

**Files:**
- Modify: `History.md` (one new entry at the top, Entry 67)

- [ ] **Step 1:** `cd tpc && cargo test --workspace`. Expected: all suites pass.
- [ ] **Step 2:** `cd tpc && cargo clippy --workspace --all-targets`. Expected: no new warnings.
- [ ] **Step 3:** `cd tpc && npx vue-tsc --noEmit`. Expected: exit 0.
- [ ] **Step 4:** Write History Entry 67: summary, decisions (D-88), work completed, checks run with their output, and what is not done (in-app check of the two picks; the owner's F1 re-pick of OP02 if its pick is needed).

---

## Notes for the executor

- The in-app check is not run unless asked. Say so in the report.
- Test-only scratch projects go under the system temp folder, not `testdata/`.
