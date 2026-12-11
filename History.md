# History

## How to add entries
* Add each new entry at the top of the entries, above the previous one, so the newest is first.
* Start every entry with a **Summary**: one to three sentences that say what the entry covers.
* Give each entry a heading in the form `## Entry N — YYYY-MM-DD`, with N one higher than the previous entry.
* Below the summary, group the detail under short bold headings. Keep it factual: what was done, what was decided, and what is still open.
* Keep the log engineering-only, the same as the spec.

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
