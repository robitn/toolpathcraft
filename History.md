# History

## How to add entries
* Add each new entry at the top of the entries, above the previous one, so the newest is first.
* Start every entry with a **Summary**: one to three sentences that say what the entry covers.
* Give each entry a heading in the form `## Entry N — YYYY-MM-DD`, with N one higher than the previous entry.
* Below the summary, group the detail under short bold headings. Keep it factual: what was done, what was decided, and what is still open.
* Keep the log engineering-only, the same as the spec.

---

## Entry 3 — 2026-12-11

**Summary:** Started and mostly completed M0, the feasibility spike. The OCCT binding, the STEP round trip, the SolidCraft face-name check, the Tauri binary-IPC scaffold, and the hand-written F1 golden file are in place. The on-screen PASS check and the owner's review of the golden file are still pending.

**Workspace (`craftcam/`)**
* Created the Cargo workspace with `crates/craftcam-geom` and `src-tauri` (crate `craftcam-app`).
* Frontend in `src/`: Vue 3 + TypeScript + Vite, with Three.js for the viewport.
* `.gitignore` now excludes `craftcam/target/`, `craftcam/node_modules/`, `craftcam/dist/`, and `craftcam/src-tauri/gen/`.

**OCCT binding**
* Chose `cadrum` 0.9.3. Its prebuilt OCCT 8.0.2 downloads at build time, and the build took about 30 s on this Mac. `opencascade-rs` was not tried.
* 8 geometry tests pass. They cover the exact volume of the test part, the STEP round trip, bounds, tessellation, the IPC mesh packing, and a read of the SolidCraft fixture.

**SolidCraft**
* Built the test part in SolidCraft (block 60 × 40 × 20, Ø6.6 through-hole, Ø10 boss): the volume matches the closed form to 1e-8.
* Exported it with `face_names` and a design-hash stamp. The export is AP242, not AP214. The fixture is in `craftcam/testdata/m0_block_v1.step`.
* Changed H from 20 to 24 mm: the cylinder face names `F2:side` and `F3:side` are unchanged, and the geometry follows. H was restored to 20 mm.
* Planar face names were not checked. The SolidCraft session was headless (no app).

**Tauri**
* The host builds, and `tauri dev` launches the window. The app sends one packed mesh over binary IPC and draws it, with on-screen checks for bounds and index counts.
* The on-screen PASS state was not seen: this session has no screen capture. Check the window.

**Golden F1 (`craftcam/testdata/f1/`)**
* `F1.md` defines the fixture. `F1-golden.nc` is hand-written: pocket with island, contour, and a drill group (G81 and G83), with one tool change.
* A check script confirmed all 12 arcs: each has a consistent radius and sweeps at most 180°.
* Cycle syntax (G81, G83, G98, G80) and the tool-change syntax were checked against the Centroid manual. The G0–G3 cycle-cancel rule was applied.

**Spec (v3.5)**
* Tool change is `T<number> M6`, not `M6 T<number>`. M6 stops the spindle and coolant, and moves Z home (manual). The emitter re-issues those words after M6.
* STEP input includes AP242, which SolidCraft writes.
* D-14 records the binding choice.

**Open items at end of entry**
* Confirmed by the owner: the Tauri window shows PASS, and the F1 golden file is accepted. The owner also accepted the prebuilt OCCT download from `cadrum`.
* Planar face names in the SolidCraft export are not yet checked.
* OD-3 (live SolidCraft sync transport) and OD-10 (lathe) are still deferred.
* G18 arc sense: test before any non-XY arc is emitted.
* The M0 work was committed at the owner's request (see git log).

---

## Entry 2 — 2026-12-11

**Summary:** Set Rhai as the post engine for all controller flavours from S1, added the `CLAUDE.md` working rules, and committed the spec, history, and rules files.

**Spec (v3.4)**
* Rhai covers all G-code flavours from S1 (D-13), not only 4th-axis work. The Rust core emits neutral motion blocks, and each flavour's Rhai script formats them.
* The Centroid dialect script is `centroid.rhai` (Section 7.3). The `.rs` name in the request was read as `.rhai`, the Rhai script extension. Confirm this.
* Stage map, crate layout, and milestones updated to match.

**Project files**
* Added `CLAUDE.md` at the project root with the project summary, sources of truth, scope rules, spec rules, and session workflow.
* Committed the spec, history, and rules files together.

**Open items**
* Confirm the Rust-core / Rhai-script split matches the intended design.
* Confirm the `centroid.rhai` file name.
* Carried over from Entry 1: OD-3, OD-10, G18 arc sense, tool-change syntax, and the M0 items.

---

## Entry 1 — 2026-12-11

**Summary:** Reviewed and rewrote the CraftCAM spec from a Fusion add-in design to a standalone milling CAM design (v3 to v3.3). Checked the key technical and upstream facts, answered the open decisions, and parked a tool-setup sync idea for later evaluation.

**Spec review and rewrite**
* Reviewed `Project Specification.md` for engineering viability. Found blocking issues in the cutter-location IR, the rotary-angle math, the arc validation, the rapid-restoration rule, and the STEP ingest crate.
* Rewrote the spec as CraftCAM v3, then revised it to v3.1, v3.2, and v3.3.
* Moved the Fusion-era content to `archive/Project Specification - Fusion Archive (v2.2).md`.
* Deleted the pre-v3 backup after confirming its contents.

**Research and checks**
* Confirmed that `truck-stepio` does not yet support STEP input (docs.rs). Chose an OCCT binding instead (`cadrum` or `opencascade-rs`, to be picked at M0).
* Confirmed the `cavalier_contours` 0.7.0 bulge limit of [−1, 1], so arcs over 180° must be split before offsetting.
* Confirmed SolidCraft's STEP export and staleness-check commands (`file.export_step`, `file.verify_export`). SolidCraft has no CAM and no tool library.
* Checked upstream SolidCraft CAM proposals: #1153 and #1621 are open RFCs, and #9649 is awaiting triage. None is accepted scope.
* Checked the Centroid CNC12 dialect against the local manuals: G17–G19 planes, incremental I/J/K arcs, G93 inverse time, G20/G21 units, and the H/D offset association. Lathe codes (G95/G96/G97) and the G76 meaning are not in the local mill manual.

**Decisions**
* Answered the open decisions: Fusion dropped entirely, Centroid CNC12 as the S1 dialect, STEP-file-only live sync for now, voxel-heightfield stock model, contour-parallel pocketing only, explicit geometry selection, macOS first, separate app from SolidCraft's CAM.
* Set milling as the current focus. Lathe turning and threading are deferred (OD-10).
* Kept the spec engineering-only: legal and licence content is out of the spec.

**Parked idea**
* Added tool-setup sync with controller tool tables as Section 15 (OD-11). It is not scheduled. Reviewed the three samples in `Scrapbook/` (Centroid snapshot, LinuxCNC `.tbl`, Mach4 `[ToolN]`) and recorded their problems: offset-number assumption, lossy round trips, inconsistent error handling, and in-place overwrites.

**Open items at end of entry**
* OD-3: live SolidCraft sync transport (deferred to S2).
* OD-10: lathe scope (deferred).
* G18 arc sense: test before any non-XY arc.
* Tool-change block syntax: check against a sample program before M1.
* M0 items: OCCT binding build and load test, SolidCraft `face_names` stability test, Tauri binary IPC scaffold, hand-written golden `.nc` for F1.
