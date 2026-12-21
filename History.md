# History

## How to add entries
* Add each new entry at the top of the entries, above the previous one, so the newest is first.
* Start every entry with a **Summary**: one to three sentences that say what the entry covers.
* Give each entry a heading in the form `## Entry N — YYYY-MM-DD`, with N one higher than the previous entry.
* Below the summary, group the detail under short bold headings. Keep it factual: what was done, what was decided, and what is still open.
* Keep the log engineering-only, the same as the spec.

---

## Entry 79 — 2026-12-20

**Summary:** Facing lifts to retract height between passes, as Adaptive, Slot and Bore do (spec v5.02, D-94 amended, D-98).

**What changed**
* `plan.rs` facing arm: the between-pass lift, cross and drop is now `lift_and_drop` at retract height (it was clearance). The approach after a tool change still crosses at clearance; the end-of-operation lift to clearance before a tool change is unchanged.
* Test `a_face_lifts_to_clearance_before_it_crosses_to_the_next_pass` is now `a_face_lifts_to_retract_before_it_crosses_to_the_next_pass`: every crossing is at Z 5, at most the first approach at 25, for one-way and zig-zag and for slanted passes.
* `cargo test --workspace` passes; clippy clean. Not run in the app.

## Entry 78 — 2026-12-20

**Summary:** Several bores in one operation, and Adaptive, Slot and Bore lift to retract height, not clearance, between moves (spec v5.01, D-97 amended, D-98).

**What changed**
* `DrillPoint` gains an optional `radius`; a bore is a point with the hole's radius. `command.rs` `check_geometry_kind` takes a bore as points with a radius and a bottom (no outline); `update.rs` checks each bore point's centre and radius against the model's circular edges (`check_bore`). `plan.rs` `bore_plan` returns one path per hole; each hole is cut in full (every level) before the next. MCP `set_geometry` accepts `[x, y, radius]` points. The two-vertex circular outline of Entry 77 is removed (the `circle_of` helper too).
* `plan.rs` `lift_and_drop` now takes the retract height. A tool already above retract (the approach after a tool change, at clearance) crosses where it is, so the first move stays at clearance; every later lift and crossing in Adaptive, Slot and Bore is at retract. The end-of-operation lift to clearance when the next operation changes tool is unchanged. Facing is unchanged (its lift is to clearance, D-94).
* Frontend: the bore pick shares the drill pick (`clickHole`): a click adds or removes a hole, the holes share one bottom, the card shows the count and diameters; stored radius round-trips (`session.ts` `Geometry.points[].radius`, `picking.ts`).

**Checks**
* Tests: `an_adaptive_pocket_lifts_to_retract_before_every_move_across` (replaces the clearance test), `a_bore_lifts_to_retract_between_levels_not_to_clearance`, `two_bores_are_each_cut_in_full_and_crossed_at_retract`, the bore model check with a radius, and a bore with no radius refused. `cargo test --workspace` passes (tpc-core 281); `cargo clippy --workspace --all-targets` clean; `vue-tsc --noEmit` clean.
* Not checked in the running app this session: the multi-hole pick and the posted G-code of a two-bore part (covered by planner tests only).

**Open**
* Facing was left on clearance here (changed in Entry 79). Retract height is user-set: the machinist must keep it above any clamp the tool crosses.
* A saved project with a v5.00 bore (circular outline) no longer plans; v5.00 was never committed.

## Entry 77 — 2026-12-20

**Summary:** The Bore strategy is built (spec v5.00, 5.9, D-97): a new `bore.spiral` strategy and Bore ribbon button that clear a round hole picked by its wall, with a helix at each stepdown level, a spiral out to the wall, and the wall circle as two arcs. Checked in the desktop app and posted to G-code.

**What was built**
* `tpc-core/src/bore.rs` (new): `path()` gives one level's XY path: helix at the centre (path radius held within 0.9 x the tool radius, so no core stands), an Archimedean spiral at the stepover pitch (2 degree steps), and the wall circle's start angle. Refuses a tool as big as the bore ("use a drill").
* `strategy.rs`: `bore.spiral` (kind Pocket), group `BORE_PASSES` (stepdown 0.5 x D, stepover 0.4 x D, stock to leave, cut direction) plus the Adaptive Entry group; `OpSettings.bore`. `plan.rs`: `bore_plan`, `circle_of`, and an emission arm (lift to clearance, rapid to 1 mm above the level below the first, helix, spiral, two wall arcs). `profile.rs` and `project_commands.rs`: allow-list and label "Bore".
* Geometry is the pocket's `outline`, as a circle of two vertices with bulge 1 (a change from the approved design, which put a radius on drill points: this needs no file-format change, so one bore per operation). `command.rs`: a bore outline takes two vertices; `update.rs`: a bore is checked as a circle against the model's circular edges, not vertex by vertex.
* Frontend: Bore button (new icon `20-bore.svg`) in the Drill section, `picking.ts` bore mode (`clickBore` uses the existing `pick_hole`), the card's Geometry tab shows the bore diameter and floor Z, the profile dialog lists Bore.

**Checks**
* 9 engine tests (independent cutting simulation: whole disc cleared; median load = stepover within 20 percent; peak under twice it) and 6 planner and model-check tests. Mutation checks: doubling the pitch fails the pitch and load tests; removing the helix clamp fails its test; removing the lift fails the lift test.
* `cargo test --workspace` passes (tpc-core 280, src-tauri 45 and 1 ignored); `cargo clippy --workspace --all-targets` clean; `vue-tsc --noEmit` clean.
* In the app, on a copy of the owner's part (the 40.5 mm hole, floor Z -9.8, 6.35 mm tool): the wall pick gave diameter 40.500 and floor -9.8 and drew the circle at the floor. The posted program has four levels (Z -3.175, -6.35, -9.525, -9.8), a helix, a spiral and two wall arcs at radius 17.075 each, no cut beyond that radius, a lift to Z25 between levels and a rapid to 1 mm above the next level.

**Open**
* Several bores in one operation; a short retract inside the cleared disc between levels; a held slug on a through bore; arc-fitted spirals (the spiral is about 180 G1 lines a turn).

**Test data created** (kept, nothing committed): `~/Developer/TPC_SandBucket/bore-check.tpc` (a copy of the owner's project with OP03 Bore 1) and `bore-check.nc`. The dev app I started was stopped.

---

## Entry 76 — 2026-12-20

**Summary:** Fixed the picked-outline highlight being hidden under the model's edge lines in an Outside-profile pick, and checked that the Contour's Stock edge roughing clears a stock larger than the part.

**Highlight**
* `viewport/scene.ts` `lineObject`: overlay (`onTop`) lines are now transparent. Three.js draws opaque objects before transparent ones whatever the `renderOrder`, so the translucent grey edge layer drew over the opaque orange outline and the hovered white edge. Type check clean. Not yet seen in the app: the Outside profile button did not respond to a scripted click in the last session.

**Stock edge roughing (D-87), checked on a copy of "adaptive clearing outside-in.tpc"**
* OP01 Contour 1 (T6 6.35 mm, floor Z -25, stepdown 2.12, stepover 2.54): roughing none -> stockEdge raised the toolpath from 216 to 1440 blocks. A swept-area map built from the posted G-code (tool radius 3.175 mm) shows the stock beside the part's lower stem fully covered and a thin finishing ring round the rest.
* Machining note: full-width cut at the start of each roughing pass and at inside corners; every pass lifts to clearance.

**Test data created** (kept, nothing committed): `~/Developer/TPC_SandBucket/contour-rough-check.tpc` (a copy of the owner's project; the roughing change was not saved into it) and `contour-rough-check.nc`. The dev app I started was stopped.

---

## Entry 75 — 2026-12-20

**Summary:** Fix for the trochoidal slot with a smaller tool (spec v4.99, 5.8): the loops and the helix stopped about one slot width short of each flat end, so the wall pass cut a near full-width slot there.

**Cause and fix**
* In `trochoid.rs`, stations are isolines of the distance from one end cell. Near a flat end those are arcs round the corner, not cross-sections, and the end-trim (keep stations with reach at least 0.85 of the local maximum) drops them until they span the slot. The shorter the slot is relative to the tool (a smaller tool gives a wider loop region), the longer the loss: about 4 mm at each end for a 3 mm tool in an 8 mm slot.
* The station line is now carried on at both ends in steps of a quarter advance, along the direction of the last window of stations, re-centred across the slot (roomiest point within half a tool radius) while the reach stays at least 0.85 of the end reach. The helix station is the first, so the helix sits at the end of the slot.

**Checks**
* New test `a_smaller_tool_still_clears_the_slot_ends` (40 x 8 slot, tool radii 3, 2, 1.5; independent cutting simulation with the wall pass run after the loops): loops reach within 0.3 r of both ends, and the wall pass's widest cut away from the corners is at most 1.4 r. Before the fix: radius 2 gave 3.3 mm and radius 1.5 gave 3.0 mm (a full slot); after: 1.45 mm and 1.85 mm; radius 3 unchanged (0.45 mm). Material left before the wall pass went from 34.2 to 17.9 mm2 (r 2) and 39.2 to 19.5 mm2 (r 1.5).
* `cargo test --workspace` passes (tpc-core 265); `cargo clippy --workspace --all-targets` clean.

**Open**
* The wall pass still takes up to about 0.6 of the diameter at the slot's end corners (a round tool cannot reach them with loops).
* Not yet re-checked in the desktop app with a smaller tool.
* My edit under `crates/` restarted the owner's running `tauri dev`; any unsaved project in it was dropped.

---

## Entry 74 — 2026-12-20

**Summary:** The trochoidal slot is built (spec v4.98, 5.8, D-96): a new `slot.trochoidal` strategy and Slot ribbon button that clear a slot with circular loops advancing along it, from a helix entry, then the exact wall loops. Checked in the desktop app and posted to G-code.

**What was built**
* `tpc-core/src/trochoid.rs` (new): `slot()` builds stations from isolines of the distance field from one end, one advance apart; each loop (32 points per turn) has radius equal to the clear distance to the wall at the station less a gap; flat slot ends are trimmed; helix at the first roomy station then one forward chain (a backward chain only if the helix is more than an advance from the start). Climb is clockwise, conventional counter-clockwise. It refuses regions wider than 3 diameters and hairline regions.
* `adaptive.rs` refactored to share `Grid`, `Raster`, `finish`, `Clear` and helpers (`pub(crate)`); its 15 tests still pass.
* `strategy.rs`: `slot.trochoidal` (kind Pocket), group `TROCHOID_PASSES` (stepdown 1 x D, advance 0.1 x D, stock to leave, cut direction) plus the adaptive Entry group; `OpSettings.trochoidal`; the advance travels in `stepover`. `plan.rs`: the adaptive emission arm also serves trochoidal; an open outline is refused. `profile.rs`: an old profile also allows `slot.trochoidal`.
* Frontend: Slot ribbon button (new icon `19-trochoidal-slot.svg`), profile dialog strategy list, label "Advance per loop"; `project_commands.rs` label "Slot".

**Checks**
* 9 engine tests and 3 planner tests: helix at one end then loops, all inside the walls, full coverage against an independent cutting simulation, engagement against the advance (per-loop snapshot), climb and conventional turning direction (mutation check: flipping the sign fails both), determinism, refusal of a wide region and a hairline region, an L-shaped slot, an open outline refused.
* Measured, 40 x 8 slot, 6 mm tool, advance 0.6 mm: median engagement 0.604 mm, 95th percentile 1.69 mm, peak 1.83 mm at the walls. Only the four corners a round tool cannot reach are left.
* `cargo test --workspace` passes (tpc-core 264, src-tauri 45 and 1 ignored); `cargo clippy --workspace --all-targets` clean; `vue-tsc --noEmit` clean.
* In the app (60 x 40 x 10 block, 40 x 8 slot floor at Z-4, 6.35 mm tool): Slot button, floor face picked (outline 4 vertices, floor Z-4), a row of loops along the slot from a helix at the right end. The G-code shows `G2 ... Z-0.100` helix arcs from Z0 to Z-4, about 1650 motion lines, lifts `G0 Z25 / G0 X Y / G0 Z2 / G1 Z-4 F100` between chains, and the wall loop at X +/-16.825, Y +/-0.825 (the tool-centre limits).

**Open**
* Loop sides at the walls run up to about three times the advance. No chip-thinning boost, arc fitting or "stay at depth" link; every chain lifts to clearance.
* Branched slots use one slot path; flat slot ends are left to the wall pass; open outlines are unsupported.
* A helix in a slot only 1.65 mm wide for the tool centre is a small circle at 3 degrees: it takes 40 turns to reach Z-4. A larger ramp angle in the Entry tab shortens it.

**Test data created** (kept, nothing committed): `~/Developer/TPC_SandBucket/slot-check.step` (block with a slot, made in SolidCraft), `slot-check.tpc` (Slot operation OP01, T6 6.35 mm) and `slot-check.nc`. The dev app I started was stopped.

---

## Entry 73 — 2026-12-20

**Summary:** The adaptive pocket is built (spec v4.97, 5.7, D-95): a new `pocket.adaptive` strategy that clears each level with rings of constant radial engagement from a helix entry, then the exact wall loops. Checked in the desktop app and posted to G-code.

**What was built**
* `tpc-core/src/adaptive.rs` (new): the engine. It rasterises the tool-centre region, grows a fast-marching distance field from the entry, and takes ring k as the contour of the field k engagements out (marching squares, then smoothing and simplification). Connected regions each get an entry at their roomiest cell: a helix when it fits, a plunge when it does not. A distance-to-cleared-ground field gives the plunge point for each wall loop. Deterministic: scan order, no random numbers.
* `strategy.rs`: strategy `pocket.adaptive` (kind Pocket, so geometry, depth rules and tool fit are the pocket's), groups Passes (stepdown 1 x D, optimalLoad 0.12 x D, stock to leave, cut direction) and Entry (helixDiameter 0.5 x D, rampAngle 3). `OpSettings` gained `adaptive`, `helix_diameter`, `ramp_angle`; the optimal load travels in `stepover`. `profile.rs`: an old profile also allows `pocket.adaptive`.
* `plan.rs`: `adaptive_levels` (islands per level as D-88, cached per standing set; open outline uses the stock grown a tool radius less 1.5 loads; wall loops from `pocket_levels_sided`, so an island meeting the wall is clipped) and the emission arm: lift to clearance, cross, drop to the feed height, helix in half-turn arcs (Z interpolated) with a flat turn, rings, then wall loops entered from cleared ground. `Planner::lift_and_drop`, `helix`, `cut_segs`.
* `tpc-geom/src/offset.rs`: `Footprint::from_pline` and `bounds`; `vertex_points` and `rotate_start`.
* Frontend: Adaptive ribbon button enabled, profile dialog strategy list, labels Optimal load, Helix diameter and Ramp angle; `project_commands.rs` label "Adaptive".

**Checks**
* Engine tests use an independent fine raster (a cutting simulation, engagement measured against the material before each chain). 60 x 40 pocket, 6 mm tool, 0.72 mm load: median 0.81 mm, 95th percentile 1.03 mm, peak 1.5 mm after the entry. Rings and wall loop leave only the four corners a round tool cannot reach. Rings stay inside the tool-centre region; an island is never entered; two separate regions get two helices; a narrow slot plunges; climb is clockwise and conventional the reverse; the same input gives the same chains; the wall-loop plunge point has no material under the cutter.
* Planner tests: the helix descends no steeper than the ramp angle; every cross-move is at clearance (mutation check: it failed with the lift removed); the path stays inside the walls and outside the island; an open outline reaches the stock corner; conventional reverses the helix.
* `cargo test --workspace` passes (tpc-core 252, src-tauri 45 and 1 ignored); `cargo clippy --workspace --all-targets` clean; `vue-tsc --noEmit` clean.
* Release timing: 60 x 40 mm 75 ms, 120 x 80 mm 0.3 s, 120 x 80 mm with a 3 mm tool 1.6 s.
* In the app (scratch project, F1 pocket floor, 6.35 mm tool): two helices (the island splits the ring domain), rings clipped by the island and walls, wall and island loops last. The posted G-code shows `G1 Z0.000 F100`, half-turn `G2 ... Z-0.250` arcs down to -4, a flat turn, ring moves, then `G0 Z25 / G0 X Y / G0 Z2 / G1 Z-4 F100` between chains.

**Open**
* Rings near the entry hole and where fronts meet run up to about twice the optimal load; no chip-thinning feed boost or corner slowing yet.
* Every chain lifts to clearance (owner choice). A 120 x 80 mm pocket makes about 170 chains, so a "stay at depth in cleared ground" link is worth adding.
* The ring polylines are not arc-fitted, so the G-code is many short lines (about 1250 lines for the whole scratch program).
* Trochoidal slotting is the next, separate strategy.

**Test data created** (kept, nothing committed): `~/Developer/TPC_SandBucket/adaptive-check.tpc` (F1 with an added OP08 Adaptive, T6 6.35 mm, the F1 pocket floor picked) and `adaptive-check.nc`. Earlier scratch files remain. The dev app I started was stopped.

---

## Entry 72 — 2026-12-20

**Summary:** Facing is built (spec v4.96, 5.6, D-94): a parallel-pass strategy over the whole stock top, with a new face-mill tool type, the Facing ribbon button, card and top-face pick. Checked in the desktop app and posted to G-code.

**Decisions** (owner answers, 2026-12-20)
* Region: the whole stock top. Pattern: one way by default, zig-zag as an option. Depth: a picked top face, else a skim (0.5 mm). Tools: a flat endmill or a new `face_mill` type.
* The in-air handling raised after D-93 does not arise for facing: every plunge, turn and lift is outside the stock.
* Adaptive (parallel, trochoidal) is next; D-20 and OD-13 (S2, needs an engagement model) are to be settled when it starts.

**Work completed**
1. **Strategy** `face.parallel` (`Kind::Face`, `strategy.rs`): stepdown, stepover (default 0.6 x diameter), pattern, direction (long side, short side, angle), angle, edge clearance, skim depth, axial stock to leave, cut direction.
2. **Planner** (`plan.rs`): `face_lines` gives evenly spaced lines with the first engaging one stepover; ends are a tool radius plus the margin outside the stock; one way or zig-zag; a zig-zag link that would near the stock lifts. Between passes the tool lifts to clearance height, crosses, and rapids to the feed height before the plunge feed. The first version crossed at retract height as one diagonal move from cut depth on a per-axis machine; the owner asked for the lift to clearance, and the lift is now its own move.
3. **Tools:** `ToolKind::FaceMill` (library file text `face_mill`, label "Face mill"); `tool_fits` decides which tools an operation takes, and the card lists only those. A profile saved before facing allows it (`MachineProfile::allows_strategy`).
4. **Geometry and pick:** a facing takes no loops or points; `pick_top_face` returns a horizontal face's Z for the card's optional pick.
5. **UI:** Facing ribbon button, card (Geometry tab text, Passes fields), browser icon, machine strategy list, tool dialog label, tool dropdown filter.
6. **Tests (8 new, tpc-core 227 -> 235):** coverage and even spacing, climb and conventional, zig-zag turns without lifts, depth levels and skim, tool fit, a profile saved before facing, plunge from the feed height, and a sweep of 6 diameters x 3 stepovers x 5 directions x 2 patterns x 2 cut directions. A deliberately broken pass count made them fail.

**Checks**
* `cargo test --workspace`: tpc-core 235 passed, src-tauri 45 passed, 1 ignored; clippy clean; `vue-tsc --noEmit` passes.
* In the app (scratch project `TPC_SandBucket/face-check.tpc`, F1 plus OP07 Facing): one-way passes with the 6.35 mm endmill; top-face pick (Z -4) staged and applied; posted G-code reads `G0 Z5`, plunge, `G1 X34.175 F300` on 3.636 mm spacing; zig-zag draws one serpentine; a 50 mm face mill gives two passes.
* The plunge change (feed height before the plunge feed) cut the playback time of the scratch program from 8:38 to 8:03.
* The lift to clearance: a new test fails on the old crossing ("a rapid across at Z 5 instead of clearance 25") and passes now (tpc-core 236). Checked in the app on `face-check.tpc` with the 50 mm face mill, one way: the posted program reads `G1 X56 F300`, `G0 Z25`, `G0 X-56 Y-5`, `G0 Z2`, `G1 Z-4 F100`.

**Test data created** (kept, not committed): `TPC_SandBucket/face-check.tpc` and `face-check.nc`, `f1d81-pre-restart.tpc`; the library tool T8 "50mm face mill (test)", 50 mm, 5 teeth. Scratch copies are under `/tmp`.

**Open**
* The insert corner radius of a face mill is not modelled; the library dialog shows no corner radius for the type.
* The MCP server has no pick for a facing's top face yet; a facing with no pick skims.
* A pick of a horizontal face does not check that it faces up.

---

## Entry 71 — 2026-12-20

**Summary:** Two Contour Floor clear reports. The path missing after OK is fixed (frontend, checked in the app). The path not looping round to clear all the material (reproduced at radial stock 0.2 mm) is fixed in the planner (spec v4.95, D-93). My own mistake lost the owner's unsaved project session.

**Decisions**
* **Path refresh after a cleared card (fixed).** The toolpath store reads an operation's path when its hold-back ends. Frontend only, so it hot-reloads.
* **Open-outline clear (D-93, fixed).** With an island standing, the clear is the island's own offset rings, kept whole, until a ring passes the farthest stock point; `touches_stock` now tests chords and arcs, not vertices. Supersedes D-92's stock-edge stepping for that case. Trade-off: some outer rings partly run in air.

**Work completed**
1. **Reproduced bug 1 in the app** on F1-d81 OP05: Clear, floor re-pick, OK. The path was missing and the playback bar read "loading". After the fix the path draws at once.
2. **Bug 2 reproduced** at radial 0.2 on F1-d81 OP05 (6 mm, stepover 2.4): the boss ring at y = 20.6 coincides with the stepped-in stock ring, the boolean pinches the level into two C-shaped pieces and the top and bottom stretches are lost. A sweep over tool diameter, stepover and allowance found uncut stock in 16 of 96 combinations (details in the spec note). Worked out in a copy under `/tmp`, so the running app was not disturbed.
3. **Fix** in `plan.rs` (`open_island_rings`, `farthest_from_islands`, `touches_stock` with Liang-Barsky on chords and sampled arcs).
4. **Tests:** two regression tests added, both fail on the old planner and pass now; `check_the_surround_clear` takes a radial allowance and checks coverage and gouging.
5. **Checked in the app** (F1-d81 OP05, radial 0.2): the rings round the boss are full loops, no C pieces.

**Checks**
* `cargo test --workspace`: tpc-core 227 passed (225 + 2 new), src-tauri 45 passed, 1 ignored; `vue-tsc --noEmit`: passes. A 280-combination sweep (8 diameters x 7 stepovers x 5 allowances x 2 depths): no uncut stock, no gouge.

**Open**
* The owner's earlier live OP05 planned 92 blocks against 84 in the saved file, so it used other settings. Those are lost; the tool, stepover and allowances are needed to match the case.
* **My mistake:** a temporary test I added to `plan.rs` made `tauri dev` restart the app at 14:33:39 while the owner's F1-d81 session had unsaved edits (orange dot). That session is lost. While fixing bug 2 I saved the app's state to `TPC_SandBucket/f1d81-pre-restart.tpc` before the planner edit restarted the app; the app now has that file open. Memory note `dev-app-rebuild-drops-unsaved` now says any edit under `crates/` or `src-tauri/` does this, including scratch tests, and to look for the dirty dot first.

---

## Entry 70 — 2026-12-20

**Summary:** The viewport draws the cutter at the playback cursor (spec v4.94) as a flute section and a shank section, in translucent blue with depth testing off. It follows the open card's staged tool, and the selected operation's saved tool when no card is open. Checked in the running app on a scratch project.

**Decisions**
* **Which tool (owner choice, then a correction).** The card's tool, staged choice included, while a card is open. With no card open, the selected operation's saved tool. The first build drew only while a card was open, so playback showed nothing.
* **Shape (owner correction).** The first build was one cylinder of diameter × overall length, a plain pole. It is now the flutes (tool diameter, flute length) with the shank (shank diameter) above, up to the overall length. Ball ends, neck length and the holder are not drawn.
* **Depth testing off, low opacity (owner choice).** The cutter shows over the part even inside material. Flutes 0.3, shank 0.15.

**Work completed**
1. **Rust** (`src-tauri/src/project_commands.rs`). `ToolStatus` and `ToolChoice` carry `flute_length`, `shank_diameter` and `overall_length`.
2. **Frontend.** `src/cutterPreview.ts` holds the card's tool (`cardCutter`) and the selected operation's tool, and exports the one to draw. `OperationPanel.vue` publishes the card's tool. `session.ts` has the new fields.
3. **Scene** (`src/viewport/scene.ts`). Two unit cylinders in a group, base at the cursor, scaled in mm. `depthTest` and `depthWrite` are off, `renderOrder` is 999.

**Checks**
* `vue-tsc --noEmit`: passes. `cargo test` in `src-tauri`: 45 passed, 0 failed, 1 ignored.
* Running app, scratch project `TPC_SandBucket/cylinder-check.tpc` (OP01 contour, T6 6.35 mm), driven through the desktop window: the selected operation shows its tool with no card open. Staging T7 12.7 mm widens it. Staging the T4 3.3 mm drill shows the 6 mm shank over thin flutes. Cancel returns it to the saved tool. The size was not measured against the tool.

**Open**
* The cursor is taken as the tool tip (the base sits on it in the window), and library lengths as mm. Neither is measured.
* Two Vue "computed value is readonly" warnings appeared once, at a hot-reload swap during the edit. None after a clean start.
* My Rust edits restarted the running dev app twice (13:44 and 14:00). The first lost unsaved work in the open project; the second had nothing unsaved.

---

## Entry 69 — 2026-12-20

**Summary:** Checked the tool change on the running app and found Stepover and Stepdown did not follow the new tool (spec v4.91, D-90). Fixed that, closed the MCP `set_geometry` gap for the floor-pick keys, and made Clear hide the stored toolpath.

**Decisions**
* **Tool change follows the tool (D-90).** A diameter-based field whose stored value equals the old tool's default takes the new tool's default. An override stays. Speeds are untouched.
* **Clear hides the stale toolpath (owner request).** Clear and Clear islands hide the edited operation's stored path in the viewport and playback bar until OK or Cancel. Clear islands too is the architect's call.
* **MCP `set_geometry` keeps the pick keys (D-89).** `pick`, `islandTops` (one Z per island) and `outlineOpen`.

**Work completed**
1. **Running app, on the desktop.** Contour card: tool T5 3 mm to T7 12.7 mm changed the path. Floor re-pick plus tool change in one OK worked. Passes tab then showed stepover 2.54 and stepdown 2.1167 on a 6 mm tool (stale from 6.35 mm). After the fix, Pocket 1 on T1 to T5 shows stepdown 1 and stepover 1.2, no reset arrows, and the path goes from 48 to 280 blocks. Undo restored it. The sandbox project was not saved.
2. **Core** (`tpc-core/src/command.rs`). `follow_the_tool`, called when the tool changes. Tests: `a_tool_change_gives_the_fields_still_at_their_default_the_new_tools_default`, `a_tool_change_keeps_a_value_the_user_set`.
3. **MCP** (`src-tauri/src/mcp.rs`). Parser and tool description; test `set_geometry_keeps_the_floor_pick_its_island_tops_and_its_open_outline`.
4. **Frontend** (`picking.ts`, `toolpaths.ts`, `OperationPanel.vue`). `picking.opId`, `picking.cleared`, `toolpathHeldBackBy`.
5. **Checks.** `cargo test --workspace` passes (329 tests), `cargo clippy --workspace --all-targets` clean, `vue-tsc --noEmit` clean.

**Depth report (later in the session)**
* Owner: contour OP04 cut far below -4. Cause: an edge-pick contour with Bottom offset -4 (edge loop at Z 0) was switched to Floor clear on a floor at Z -4, so the depth was -4 + -4 = -8 (five levels at stepdown 2). On the running app the Geometry tab now reads "Floor Z: -4 Cuts down to Z -8". Resetting the offset gave Z -4 and 64 blocks (was 128). Spec v4.92, D-91: the card shows where the cut ends, and switching pick kind stages a reset of the Bottom offset (checked on the app: Outside profile reset an offset of -2 to 0, staged). The sandbox project in the app now has OP04's offset at 0, unsaved.

**Wide endmill (later in the session)**
* Owner: a 12.7 mm endmill did not loop all the way around. Cause: on the surround the boss ring (6.35 mm off the boss) reaches past the stock edge, and the open-outline region stopped at the stock edge, so the ring was clipped to two C pieces and the 5 mm band between boss and stock edge was uncut (1246 grid points more than a radius from the path). Fix (spec v4.93, D-92): an open outline's clear may run a tool radius past the stock edge; rings step in from there; loops wholly outside by a radius are dropped. The radial allowance no longer shifts the open edge. Tests: the surround check is now `check_the_surround_clear(diameter, stepover)` with a gouge check, run for 6 mm and 12.7 mm; the 12.7 mm case failed before the change. On the app (F1-d81-full.tpc, OP04 on T7, floor pick of the surround, offset 0): one full ring round the boss plus four corner pieces, 30 blocks.
* D-91 changed to a warning (owner preference): the offset is kept, the Geometry tab says so in the warn colour.
* A Rust edit restarted the dev app again and dropped the unsaved edits in the sandbox project (not saved, file on disk unchanged). The edits were redone by hand on the app.

**Findings**
* The 3 mm path in the owner's 12:24 screenshot was a 3 mm tool (T5) on a floor pick stored before D-89 (two holes as islands, no `outlineOpen`). Re-picking the floor gives the open outline.
* The Outside profile and Floor clear buttons on the Geometry tab show no active state. Not fixed.
* Spindle stays at its stored value when the tool changes (surface speed recomputes). Not changed.

**Still open**
* A Rust edit restarted the dev app and dropped the unsaved test project, so the checks moved to the F1 sandbox project (F1-d81-full.tpc, opened and not saved). On it, Clear on Contour 1 hid its path and Cancel brought it back.
* The playback bar reads "OP04: loading" while a cleared operation has no path. Cosmetic, not fixed.
* Not committed.

---

## Entry 68 — 2026-12-20

**Summary:** The floor clear of a contour or pocket now passes over drill holes and runs out to the stock edge when the floor's outline has no wall (spec v4.90, D-89). This answers the owner's screenshot of the F_testblock surround at Z -4, where the clear avoided the holes and stopped short of the perimeter.

**Decisions**
* **Holes are voids, not islands (D-89, owner report 2026-12-20).** An inner loop of a floor face with no material above the floor inside it is a hole. The tool passes over it. Only loops with raised material inside them are islands.
* **Open outline runs to the stock edge (D-89).** A floor pick is open when no face above the floor lies on its outline (every edge point within 0.01 mm of the outline). The clear is then bounded by the stock footprint grown by the tool radius. A walled outline stays the wall. Stored as `outlineOpen` on the geometry; absent means walled.
* **Pocket shares the rule.** A Pocket on an open outline clears to the stock edge too, since it uses the same planner.
* **Architect's calls, pending owner check in the running app.** A mixed outline (some walls, some open) is treated as walled. The radial stock allowance still applies inward to an open boundary. A model update does not re-check `outlineOpen` or `islandTops`.

**Work completed**
1. **Spec.** v4.90 note; D-89 row after D-88.
2. **Geometry** (`tpc-core/src/project.rs`). `Geometry.outline_open` (`outlineOpen`, skipped when false). Round-trip test for a geometry without the pick keys.
3. **Faces** (`tpc-geom/src/faces.rs`). `floor_parts` drops holes from the islands. `outline_is_walled` decides `outline_open`. Tests on F_testblock: the surround has one island with top about 0 and an open outline; the pocket floor is walled.
4. **Planner** (`tpc-core/src/plan.rs`). `stock_boundary` grows the stock footprint by the tool radius; the floor clear uses it when `outline_open`. Tests: open outline clears to the stock edge; walled outline stays the wall; the F_testblock coverage test (stock points outside the boss, holes included, within one tool radius of the tool path at Z -4).
5. **Frontend** (`tpc/src/picking.ts`, `tpc/src/session.ts`). `outlineOpen` carried from the floor pick to the stored geometry.

**Checks**
* Mutation check 1: forcing `outline_open = false` in the coverage test makes it fail (486 stock points not reached, worst 19.110 mm). Restored code passes.
* Mutation check 2: treating holes as islands makes the island-count assertion fail. Restored code passes.
* `cargo test --workspace`: 326 passed, exit 0.
* `cargo clippy --workspace --all-targets`: exit 0, no warnings.
* `npx vue-tsc --noEmit`: exit 0 (run before the last Rust test-module restore; the frontend did not change after it).

**Mistake and fix**
* A scripted edit to `tpc-geom/src/offset.rs` removed the original six-test `mod tests`. It was found by counting `#[test]` (2 against 6 at HEAD) and restored from HEAD. tpc-geom then passed 48 tests.

**Still open**
* Not verified in the running app. The owner should open F_testblock, pick the surround floor, and check that the stock edge is reached and the holes are passed over.
* A model update does not re-check `outlineOpen` or `islandTops`.
* A mixed outline is treated as walled; partial stock-edge clearing is not handled.
* The MCP `set_geometry` tool has no `pick` or `outlineOpen` keys.
* F1 OP02 has no stored pick (edge plan); its output is unchanged.
* Not committed. The owner decides whether to commit.

---

## Entry 67 — 2026-12-19

**Summary:** A contour takes one of two picks (spec v4.89, D-88, owner's choice of option A): an edge loop on the bottom perimeter cuts the outside profile from the stock top down to that loop's Z, and a floor face clears inside its outline down to the floor with the islands standing. The floor clear is the pocket's planner, with each island avoided only below its stored top. Built and tested in the core and the Tauri layer; the two picks are not yet checked in the running app.

**Decisions**
* **Contour pick modes (D-88, owner's choice of option A, 2026-12-19).** Option A: the contour gets both picks, and Pocket stays as it was. The owner did not object to the two proposals in the same message, so both are built: island tops are stored, and an edge-picked contour is refused on an overhang. D-81's contour rules and D-87 item (3) are amended.
* **Architect's calls, pending owner check in the running app.** The island top is the highest model face above the floor whose edge points all lie inside the island's footprint (0.01 mm). An absent or partial `islandTops` plans every island at full height, so existing files plan as before. A geometry with no `pick` plans as `edge`. The overhang test uses the model's edge points at 0.01 mm against the outline's footprint. `stepover` is now always shown on a contour: the pick is geometry, so the Passes group cannot hide it by pick.
* **Arc footprints (architect's call).** An arc is sampled so each chord stays within 1 µm of it, so a point on a large arc is not called outside the footprint by the sampling.

**Work completed**
1. **Spec.** v4.89 note; D-88; D-81 and D-87 item (3) amended; Section 4.5 geometry keys; Section 4.6 check 7; Section 5.2 and the Section 7 contour row.
2. **Geometry** (`tpc-core/src/project.rs`). `PickKind` (`edge` | `floor`), `Geometry.pick`, `Geometry.island_tops` (`islandTops`). Every `Geometry` literal takes the new fields with `None` and empty.
3. **Planner** (`tpc-core/src/plan.rs`). `loops_for_op` returns one `Pass` per depth. A pocket, or a contour with a floor pick, clears with the pocket's levels, keeping an island only at depths below its top (`ISLAND_TOP_TOL` 0.01). An edge-picked contour keeps the outside offset, with roughing as before. `strategy.rs`: `Ctx.floor_pick`; `stepover` is required for a floor pick.
4. **Footprint and island top** (`tpc-geom`). `offset::Footprint` (arcs sampled, `covers(p, tol)`), and `faces::island_top`.
5. **Picks** (`src-tauri/src/project_commands.rs`). `FloorPick.island_tops` from `island_top`. The edge-loop pick is restored from `6f3bc81` with the loop's Z: `get_model_edges`, `pick_loop`, `EdgeView`, `LoopPick`. Registered in `main.rs`.
6. **Model check** (`tpc-core/src/update.rs`). Check 7, the overhang.
7. **Frontend.** `session.ts` types and commands. `picking.ts`: `pickKind`, `setPickKind`, `clickEdge`, `clickPick`, `loadEdges`, island tops kept parallel to islands. `scene.ts`: edge layer and nearest visible edge, with a `mode` argument on `setPicking`. `OperationPanel.vue` and `Viewport.vue`: the contour's two buttons, edge mode routing.

**Checks**
* `cargo test --workspace`: all suites pass. `tpc-core` 219, `tpc-geom` 46, `tpc-app` 44 (1 ignored, unchanged), `golden_f1` 2 passed (1 ignored, unchanged).
* `cargo clippy --workspace --all-targets`: exit 0, no warnings.
* `npx vue-tsc --noEmit`: exit 0.
* New tests: four planner tests (full-height island, island below the top, no island, legacy edge contour); the geometry JSON round trip; an island top and an edge loop on the F1 model; footprint tests; two overhang tests (edge under a flange is refused, floor pick is not checked). The F1 golden is unchanged.
* Changed an existing test: `a_loop_picked_on_the_bottom_edge...` now uses the block's full rectangle, since its triangle left the block's top corner outside the loop, which is an overhang. `set_geometry_replaces...` uses a floor pick for its pocket-rim outline (the rim is the pocket's, not an outside profile).

**Not done / open**
* **In-app check not run.** The edge pick, the floor clear with islands and the island heights are checked by the tests only. The owner's check in the running app is the next step.
* **Model update does not re-check island tops.** An update that changes an island's height is not flagged. Check 5 covers only the floor.
* **MCP `set_geometry` has no `pick` key.** A floor loop set through the MCP plans as an outside contour, as it did before. The MCP would need `pick` to build a floor clear.
* **F1 OP02** has no stored `pick` (it was picked before D-88), so it plans as an edge loop. Its output is unchanged. Re-picking it as a floor clear is a choice for the owner.

**Records created**
* None in `testdata/`. Test scratch copies are written under the temp folder and removed.
* Not committed. Plan: `docs/superpowers/plans/2026-12-19-contour-pick-modes.md`.

---

## Entry 66 — 2026-12-19

**Summary:** The M1b exit is committed (commit on `m1b-stock-and-tool-refresh`, not pushed), and M1.5 is started: a local MCP server in the app binary, run with `--mcp`, that builds and posts a program through the same command layer as the UI (spec v4.81, D-86). Its exit test is met on the test path. The transport is an architect's call pending owner confirmation.

**Decisions**
* **Commit of the M1b exit (owner, 2026-12-19).** All working-tree changes went into one commit: the ribbon Setup, the origin triad, shared WCS (D-84), Top Centre import (D-83), move up and down, Clear islands, the edge-pick removal, D-85, the F1 check, and the toast timer (`TOAST_MS` 6000, bottom 24 px). The toast change was an uncommitted owner edit that this log had noted as pre-existing; it went into the commit with the rest.
* **M1.5 transport (D-86, architect's call, pending owner confirmation).** The server is `tpc-app --mcp`, a headless JSON-RPC 2.0 server on stdio. It is not a server inside the running window, which would need an HTTP transport (a new dependency) and a live link to the open session. The spec's "inside the app" is kept in the sense of one binary and one command layer.

* **Setup card origin choices (spec v4.87, D-83, owner direction 2026-12-19: "Setup card origin choices first").** A "Set from stock" choice in `SetupDialog.vue` sets X, Y and Z once from the stored stock box: Top centre, four Top corners, Bottom centre, four Bottom corners. The fields stay editable until OK. `vue-tsc --noEmit` exit 0. Not yet checked in the running app. No Rust change.
* **Bore (owner, 2026-12-19):** a bore is more like an inside contour than a drill. Not scheduled.

**Work completed**
1. **MCP server** (`src-tauri/src/mcp.rs`, new; `main.rs`). `initialize`, `ping`, `tools/list` and `tools/call` are answered. A notification gets no reply. A tool failure is a result with `isError: true`. Protocol errors are JSON-RPC errors (-32601 unknown method, -32700 parse). `main` runs the server before the Tauri builder when `--mcp` is given.
2. **Tools.** `state`, `open_project`, `import_step`, `save_project_as`, `add_setup`, `add_operation`, `set_geometry`, `set_parameter`, `preview_model_update`, `post`. The tools call the existing `*_in` functions, so checks, undo and the post are the UI's. `user_folder_data` is `pub(crate)` for the defaults and the tool library.
3. **Geometry format.** Loops are `[x, y, bulge]`, as spec 4.5 says (not `[x, y, z]`: the third value is the bulge). The client sets the outline, the islands, the floor Z (`bottom`) and the drill points, so the server does not pick from the viewport.
4. **Spec** (`Project Specification.md`). v4.81 note, 9.4 "Built", Section 12 M1.5 status, D-86.

**Checks**
* `cargo test -p tpc-app mcp`: 3 passed. The pocket test imports `testdata/f1/f1-fusion.step`, adds a `pocket.contour_parallel` operation, sets its geometry (outline 30 × 20, a three-arc island of radius 3, floor Z -4), saves to a temp `.tpc`, posts, then opens that file in a fresh session and posts it the UI way. The two programs are equal, and the program cuts. The refusal test: an operation with no geometry gives `isError` and writes no file. The protocol test covers initialize, notifications, tools/list, the unknown method and a parse error.
* `cargo test --workspace`: all suites pass (tpc-app 39 passed, 1 ignored, including the 3 new).
* `cargo clippy --workspace --all-targets`: exit 0, no warnings.
* stdio end to end: `tpc-app --mcp` with a scripted session (initialize, tools/list, import_step, add_operation, set_geometry, save_project_as, post). All replies are `isError: false`. The post wrote `/tmp/tpc-mcp-smoke.nc`, 74 lines. The file is in `/tmp`, not in the repository.
* Not done: the GUI was not driven for the M1.5 exit. The UI's post is the same function as the test's UI path, so the two programs are the same by construction, not by a separate GUI run.
* No new crate. `serde_json` is already a dependency of `tpc-app`.

**Records created**
* `/tmp/tpc-mcp-smoke.tpc` and `/tmp/tpc-mcp-smoke.nc` (scratch, outside the repository).
* The test writes its own temp files and removes them.

**Open**
* **Decided (owner, 2026-12-19, D-86, spec v4.82):** the stdio transport stays. No server inside the running window.
* **Output paths guarded (automated security review, 2026-12-19).** The review flagged that `post` and `save_project_as` could write any path and overwrite files. Now a write path must be absolute, have no `..`, not be a symlink, and end in `.nc`, `.gcode` or `.tap` (post) or `.tpc` (save). An existing file is refused unless the call sets `overwrite: true`. Reads (`open_project`, `import_step`, `preview_model_update`) are not limited; whether the reads and the write folder need a configured root is an open decision for the owner.
* **MCP tool and preset tools (spec v4.84, owner direction, 2026-12-19: "Build the tool and preset tools").** `list_tools`, `machine_limits` and `set_operation_tool` are added to `mcp.rs`, over `project_commands::{set_operation_tool_in, machine_limits_in, operation_cutting_in}`. The set tool checks the fit (a drill for a drill cycle, a mill otherwise). A chosen preset stages its linked spindle and feed through `preset_values_in`, as the card does. Without this, the stored speeds stayed (found by the new test: OP01 kept 12000 rpm after a preset with 200 m/min). Checks: `cargo test --workspace` 310 passed; clippy 0 warnings; a stdio run set `tool-1` with `preset-1` on OP01 and got spindle 3000 (the machine cap), feed XY 300 (0.05 × 2 flutes × 3000), feed Z 100. Not committed.
* **Demo, seen in the app (2026-12-19).** A stdio session built a pocket on `f1-fusion.step`, saved `TPC_SandBucket/MCP-pocket.tpc` and posted `MCP-pocket.nc`. The app opened the saved file, showed OP01 Pocket 1 on the model, and posted it through the UI to `TPC_SandBucket/MCP-pocket-ui.nc`. The two programs are byte-identical (`diff` empty). The program uses the default tool T6 (6.35 mm square endmill) and the default feeds F100/F300, because the MCP tool set has no tool choice yet and the client did not set feeds. Records created: `TPC_SandBucket/MCP-pocket.tpc`, `MCP-pocket.nc`, `MCP-pocket-ui.nc`.
* Auto setup and Optimise (9.4) are not built.
* Operations beyond the pocket, contour and drill are not in the MCP tool set (no delete, move or undo tools yet).
* Machine limits: the real spindle maximum is 3000 rpm (owner, 2026-12-19). The maximum feed in the CNC12 profile (600 mm/min) is a placeholder until a real machine is available; the owner will edit it then.
* Golden spindle (spec v4.85, owner direction, 2026-12-19): `F1-golden.nc` pocket S12000 changed to S3000, and `F1.md` updated. The drill's S2000 is within the maximum and is unchanged. The feeds are unchanged, so the D-75 check still holds.
* `testdata/f1/f1.tpc` still stores spindle 12000 on OP01 and OP02 (the project file was not changed; the golden is what the owner asked to change).

## Entry 65 — 2026-12-19

**Summary:** The F1 check in the running app is complete for the cut shapes, and the F1 end-to-end part of the M1b exit is met (spec v4.74). The owner counts the two D-81 checks in the exit: both pass on their test parts. The exit stays open until the owner decides the stepper mount sample (see Open). The open-item answers from the survey are applied: the edge-pick code is deleted, the contour's island problem has a Clear islands button (D-82), and the operation row menu now moves operations up and down through the undoable `MoveOperation` command. The two D-81 checks the owner asked for are run in the app. Check 5 on a moved floor passes its test. A hole picked on a true through hole passes on the M0 block. The owner's stepper mount sample has no vertical holes (its holes run along Y), so the drill pick refuses them; that is an open decision for the owner. Later in the session the owner asked for two things, both now built and checked in the app: the ribbon Setup command adds "Setup n" and opens its card, and an X, Y, Z triad is drawn at the origin of a setup whose folder has focus (spec v4.76).

**Decisions**
* **Owner answers applied (2026-12-19).** D-81 stands as written. The F1 test file is a scratch copy, and `testdata/f1/f1.tpc` is not changed. The edge-pick code (`viewport/pick.ts`, `pick.test.ts`, `get_model_edges`, `EdgeView`) is deleted. The owner confirmed D-62 to D-81. The stock-top origin is confirmed. The stock item from Entry 60 is closed by D-80. G-code line sync is deferred past M1b. The Scrapbook mockup is to be archived outside the repository after the exit passes; that move is not done.
* **Clear islands (D-82, spec v4.73, owner direction).** A floor-picked operation has a Clear islands button on the Geometry tab. It drops the islands and keeps the outline and the floor, and is staged until OK.
* **Import work zero at Top Centre of the stock (spec v4.75, D-83).** Owner direction, 2026-12-19. A new import and an empty setup put the work zero at the middle of the stock in X and Y and at its top in Z. Before this, only Z was at the stock top, and the spec and a code comment said identity WCS; both are corrected. The Setup card will offer Top Centre, one of four Top Corners, or Bottom Centre or Bottom Corner. Only Top Centre is built for M1b. Tests: the import tests pass (14), the workspace passes (303), and clippy is clean. `StepperMount.tpc` keeps its stored origin 0. In the running app, `z_axis_motor_ap242.step` imported into a new untitled project gives Setup 1 an origin of X 0, Y 12, Z 46: the middle of its stock in X and Y, and its top in Z. The Setup card has no origin choice yet; its origin is typed in.
* **Move up and Move down (spec v4.74, 8.2, 8.7).** Architect's call, within the owner's "finish M1b": the row menu uses the existing `MoveOperation` command, so it is one undo step with the label "Move operation". The target is the neighbour's program index, within the same setup. Drag-to-reorder is not built.
* **Setup from the ribbon; origin triad (spec v4.76, owner direction, 2026-12-19).** The ribbon Setup command adds the setup, makes it active, and opens its card. A setup added this way takes the Top Centre origin (D-83), so the card and an import agree. The triad is a view aid: it is not saved and not part of the program. Architect's call: the triad shows while the setup's folder has focus (the same rule as the stock box), not for the active setup alone.
* **Setups may share a WCS (D-84, amends D-66, spec v4.77).** Owner correction, 2026-12-19: "All setups added to a project can share the same WCS." The unique-slot refusal is removed from the setup add and edit checks and from the planner. The slot must still be G54 to G59. A new setup takes the first free slot, or G54 when all six are used. The program selects the slot and writes no offset. Owner confirmed the rationale: standard G-code carries only the modal WCS word, so the program cannot see the control's offset table, and the operator re-zeroes the slot between part flips, as in common CNC practice. The program does not check the offsets.

**Work completed**
1. **Reorder** (`project_commands.rs`, `main.rs`, `session.ts`, `BrowserItem.vue`). `move_operation_in` and the `move_operation` Tauri command call `MoveOperation`. `moveOperation(id, to)` wraps it in the session. The row menu's Move up and Move down are enabled; each is greyed at the ends of its setup. A new test, `an_operation_moves_in_program_order_as_one_undo_step`, checks the move and its undo.
2. **Edge-pick removal** (`project_commands.rs`, `main.rs`, `session.ts`). Deleted with the owner's approval (see Decisions).
3. **Clippy fixes** (`tpc-geom/src/faces.rs`, `tpc-geom/src/lib.rs`). `FloorLoops` type alias; `is_none_or` replaces `map_or(true, ...)`.
4. **Clear islands** (`picking.ts`, `OperationPanel.vue`). See Decisions.
5. **Spec** (`Project Specification.md`). v4.72 and v4.73 notes (from earlier in the session), v4.74 (this entry's reorder note and F1 status), and v4.76 (the ribbon and triad).
6. **Setup from the ribbon, origin triad, setup origin** (`project_commands.rs`, `Ribbon.vue`, `browser.ts`, `BrowserTree.vue`, `Viewport.vue`, `viewport/scene.ts`). `add_setup_in` sets the new setup's origin with `import::top_centre`, and drops an unused variable. `Ribbon.vue` runs `addSetup()`, then sets the setup active, opens its card, and opens the Setup manager (the card only renders when that manager is open). Focus on a setup row sets `focusedSetupId`. The viewport's `setOriginTriad` draws an `AxesHelper` at that setup's origin, drawn over the part (depth test off), and hides it on blur.

**Checks**
* `cargo test --workspace`: all suites pass, no failures. The new reorder test passes on its own.
* `cargo clippy --workspace --all-targets`: no warnings.
* `vue-tsc --noEmit` exit 0. `vite build` exit 0.
* In the running app, on the saved scratch project `F1-d81-full.tpc`:
  * Pocket (OP01, T1): the pocket floor is picked at Z -4 with the island.
  * Contour (OP04, T1): the boss top is picked at Z 0 (outline 8 vertices, one island), the island is cleared, and the bottom offset is -4. Stepdown 2, climb. Committed. The toolpath is drawn 3 mm outside the boss.
  * Drills: OP02 is G83 at (26, 0), and OP03 is G81 at (-26, 0), both to Z -8 with R5.
  * Reorder: Move up is used on OP03, then on OP04 twice. The order is now Pocket, Contour, G81, G83. Undo restores the previous order as one step, and Redo reapplies it.
  * Post output (`F1-d81-full.nc`, 1789 bytes): the pocket levels Z -2 and -4, the contour at Z -2 and Z -4 with the corner arcs (R8, centres at ±15, ±10), G81 at -26 and G83 at +26 with Q2 and G80 after each. Compared with `testdata/f1/F1-golden.nc` by cut shape (D-75): the pocket and contour loops match. The drill lines match exactly. Differences: feeds (F100/F300 for the project's defaults, against F400/F1200 in the golden); spindles (S2610, S2800, S1910, against S12000 and S2000); the drill tool (T4, the project's 3.3 mm test tool, against golden T2); and the app omits repeated axis words, and does not split the contour at (23, 0). **Correction (2026-12-19, after the owner's question):** the feed difference is a cut-shape difference. D-75 counts each piece's feed, so the in-app run does not yet meet D-75 and needs the golden feeds set on the operations, then a re-post and compare. The spindle speeds, the drill tool number and the omitted axis words are not part of the cut shape.
  * Update model on `testdata/f1/f1-fusion.step`: the report opens, reads "Frame shift 0.000 mm. Nothing has changed yet.", and lists every operation as passing. Escape closes it without applying (Save stays greyed).
  * Quit (Cmd+Q) with unsaved edits (one Undo): the dialog reads "Save changes to 'F1-d81-full.tpc' before quitting?" with Don't Save, Cancel and Save. Cancel keeps the app open. Save and Don't Save were not clicked.
* Update model check 5 on a moved floor, `testdata/f1/f4/f4-d-shallow-bottom.step`, on the saved scratch project: frame shift 14.000 mm. OP01 (pocket) and OP04 (contour) pass. The two drills fail: "the picked floor at Z -8 is not a level of the new model" and "depth bottom -8 is below the new model bottom -6.000". This matches `f4_d_shallower_model_invalidates_the_two_drills_on_depth`. Cancelled, nothing applied.
* Through hole, `testdata/m0_block_ap214.step` (a new untitled project, not saved): the M0 block's Ø6.6 through hole picked by a click on its wall. The card shows "Drill points: 1" and "Hole bottom Z: 0", which is the model bottom (block Z 0 to 20). Cancelled, no operation kept.
* The owner's stepper mount, `testdata/z_axis_stepper_mount_ap214.step`: the bore and the small holes are circles on the large face, so their axes run along Y. A click on the bore wall reports "that face is not a vertical hole". The drill pick accepts only vertical cylinders (`tpc-geom/src/faces.rs`), so the sample's through holes cannot be drilled on the Z axis in S1 as the part is placed.
* Not checked: the Save and Don't Save branches of the quit prompt. Entry 65 is written before these checks, so the verdict above supersedes the earlier "not checked" list.
* Build after the triad and ribbon changes: `cargo test --workspace` 303 passed, 0 failed; `cargo clippy --workspace --all-targets` 0 warnings; `vue-tsc --noEmit` exit 0.
* **F1 with the golden feeds, in the running app (D-75, 2026-12-19).** The scratch project `TPC_SandBucket/F1-d81-full.tpc` was opened and its feeds were set on the cards and staged until OK: OP01 pocket Feed XY 1200 and Feed Z 400 (was 300 and 100); OP04 contour Feed XY 1200 and Feed Z 400 (was 300 and 100); OP03 drill (G81) Feed Z 150, already the golden's. Posted to `TPC_SandBucket/F1-golden-feeds.nc` (1799 bytes, a new file). `F1_COMPARE_FILE=… cargo test -p tpc-post --test golden_f1 f1_compare_posted_file -- --ignored` reports "cut shape matches the golden". Control: the earlier default-feed post, `F1-d81-full.nc`, fails with 148 pieces only in each side, each differing by feed (300 against 1200, and 100 against 400 for the plunges). Spindle speeds and the drill tool number are not compared. The scratch project was not saved: its unsaved feed edits are in the app only, and `F1-d81-full.tpc` on disk still holds the default feeds.
* Build after the shared-WCS change (D-84): `cargo test --workspace` 303 passed, 0 failed (the refusal tests became acceptance tests, and the planner test now checks that a shared slot selects its origin); `cargo clippy --workspace --all-targets` 0 warnings; `vue-tsc --noEmit` exit 0. Not yet checked in the running app.
* In the running app (dev build, untitled project, not saved): the Setup ribbon button added "Setup 2" (WCS G55) and opened its card at once. Its origin is X 0, Y 12, Z 46, the Top Centre of the stock. Escape closed the card, and the setup was kept. Focusing the "Setup 2" row drew the triad at the origin on the stock's top face. Clicking the Tool Library row blurred it, and the triad hid. (That click also opened the Tool Library Manager, which was cancelled with no change.)
* A batch of keystrokes went to VS Code once, because the app was behind it. It typed into VS Code's Source Control panel and saved the open spec unchanged. Nothing was committed or staged, and no repo file changed beyond the intended edits. The app must be frontmost before keystrokes.

**Records created (CLAUDE.md, owner's libraries)**
* `Developer/TPC_SandBucket/F1-d81-full.tpc` (saved, the project used for the checks, contains OP01 to OP04 in the golden order).
* `Developer/TPC_SandBucket/F1-d81-full.nc` (post output from the checks).
* In the untitled project (not saved, not written to disk): `z_axis_motor_ap242.step` imported, and "Setup 2" added through the ribbon. Nothing was written to `TPC_SandBucket/` in this part of the session.
* `Developer/TPC_SandBucket/F1-d81-moved.nc` (post output after the first reorder, before the contour was re-added; kept).
* Earlier scratch files `F1-d81.tpc` and `F1-d81.nc` are left unchanged. Tools, machines and fixtures were used, not created: T1 (6 mm, F1 test), T4 (3.3 mm drill, F1 test) and the default preset.
* Nothing was written to `testdata/`. Nothing was committed.

**Observations (not investigated)**
* The Preset dropdown on the operation card lists "Default preset" twice.
* After Undo then Redo, the project is marked modified (dot) even though its content matches the last save. Undo and Redo dirty tracking may be counting the redo as a change.
* The app restarted when the Rust code was rebuilt by `tauri dev`. Unsaved work was lost. The dev app now needs a save before a backend rebuild.
* Pre-existing uncommitted changes that were not made in this session are still in the tree: `TOAST_MS` 4000 to 6000 in `session.ts`, and the toast bottom 18 px to 24 px in `styles.css`.

**Open**
* **M1b exited (owner, 2026-12-19, spec v4.80).** Section 12 is marked exited. Its exit conditions are on the record: F1 with the golden feeds passes D-75 (v4.78), Undo/Redo and Update model work in the UI, and the stepper mount question is closed. M1.5 (MCP server) is next and is not started.
* **Decided (owner, 2026-12-19, D-85, spec v4.79):** the stepper mount sample's horizontal holes are left out of S1. Orienting a part so such holes are vertical is S3 work. The M1b exit no longer depends on this sample. The M0 block shows the vertical through-hole pick works.
* Drag-to-reorder is not built (menu only).
* Later, not M1b (D-84): the post-processor inserts comments advising the operator to set a shared WCS's offset to the setup's origin before that setup runs.
* Scrapbook: moved out of the project folder by the owner (2026-12-19). Closed.
* F1 in the app with the golden feeds: done (2026-12-19), see Checks. The F1 item of the M1b exit is met on this evidence. The stepper mount decision is still open.
* Commit: not done. The owner has not asked for one.

---

## Entry 64 — 2026-12-18

**Summary:** Operation geometry is picked by face (spec v4.71, D-81). A contour or pocket takes its outline, islands and floor from one picked floor face, and its top from a start point (stock top or model top) plus an offset. A drill takes its point and bottom from the picked hole face. The passes split the old stock to leave into radial and axial allowances. The backend and the viewport are built and their tests pass; the change is not yet checked in the running app and is not committed.

**Decisions**
* **Geometry by face (D-81, spec v4.71; amends D-63 and D-74).** Owner direction, 2026-12-18, after a survey of the operation card: the bottom comes from the picked model face, not the stock. The top is the stock top unless "Start from" is model top. Offsets are signed Z, positive up. Old operations are replaced, not converted; the owner will re-pick them.
* **Architect's calls, pending owner confirmation (D-81).** Key names: `depthTopFrom`, `depthTopOffset`, `depthBottomOffset`, `zBottomOffset`, `axialStockToLeave`. Offsets and axial allowance default to zero. A face with no single outer boundary is refused with a reason. A floor face above the top is refused.

**Work completed**
1. **Core depths** (`tpc-core/src/strategy.rs`, `project.rs`). The top is the stock top or the model top, plus `depthTopOffset`. The bottom is the picked floor Z (`geometry.bottom`) plus `depthBottomOffset`, or the picked hole bottom plus `zBottomOffset` for a drill. With no pick, the bottom is empty and the planner refuses the operation ("needs its floor face picked" or "needs its hole face picked"), so an empty new operation can still be added.
2. **Passes and planner** (`plan.rs`, `toolpath.rs`). Contour and pocket use `radialStockToLeave` for the sideways allowance and `axialStockToLeave` for the floor allowance.
3. **Update model** (`update.rs`, `command.rs`). Check 5 (new): a picked floor Z must still be a level of the new model, within 0.01 mm. Check 4 now uses the derived depths.
4. **Face data** (`tpc-geom/src/faces.rs`, new; `edges.rs`, `lib.rs`). Faces are classed as floor (horizontal plane), hole (vertical cylinder) or other. A floor face gives its outline, islands and Z. A hole gives its centre, radius and bottom. The packed mesh carries one face number per triangle.
5. **Tauri** (`project_commands.rs`, `main.rs`). `pick_floor(face)` and `pick_hole(face)` replace `pick_loop`. `get_model_mesh` sends the face numbers.
6. **Viewport** (`viewport/scene.ts`, `Viewport.vue`, `meshCodec.ts`). The face under the pointer is raycast, outlined on hover, and picked on click. The staged picks are drawn over the part. The edge pick is no longer used.
7. **Operation card** (`OperationPanel.vue`, `picking.ts`, `session.ts`). Labels: Start from, Top offset, Bottom offset from floor, Bottom offset from hole, Radial stock to leave, Axial stock to leave. The Geometry tab shows the picked floor or hole Z. The old D-74 watch, which set Depth bottom from an edge, is removed.
8. **Spec** (`Project Specification.md`). v4.71 revision notes, D-81, and the D-63 and D-74 amendments. The status line now says the code is built and not yet checked in the app. The live references to the old keys (JSON examples, strategy and common-group tables, the drill row, F4 (d)) now use the v4.71 keys. The model-update check list is now 4 depths, 5 picked floor level (D-81), 6 retract (D-3). The code comment on the retract check is renumbered to match.

**Checks**
* `cargo test`: tpc-geom 44 passed. tpc-core 211 passed, with f4 5 passed and f5 2 passed. tpc-post golden 2 passed, with 1 ignored. tpc-app 35 passed, with 1 ignored (the probe, as before).
* `vue-tsc --noEmit` clean. `vite build` passes.
* `pick.test.ts` (the screen-edge pick, now unused): 7 passed.
* In the running app (dev build, not saved): F1-fusion.step imported into a new project. Pocket OP01: the ring at the stock top picked as the floor (Z 0, outline 8 vertices, 1 island). The pocket floor (Z -4, 4 vertices, the boss as island) was picked and kept. Axial stock to leave 0.5 gave the first pass at Z -2.117 and the floor pass at Z -3.500, as expected. The toolpath stayed inside the outline. Drill OP02: the boss wall picked as a hole (bottom Z -4). Bottom offset from hole -2 was stored and the card reopened with -2. The playback read Z -5.558 on the plunge, then a rapid retract. The exact bottom (-6 expected) was not read, because the playback scrub is too coarse to catch it.
* A click off the part gives "No model face under the pointer. Click on a face." The picked floor was drawn over the part (blue fill, outline and island lines). The hover overlay was not confirmed on screen.
* Not checked in the app: Update model on a moved floor (check 5), Post, and a hole picked on a true through hole.

**Records created**
* In the app, an untitled project with OP01 (pocket) and OP02 (drill) is open and not saved. Nothing was saved, and nothing was written to `testdata/`. `testdata/f1/f1.tpc` still has the old keys (depthTop, depthBottom, zBottom, stockToLeave). Its tests carry the old values in memory, so the file is not changed.

**Open**
* Owner to confirm the D-81 architect's calls above.
* Owner to decide whether to migrate `testdata/f1/f1.tpc` to the new keys. That overwrites an existing file, so it needs confirmation.
* Owner to decide whether to delete the unused `tpc/src/viewport/pick.ts` and `pick.test.ts`, and the edge-only backend (`get_model_edges`, `EdgeView`). Deletion needs confirmation.
* Real-app check of the picks and offsets, in a new test project (not in `testdata/`).
* Carried from Entry 63: the Update model warning for a fixed box that no longer holds the model; the Setup viewport ghost.
* Nothing is committed. The uncommitted work is listed in `git status`.

---

## Entry 63 — 2026-12-18

**Summary:** The Setup card's stock has two modes, as in Fusion. A relative size box is the model's bounding box plus side, top and bottom offsets, with round up to nearest, and it follows the model when the model is updated. A fixed size box is a width, depth and height, and for each axis a model position (Center, Min or Max) with an offset; it keeps its size and follows its position when the model is updated. The Mode choice replaces the greyed "Stock offset (tbd)" row (D-80, spec v4.69 and v4.70).

**Decisions**
* **Two stock modes (D-80, spec v4.69).** Owner direction, 2026-12-18: "2 modes is plenty."
* **Fixed box by size and model position (D-80, spec v4.70).** Owner direction, 2026-12-18, after a recommendation to adopt Fusion's width, depth and height with a model position: "yes, go ahead". The box follows its position on Update model, and keeps its size. A file's fixed box, stored as min and max alone, keeps its place: it is sized from its own place when the file is opened.
* **Architect's calls, pending owner confirmation (D-80).** A relative box needs a model. Offsets and sizes must be zero or more. Round-up growth is split equally between the two sides. A fixed box with a size needs a model; an empty project's zero box needs none. The position choices are Center, Min and Max, and Fusion's full list has not been checked. The card does not show the model's dimensions yet. A relative stock shows its current place in the card, so switching it to fixed does not move it.

**Work completed**
1. **Stock fields** (`tpc-core/src/project.rs`). `StockBox` has `mode` (`fixed` or `relative`), `placement` (fixed only: `size`, `anchor` and `offset` per axis), and `sideOffset`, `topOffset`, `bottomOffset`, `roundUp` (relative only). A box with no placement is a file's min-and-max box. The new keys are written only when used.
2. **Stock module** (`tpc-core/src/stock.rs`, new). `relative_box` and `fixed_box` compute the box from the model. `placement_of_box` gives a box's size and centre offset, which converts a file's box and gives the card its view of a relative box. `resolve` and `resolve_project` set min and max from the mode, the model and the stock's values; with no model, a zero box is left alone.
3. **Session** (`tpc-core/src/session.rs`). The model's bounds are cached and kept in step with each execute, undo and redo, so the card does not read the STEP again. Opening a file resolves its stock boxes; the file stays clean.
4. **Edit setup and add setup** (`command.rs`). Both resolve the stock from the model before the setup is checked. A relative stock, or a fixed box with a size, with no model is refused. Update model resolves each stock to the new model, and undo restores the old stock.
5. **Import** (`import.rs`). A new project's setup and a setup filled by Import STEP are relative with zero offsets.
6. **Tauri** (`project_commands.rs`). Each setup in the summary carries its size, anchor and offset for the card. The edit takes mode, offsets, size, anchor and offset; min and max are no longer sent.
7. **Setup card** (`SetupDialog.vue`, `session.ts`). Mode: Relative size box or Fixed size box. Fixed shows Width (X), Depth (Y) and Height (Z), each with a Position (Center, Min or Max) and an Offset. Relative shows Side, Top, Bottom and Round up to, with a note.

**Checks**
* `cargo test --workspace`: tpc-core 208 passed. tpc-app 35 passed with 1 ignored (already ignored before this entry). The other crates pass.
* New core tests cover the box maths for both modes, the anchor and centre placement, a sized box moving with its anchor, a file's box keeping its place on open, the card's view of a relative box, the empty-project zero box, the edit and update paths, and the file format.
* `vue-tsc --noEmit` clean. `vite build` passes.
* In the running app (dev build, not saved): F1-fusion.step imported into an untitled project. The card opened in Relative size box. Switched to Fixed size box, which showed Width 60, Depth 40, Height 20, all Center with offset 0. Width set to 80, X position Min, X offset 5, then OK: the stock box spans X −25 to 55 (the model is −30 to 30). Reopening the card showed those values. Cancel changed nothing. The dev app was stopped with the untitled project unsaved.
* Not checked in the app: Update model with a fixed box that has a non-centre position (the core test covers the centre case), Round up to, negative-size refusal, and saving and reopening a file with the new keys.

**Records created**
* None saved. Nothing was written to `testdata/`.

**Open**
* **Update model and fixed stock:** whether the report warns when a fixed box no longer holds the new model. Not built.
* **Setup card:** the model's dimensions are not shown.
* **Position choices:** Center, Min and Max only. Fusion's full list to be checked.
* **Spec:** D-80 and v4.69 to v4.70 await the owner's confirmation.
* Carried from Entries 60 to 62: D-77 to D-79, the temporary input style, the refresh-time clash check, and the toast wording.
* Not committed.

---

## Entry 62 — 2026-12-18

**Summary:** The Post clearance dialog (D-78) and the quit save prompt (D-79) were checked in the running app. Cmd+Q showed no prompt at first, because the built-in Quit ends the app on macOS without the exit hook. The app menu now has its own Quit item that goes through the same check. The clearance dialog also ran the operation ID into its name, and that is fixed.

**Work completed**
1. **Quit menu** (`tpc/src-tauri/src/main.rs`). The app menu's Quit is a custom item, "Quit ToolpathCraft", with Cmd+Q. It calls `request_quit`, which shows the save prompt when there are unsaved edits and exits otherwise. The other menu items are the predefined ones, rebuilt with the same names. They were not compared with Tauri's default menu.
2. **Clearance dialog spacing** (`tpc/src/components/ClearanceDialog.vue`). The operation ID and name were joined ("OP02Outside contour"). They are now separated by a space.

**Checks in the running app** (`npm run tauri dev`; `testdata/f1/f1.tpc` opened and not saved)
* Post with every operation at the standard clearance (25 mm): no warning, straight to the save dialog. Pass.
* OP02 set to 40 mm, then Post: the dialog lists "OP02 Outside contour, 40 mm, setup default 25 mm", with Cancel and Proceed. Pass (after item 2).
* Proceed: the file was written to `/tmp/tpc-check/f1-proceed.nc`, outside the repository. It has Z25.000 throughout and no Z40. The project stayed unsaved, and OP02 keeps 40 mm. Pass.
* Cmd+Q with unsaved edits: the prompt "Save changes to f1.tpc before quitting?" appeared, with Don't Save, Cancel and Save. Cancel kept the app open. Don't Save quit it. Pass, after item 1. Before item 1 the app quit with no prompt.
* Title-bar close with unsaved edits: the same prompt appeared, and the window stayed open. Pass.
* Cmd+Q with no unsaved edits: the app quit at once. Pass.
* The quit prompt appeared, so the `core:default` permission covers the `quit-requested` listener. This closes the check listed in Entry 61.
* Not checked: the Save button on the quit prompt (it would write `testdata/f1/f1.tpc`), and Escape on the dialogs.

**Decisions**
* None new. D-77, D-78 and D-79 remain architect's calls pending owner confirmation.

**Checks**
* `vue-tsc --noEmit` clean. `vite build` passes.
* `cargo test -p tpc-core`: 193 passed.
* `cargo test -p tpc-app`: 35 passed, 1 ignored (already ignored before this entry).
* Test runs were made after the last code change (item 1).

**Records created**
* None. No tools, machines, setups or projects were created or saved. `testdata/f1/f1.tpc` was opened and not saved, and it is unchanged in `git status`.

**Open**
* **Quit**: the Save button on the quit prompt has not been checked. It writes `testdata/f1/f1.tpc`, so it needs the owner's OK.
* **Dialogs**: Escape is not checked. Save As for an untitled project and Post with several setups are not checked.
* **Spec**: D-77, D-78, D-79 and the v4.66 to v4.68 notes await the owner's confirmation.
* **Clearance**: the owner confirms the 25 mm rule and the highest-default rule for several setups (D-78). Whether operations may keep their own clearance in one program is undecided.
* **Stock** (from Entry 60), **temporary input style** (from Entry 61), **refresh-time clash check** and **toast wording** (from Entry 60) remain open.

---

## Entry 61 — 2026-12-18

**Summary:** Post now checks each operation's clearance Z before it plans, and names the operations that differ from the program clearance, with Cancel or Proceed (D-78). Closing the window or quitting with unsaved edits asks to save, as the in-app Close already did (D-79). The spec is at v4.68. A temporary CSS rule makes input boxes light grey so the number spinner arrows show.

**Decisions**
* **Post warns about clearance and can proceed (D-78, spec v4.67).** Architect's call, pending owner confirmation. Post needs one clearance Z for the whole program (the M1 rule). The program clearance is the highest standard clearance of the setups that hold operations: stock top plus the profile's `clearance_z`, or 25 mm when unset (4.4). Operations that differ are listed. Proceed plans a copy of the project at the program clearance. The project itself keeps each operation's own value and is not changed.
* **Quit with unsaved edits asks first (D-79, spec v4.68).** Architect's call, pending owner confirmation. Window close and Cmd+Q are held while the project has unsaved edits, and show the D-73 dialog worded "before quitting". The in-app Close button is unchanged.

**Work completed**
1. **Clearance warning before Post** (`tpc-core/src/plan.rs`, `session.rs`, `project.rs`, `strategy.rs`). `clearance_check` returns the program clearance and the operations whose clearance differs from it. `with_program_clearance` makes the copy that Proceed plans. `plan_for_post` takes a `proceed` flag. The default clearance rule now lives in one function, `standard_clearance`, which the card's default also uses. Tests: `clearance_check_is_quiet_when_every_operation_is_at_the_program_clearance` and `an_operation_off_the_program_clearance_is_named_and_proceeding_plans_at_the_program_clearance`.
2. **Tauri and dialog for Post** (`project_commands.rs`, `main.rs`, `session.ts`, `ClearanceDialog.vue`, `App.vue`). `clearance_check` is a new command, and `post_project` takes `proceed`. Post checks first and opens the dialog when operations differ. Proceed posts at the program clearance, and Cancel posts nothing.
3. **Quit with unsaved edits** (`src-tauri/src/main.rs`, `project_commands.rs`, `session.ts`, `App.vue`, `CloseDialog.vue`). The window's close request and `ExitRequested` are held with `prevent_close` and `prevent_exit` while the project is dirty. The backend emits `quit-requested`, and the frontend shows the dialog. Save and Don't Save call `quit_app`, which sets a flag and exits. Test: `the_quit_prompt_is_for_unsaved_edits_only`.
4. **Temporary input style** (`tpc/src/styles.css`). Input boxes have a light grey background and dark text, so the number spinner arrows show. The rule is marked temporary in the file.
5. **Spec.** v4.67 (D-78) and v4.68 (D-79) revision notes, with rows in the decided table.

**Checks**
* `cargo test -p tpc-core`: 193 passed.
* `cargo test -p tpc-app`: 35 passed, 1 ignored (already ignored before this entry).
* `vue-tsc --noEmit` clean. `vite build` passes.

**Not verified in the app**
* The Post clearance dialog.
* Window close and Cmd+Q with unsaved edits.
* Whether the `core:default` permission covers the `listen` call for `quit-requested`. If the quit dialog never appears, check this first.

The app was running in another session on port 1420, so no app checks were run in this session.

**Records created**
* None. No tools, machines, setups or projects were created or saved in this session.

**Open**
* **Clearance**: the owner confirms the 25 mm rule and the highest-default rule for several setups (D-78). Whether operations may keep their own clearance in one program is undecided. That would need a planner change.
* **Quit**: the owner confirms D-79. Test the close and Cmd+Q paths in the app.
* **Stock** (carried from Entry 60): the owner chooses one of the three options.
* **Temporary input style**: remove it when the spinner fix is made.
* **Spec**: D-77, D-78 and D-79 and the v4.66 to v4.68 notes await the owner's confirmation.

---

## Entry 60 — 2026-12-18

**Summary:** The stock box no longer flickers over the model: its faces and edges are pulled towards the camera, as the model's edge lines already were. A toolpath refusal caused by two tools on one T number now has a remedy: the Tool Library dialog refreshes the project's tool copies from the library (D-77). The spec gets a table of contents with explicit section anchors, and revision v4.66.

**Decisions**
* **Tool copies refresh from the Tool Library (D-77, spec v4.66).** Architect's call, pending owner confirmation. A refresh is the explicit snapshot refresh that Section 4.5 already names. It is one undo step, and it is refused with no change when a tool the project uses is missing from the library.
* **Stock overlay offset is display-only.** No spec change: the stock faces and edges are drawn with a polygon offset, and no stored value changes.

**Work completed**
1. **Stock box flicker** (`tpc/src/viewport/scene.ts`). The default stock is the model's bounding box, so its faces and edges coincide with the part's faces, and the depth test flickers there. The stock faces and edges now use the same offset as the model's edge lines (`pullTowardCamera`). Faces draw at render order 0 and edges at 1. A/B check on F1 imported through Import STEP: with the offset off, striped z-fighting shows on the top face, the boss and the sides; with it on, the same view is clean. Checked at one view only, not while orbiting or at other zooms.
2. **Stock is already user-definable.** The Setup card (browser row ⋯ → Edit...) has Min and Max stock fields in model mm. On F1, X was set to ±45 mm (the model is ±30), and OK was accepted. The box enlarged to match. The ribbon Stock button stays greyed (S2, D-36), and the card's "Stock offset" row stays tbd. The owner has not yet chosen how to proceed (see open items). The check used an unsaved in-memory project. Nothing was saved.
3. **Contents and anchors** (`Project Specification.md`). A Contents list links to the 15 top-level sections. Each section heading now has an explicit `<a id>` anchor, because the links built from heading text did not work reliably in the owner's viewer. A script checked that every link has a matching anchor. Not checked in a rendered viewer.
4. **Toolpath refusal "T number N is used by 'A' and 'B'"** (`tpc-core/src/command.rs`, `plan.rs`, `tool.rs`). Cause: a project holds copies of the library tools it uses. A library renumbering leaves a copy with its old number, and then copying in a library tool with that number gives two copies on one number. The planner refuses the program. Remedy: `RefreshTools` (core, one undo step), `refresh_tools` (`project_commands.rs`, registered in `main.rs`), and a "Refresh project" button in the Tool Library dialog (`ToolLibraryDialog.vue`, `session.ts`, `styles.css`). The button is greyed with no project open, or while the selected tool has unsaved edits. New core test: `refresh_tools_clears_a_copy_that_a_renumbered_library_left_in_conflict`. The owner checked the button in the app.

**Checks**
* `cargo test -p tpc-core`: 191 passed.
* `cargo test -p tpc-app`: 34 passed, 1 ignored (already ignored before this entry).
* `vue-tsc --noEmit` clean. `vite build` passes. `pick.test.ts`: 7 passed.

**Records created**
* None saved. The F1 import and the stock edit were in an unsaved project. Nothing was written to `testdata/`.

**Open**
* **Stock**: the owner chooses one of (1) the Setup card is enough, (2) the ribbon Stock button opens the Setup card (S2, needs the go-ahead), or (3) a stock allowance, which needs a spec decision first ("Stock offset", tbd).
* **Stock flicker**: check it at other zooms and while orbiting.
* **Refresh**: a check when an operation copies in a library tool whose number a project copy already holds. Not built; the clash is found at planning. The button shows only when a tool is selected in the dialog.
* **Toast wording**: the code says "T number N is used by 'A' and 'B'". The owner reported "T1 is shared by 2 tools". The build that shows the second wording has not been found.
* **Spec**: D-77 and v4.66 await the owner's confirmation.

---

## Entry 59 — 2026-12-17

**Summary:** The F1 fixture was built through the UI for the first time: four operations on a new project, all valid, posted, and compared with the golden. Compared by cut shape (D-75), the UI output matches the golden. The pocket island is the same circle written in a different number of arcs, and the tool numbers differ because the project library numbers its tools differently. The session also committed the stock-box focus change and changed the golden test to compare cut shape. Later the same day, Undo/Redo and the Update model report were checked in the app, and a regression test now covers a contour picked on the model's bottom edge.

**Decisions**
* **The golden comparison checks the cut shape, not the motion line by line (D-75, spec v4.64).** Owner direction, 2026-12-17. A circle or straight edge may be written in a different number of commands, and a loop may start at a different vertex, so long as the cut is the same. The F1 golden is unchanged.
* Owner's earlier answers still apply: rim pick left as is (Depth bottom from a top-edge pick is the model top), and the stock box focus behaviour as in `f3c2d15`.

**Work completed**
1. **Stock box while its Setup row has focus** (`f3c2d15`, committed and pushed). `browser.ts` holds `stockHidden` and `setStockShown`. The setup row takes focus and hides the box on blur. A row's ⋯ menu keeps it shown.
2. **F1 built in the UI** on `TPC_SandBucket/F1-ui.tpc` (imported from `f1-fusion.step`, setup "Top", WCS G54):
   * OP01 Pocket 1: T3 6 mm flat endmill, feed XY 1200, feed Z 400, spindle 12000, flood. Outline on the pocket's near rim (Z 0), Depth bottom typed -4, island on the cylinder top rim, Depth top 0, stepdown 2, stepover 2.4, climb. Clearance 25, retract 5, feed to height 5.
   * OP02 Contour 1: T3, feed XY 1200, feed Z 400, spindle 12000. Outline on the boss's front-left outer rim, Depth bottom typed -4, Depth top 0, stepdown 2, climb. Feed to height 5.
   * OP03 Drill 1: T4 3.3 mm drill, feed Z 150, spindle 2000, G81, one point at (−26, 0), Z bottom -8, clearance 25, retract 5.
   * OP04 Drill 2: T4, feed Z 150, spindle 2000, G83, one point at (26, 0), Z bottom -8, peck 2, clearance 25, retract 5.
   * All four rows show green, and their toolpaths draw.
3. **Post** from the UI to `TPC_SandBucket/F1-ui.nc`, then compared with `testdata/f1/F1-golden.nc`:
   * The drill blocks match: `G98 G81` at X-26 and `G98 G83` at X26 with Q2, R5, Z-8, F150, S2000, and `G80` after each.
   * The outer rectangle, both crescents and the contour match.
   * The pocket island is the same circle but starts at (3, −5.196) and is written as three 120° arcs. The golden starts at (6, 0) with two half-circles. The planner applies D-71 to the vertices it has, so the cut is the same. The earlier line-by-line compare (`cmp.py`) reported 65 differences from segment 9 on, all caused by this one index shift. Under the cut-shape rule the output matches (see item 4).
   * Tool numbers: T3 for the 6 mm and T4 for the drill, where the golden has T1 and T2. G43 H follows the same numbers.
   * Header, footer, M-codes and tool numbers are not compared (spec 11.2).
4. **Golden test by cut shape** (`tpc/crates/tpc-post/tests/golden_f1.rs`, D-75). Replaces the index-based comparison. Each XY feed move is a directed piece at its Z level with its feed, arcs are split at fixed 15° angles, and collinear lines that run the same way are joined. Drill cycles are compared by parameters. Two fixes found while testing the rule: a grid point on an arc end is not a new break, and 0° and 360° are one break. Checks: `f1_matches_golden` passes on the fixture output; the posted-file check (`f1_compare_posted_file`, ignored, reads `F1_COMPARE_FILE`) reports `F1-ui.nc` and `F1-walkthrough.nc` as matching; two altered copies of the golden fail (a drill depth -8 to -7, and a cutting move X -12 to -12.5). `cargo test -p tpc-post` passes. Spec v4.64 (11.2, D-75) and `testdata/f1/F1.md`'s checks list are updated.

**Observations (not fixed)**
* A tool change on the card does not refresh stepover, stepdown or the speed defaults. They still reflect the previous tool (2.54 and 2.116667 for the 6.35 mm tool). They had to be set by hand.
* Changing the spindle recalculates the linked feeds (feed XY and feed Z). Feed values set before the spindle must be entered again afterwards.
* The drill card's tool default is T2 (5 mm twist drill). The drill cycle ignores Feed XY, so it was left at its recalculated value.
* A rim pick sets Depth bottom to Z 0, which cuts nothing for a pocket. Already open; owner left it as it is.

**Checks**
* The UI build and post are verified by the app's own result and by reading the posted file. The first comparison was the line-by-line modal `cmp.py` plus reading. It was replaced by the cut-shape test (item 4), and the UI output passes that test. Code changed in this session: `f3c2d15` (stock box focus, committed) and the golden test file (item 4, uncommitted).
* Not done in this session: the Windows build check (OD-7), which cannot run on this Mac. The owner then removed it from M1 (D-76, see "Later in the session"). Undo/Redo and the Update model report were done later.

**Created (owner's test records, in `TPC_SandBucket`, not in `testdata/`)**
* `F1-walkthrough.tpc` and `F1-walkthrough.nc`: a copy of the F1 fixture, opened and posted from the first pass.
* `F1-ui.tpc` and `F1-ui.nc`: the UI build described above.

**Later in the session**
* **Undo and Redo on a card (checked in the app).** On OP04, Peck 2 → 3 and OK. Undo set it back to 2, and the card read "No changes." Redo set it to 3, and a second Undo set it to 2. Reopening the card confirmed each step. The owner approved a Save, and `TPC_SandBucket/F1-ui.tpc` was saved with OP04 peck 2 (the state on disk is the UI build above).
* **Undo observation (not fixed).** After Undo returned to the saved state, the title kept its unsaved dot until Save. "Update model..." refused with "Save or discard the unsaved edits before updating the model." until the save.
* **Update model report (checked in the app).** Opened `testdata/f1/f4/f4-b-pocket-wall-moved.step` through the file picker. The file was not saved anywhere. Frame shift 0.000 mm. OP01 Pocket 1 fails: outline vertices 0 and 3 are 2.000 mm from the nearest model edge, which is the moved pocket wall. OP02, OP03 and OP04 pass. The first dialog was cancelled, with no change. A second open and Apply, approved by the owner, changed the in-app model only: the title read "1 invalid operation", OP01 showed a red mark, and the toast read "Model updated". The file on disk was not saved and still holds the valid build.
* **Observation: Apply does not show the project as unsaved.** After Apply, Save appeared greyed and the title showed no unsaved dot. Not checked: whether Close then asks to save. Needs a look before the next Apply test.
* **Contour on the model's bottom edge (probe and regression test).** The ignored probe `probe_contours_on_a_real_project` ran on a copy of `testdata/f1/f1.tpc` in the job's scratch folder. It added a contour on each of the 38 pickable edges of F1's 57, including the four at Z −20 (the model bottom). Each gave a valid operation (no failed checks) and a toolpath. Entry 58's XY check and depth-from-edge fill already fix the bottom-edge case, so no code fix was needed. Added `a_contour_picked_on_the_model_bottom_is_valid_and_has_a_toolpath` in `tpc/src-tauri/src/project_commands.rs`, which asserts those checks on the F1 bottom edges. Not checked: a mouse pick on a bottom edge in the viewport, where the model may hide the edge.
* **Plan file.** `~/.claude/plans/functional-crunching-breeze.md` describes the same work as Entry 58 items 6 to 8. It is stale. Deleted on the owner's OK.
* **Dev app restarted** when the test file changed, so the applied in-app model was discarded. The saved `F1-ui.tpc` was not affected.
* **Checks:** `cargo test --workspace` passes with the new test.
* **Windows removed from M1 (owner direction, 2026-12-17: "Remove Windows from M1.").** The Windows build check (OD-7) is not part of the M1 exit or the M1b exit. It is done after M1, with macOS first. Windows stays a target. Spec v4.65: revision note, Section 12 exit lines, the OD-7 row, Section 13.3 D-76 (new), and the two Windows notes that named the M1 check. Earlier revision notes are kept as history.

**Open items**
* Owner: whether the default tool and feeds on a new card should follow the tool when it changes.
* Owner: whether an applied model change should mark the project unsaved (see the observation above).
* Still open from Entry 58: a pick on a top edge, and whether Hide should hide the selected operation.
* Not committed.

---

## Entry 58 — 2026-12-17

**Summary:** A contour picked on the part's bottom edge now gets a toolpath. The loop check is XY-projected, picking an outline sets Depth bottom to the picked edge's height, and the work zero starts at the stock top. A saved lead-in default also blocked new contours silently, and it is recorded below. The session also wired operation Delete, drew the stock box, reworked edge picking, and made failures visible.

**Decisions (owner, 2026-12-17)**
* **XY-projected loop check, and Depth bottom set from the picked edge (D-74, spec v4.63).** Owner answered "Both" for the check and the depth fill. Check 2 no longer places a vertex at `depthTop` in 3D. The owner then tested a pocket picked 16 mm below the model top: the first depth fill cut to the model's bottom. Owner direction: the cut goes to the picked edge's height, and a depth the user sets stays. Depth top keeps the stock top.
* **Origin at the stock top: architect's call, pending owner confirmation.** The owner was unsure ("stock should be a bounding box for model and used for setting height clearances"). The stock stays the model's box and the heights stay derived from the stock top.
* **Show/Hide toolpath removed from the row menu.** Owner direction. The eye icon stays. The selected operation is always drawn (D-36).
* **Hiding the selected operation is not changed.** D-36 says selection shows its toolpath. Owner has not answered whether Hide should override it.

**Cause of the missing contour toolpath (read from code, not reproduced in the app)**
* `check_loop` measured each vertex as `(x, y, depthTop)` against the model's edges in 3D. A loop vertex is `(x, y, bulge)` and has no Z, so the check placed it at `depthTop`, and a loop picked on the bottom edge failed whenever depth top was not at that edge's height. The operation then had no toolpath. The planner (`plan.rs` `loops_for_op`) uses only the loop's XY.
* The failure was silent after OK. The reason was only in a tooltip and in the card banner.

**Work completed**
1. **Operation Delete.** `delete_operation` Tauri command (`project_commands.rs`, `main.rs`), `deleteOperation` in `session.ts`, and the row menu's Delete in `BrowserItem.vue`. One undo step ("Delete operation"). Rust test added.
2. **Invalid banner on the card** (`OperationPanel.vue`): the failed checks, under the load error. A toast after OK names the first failed check and the count of the others.
3. **Stock box in the viewport** (`src/viewport/scene.ts`, `Viewport.vue`): one translucent amber box per setup (12% faces, outline), no depth writes. The spec already listed it for S1.
4. **Edge picking** (`src/viewport/pick.ts`, `pick.test.ts`, `scene.ts`): each segment is measured at its closest point, visibility is tested there, and every candidate within 10 px is tried nearest first. The old code kept 8 candidates and tested the start vertex. Seven Node tests. `tsconfig.json` excludes `src/**/*.test.ts`. Owner reported drill picking is good.
5. **Dirty indicator** (`TitleBar.vue`, `styles.css`): a 9 px orange circle in place of the " •" character.
6. **XY loop check** (`tpc-geom` `distance_to_edges_xy`; `update.rs` `check_loop` no longer takes `depth_top`). Tests: a loop on the bottom edge is valid at a depth top near the part top, and a vertex off every edge in XY fails.
7. **Depth bottom from the picked edge.** A watcher in `OperationPanel.vue` stages Depth bottom to the lowest Z of the picked loop's edges (`picking.edges`, from the model's edge points) when it holds its built-in value and nothing is staged for it. It toasts the value. Depth top is not changed. The first version staged the model's top and bottom (`get_model_bounds`, `modelBounds` in `session.ts`); that is replaced in the card, but the command and `modelBounds` remain, unused by the card, and `project_commands.rs` keeps a probe test that uses them.
7a. **Saved lead-in default blocked new contours silently.** The owner's `library.db` user defaults held `contour.leadIn = "arc"`. Every new contour took it, and `plan.rs` refuses any lead-in but `none` in M1 ("lead-in is not in M1"). The row stayed green, with no toolpath and only the playback bar's "no toolpath" text, which the owner saw as the missing toolpath. The owner cleared the setting, and the saved value is now `"none"`. Not fixed in code: the card still offers `arc` and `line`, and a saved `arc` will block again.
8. **Origin at the stock top** (`import.rs` `new_project_from_step` and `fill_from_step`; `project_commands.rs` `add_setup_in`). An origin the user set stays. Existing projects are unchanged. Test added with a block at Z 10 to 26.
9. **Spec**: v4.63 revision note, check 2 text, the 4.4 defaults row, and D-74. The depth wording was amended in place in v4.63 (the note, the defaults row and D-74 now say Depth bottom from the picked edge, not the model's box). The change was made the same day, before v4.63 was committed.
10. **Clearance default** (`strategy.rs` `Rule::Clearance`): stock top + the profile's `clearance_z`. With a stock top above 20 mm, clearance fell below retract and the planner refused every operation, with a green row and no path. Tests: a block at Z 10 to 26 plans a contour, a pocket and a drill, and a moved work zero leaves toolpaths in the model frame. A toast now names a planner refusal of the selected valid operation. Reproduced in a test, not in the app. Operations already stored keep their old clearance.

**Checks**
* `cargo test --workspace` passes, including F4 (a) to (d). The golden is unaffected, because F1's stock top is 0.
* `vue-tsc --noEmit` passes after the depth change. The earlier `vite build` and `pick.test.ts` (7 tests) passed before it.
* **Not checked in the app:** the XY check, the depth from the picked edge, the origin default and the toasts. The owner was using the app.

**Created**
* No libraries or tool records. The sandbox file `TPC_SandBucket/open-guard-test.tpc` was edited and saved with the owner's approval (OP03, OP04 and OP05 made valid).

**Open items**
* Owner: confirm the origin default (architect's call), and decide whether Hide should hide the selected operation.
* The default Depth top for a new contour or pocket is the stock top. It is not changed by a pick.
* Owner confirmed: a pocket picked on its floor edge cuts to the floor. Checked by the owner in the app.
* Owner decided to leave the lead-in choice as it is. The card still offers `arc` and `line` in M1, and the planner still refuses them. Not changed.
* Owner decided to leave the leftovers as they are: `get_model_bounds` and `modelBounds` stay, unused by the card. Not changed.
* Owner decided to leave the `#[ignore]` probe test as it is. Not changed.
* Still open: what a pick on a rim (top edge) should do. Its Depth bottom equals the model top, which leaves no cut. Not decided.
* Not committed.

---

## Entry 57 — 2026-12-17

**Summary:** "Restore factory default" is staged on the operation card like other edits. The button stages the removal of a field's user default, OK writes it after the operation's edit, and Cancel drops it. This closes the gap that Entry 56 recorded, and Entry 56's explanation of that gap was wrong: the write never touched the undo stack. The spec is at v4.62.

**Decisions (owner, 2026-12-17)**
* **Restore factory default is staged.** Owner direction, in reply to Entry 56's open item. The write to `userDefaults` is no longer at once. The confirmation bar is dropped for this button, because OK is now the confirmation. This is an architect's call, pending owner confirmation.
* **The save buttons are not staged.** "Make this change the default" and "Make this tab the default" still write at once, as v4.45 says. Not asked for; say if they should be staged too.

**Correction to Entry 56**
* Entry 56 said a strategy reset that saves at once could leave a new operation in place after Cancel, because the undo label would change. That was wrong. The restore writes `userDefaults` in `library.db` through `restore_user_default`. It is not a project edit and never touches the session undo stack, so `discardNewOperation` still found "Insert operation" on top and removed the add. The problem was that the restore happened before OK, not that it affected undo.

**Work completed**
1. **`tpc/src/components/OperationPanel.vue`.**
   * New `stagedRestores` list of field keys. `restoreFactory(f)` toggles a key in the list. It no longer opens the confirmation bar.
   * `stagedCount` counts staged restores, so the footer reads "N staged. Not applied until OK."
   * `ok()` now returns early only when there is no operation edit and no staged restore. It sends the operation edit first, as before. A refusal keeps the card open and removes nothing. Then it calls `restore_user_default` for each staged key, and removes each key from the list once it is written. A failed write keeps the card open, and a second OK retries the rest.
   * The list is cleared when the card's operation changes, so Cancel and Escape drop it.
   * The restore button shows as pending (bold, underlined) while staged, and its tooltip says so. A second click unstages it.
2. **Spec.** v4.62 revision note. The Section 8.4 bullet "Restore factory default" now says it is staged from v4.62. The "Not staged" bullet is replaced by "Staged from v4.62". The D-31 row notes the change.

**Checks**
* `npx vue-tsc --noEmit` reports no errors. `npm run build` passed.
* **Not checked in the app.** Restoring a factory default removes a record from the owner's `library.db`, and the owner's rule is that deleting existing records needs confirmation first. The staging, the OK order, and the Cancel path are checked by reading the code only.

**Commits**
* Committed with this entry on `main` and pushed to `origin`.

**Open items**
* Owner: confirm the staged restore and the dropped confirmation bar (architect's call).
* Owner: say whether the two save buttons should also be staged. They still write at once, as v4.45 says.
* Not checked in the app: the staged restore (see Checks). Needs the owner's OK, since it touches an existing user default.
* Carried from Entry 56: the Windows build check (OD-7), skipped at the owner's instruction; the sandbox file and scratch files; the dev app still running.
* Carried from Entry 55: the Open guard wording; Import STEP refused while dirty (D-68 (b)); the D-73 wording; the Save default; D-72's extra `G0 Z25.000`; the raw cut-direction labels; D-64 refuse or warn; D-70 confirmation; the missing v4.52 revision header.

---

## Entry 56 — 2026-12-17

**Summary:** Cancel on a newly added operation's card now removes the add, and OK keeps it. The stock box rounds kernel noise to 1 µm, so the Setup card shows the model's real extent. The M1b exit checks for Apply with failures, operations in an active setup, and one-step undo of a setup's operations passed in the app on a sandbox copy. The Windows build check (OD-7) was skipped at the owner's instruction. The spec is unchanged at v4.61.

**Decisions**
* **Cancel on a new operation (owner request, 2026-12-17; architect's design, not yet in the spec).** A card opened from the ribbon Add is marked as new. Cancel or Escape on that card removes the add through Undo. OK keeps it. Cancel on an existing operation is unchanged.
* **Stock box rounding (architect's call, not yet in the spec).** `stock_from_bounds` rounds each bound to 1 µm before the extent check. F1's raw bounds (−30.0000001 … 1e-7) now show as −30 … 0 on the Setup card, and no −0.0 is left.

**Work completed**
1. **`tpc/src/browser.ts`.** New `newOperationId` state. `openEditor(id, isNew)` sets it, and `closeEditor()` clears it.
2. **`tpc/src/components/Ribbon.vue`.** The ribbon add opens the card as new.
3. **`tpc/src/components/OperationPanel.vue`.** `cancel()` calls `discardNewOperation` when the card's operation is the new one.
4. **`tpc/src/session.ts`.** New `discardNewOperation(id)`. It undoes only when the top of the undo stack is "Insert operation" and the operation exists.
5. **`tpc/crates/tpc-core/src/import.rs`.** Bounds rounding, and the test `kernel_noise_is_rounded_away_and_no_negative_zero_is_left`.

**Checks**
* **tpc-core.** 185 tests pass, 0 failed, including the new one. The full workspace `cargo test --workspace --no-fail-fast` passed earlier in the session (tpc-app 31, tpc-core 185, f4 5, f5 2, tpc-geom 39, tpc-post 3, golden_f1 2). Clippy shows no warnings for tpc-core.
* **Front end.** `npx vue-tsc --noEmit` shows no errors. `npm run build` passed.
* **In the app, on `TPC_SandBucket/open-guard-test.tpc`** (after a dev-app restart):
  * Apply with failures (M1b exit): passed. Update model with `testdata/f1/f4/f4-c-shifted.step` (3.000 mm frame shift). All 4 operations failed with the expected reasons. Apply gave "Model updated" and the header "4 invalid operations", and rewrote the file with modelCheck valid:false. Post was refused with "not posted, the model check failed". Undo restored all operations as valid and dirty. Undo does not save.
  * Operations added to the active setup: passed. Setup 2 was active, and the ribbon Contour added OP05 under it.
  * A setup's operations as one undo step: passed. Deleting Top (OP01–OP04) gave "Deleted Top. Undo restores it." One Undo restored Top with all four valid, and OP05 stayed.
  * Cancel on a new operation: Contour from the ribbon, then Escape. OP05 was removed, Setup 2 was empty, and Undo was greyed. Contour from the ribbon, then OK with no changes: OP05 was kept.
* **Not checked in the app.** A staged edit followed by Cancel. Checked by reading the code only: staged values are held on the card until OK, so Cancel does not touch the undo stack.
* **Skipped.** The Windows build check (OD-7), at the owner's instruction.

**Known gap**
* The strategy reset (`OperationPanel.vue`, near the reset write) saves at once, not with OK. If a reset is confirmed and Cancel is then pressed, the top of the undo stack is no longer "Insert operation", so Cancel leaves the new operation in place. Not fixed. The owner should decide whether the reset is staged like other edits.

**Commits**
* Committed with this entry on `main` and pushed to `origin`.

**Open items**
* Owner: confirm the Cancel-on-new-operation design and the stock box rounding. Both are architect's calls. CLAUDE.md asks for a spec revision note when a decision changes, and none is written yet. Say if you want one.
* Owner: decide on the strategy reset (see Known gap).
* Not checked: a staged edit followed by Cancel, in the app.
* Skipped: the Windows build check (OD-7).
* Carried from Entry 55: the Open guard wording; Import STEP refused while dirty (D-68 (b)); the D-73 wording; the Save default; D-72's extra `G0 Z25.000` between OP03 and OP04; the raw cut-direction labels; D-64 refuse or warn; D-70 confirmation; the missing v4.52 revision header.
* Sandbox: `TPC_SandBucket/open-guard-test.tpc` on disk holds the Apply state (4 operations, Setup 2, modelCheck valid:false). The app has the same project open, dirty, and unsaved. Nothing was saved after the Apply. Keep or delete.
* Scratch files outside the repo: `/tmp/import.rs.bak`, `/tmp/session-broken.ts`, `/tmp/tpc-*.png`, `/tmp/tauri-dev4.log`, `/tmp/tauri-dev5.log`. Say if you want them removed.
* The dev app (`npm run tauri dev`), started this session, is still running.

---

## Entry 55 — 2026-12-17

**Summary:** Open… and Ctrl/Cmd+O now ask the same Save / Don't Save / Cancel question as Close before the file dialog opens, when the project has unsaved edits. The owner set this direction, and it overrides the earlier D-73 wording. The spec is at v4.61. The change is uncommitted, and the Save path was tested on a scratch copy in `TPC_SandBucket`, not on testdata.

**Decisions (owner, 2026-12-17)**
* **Open guard.** Open… and Ctrl/Cmd+O must not open a second project on top of one with unsaved edits. This extends D-73 and supersedes the spec's earlier wording, which covered only Close. Save greyed with a reason when there is no model (D-68), as with Close.
* **Import STEP is unchanged.** It is still refused while the project has unsaved edits (D-68 (b)). It does not prompt. This is the architect's reading and is pending owner confirmation.

**Work completed**
1. **`tpc/src/session.ts`.** `openProject()` shows the prompt first when `session.summary?.dirty` is true. Otherwise it opens the picker at once. New `pickProjectFile()` holds the tauri `open` call (filter "ToolpathCraft project", tpc). `closePrompt.next` is `"close"` or `"open"`. `saveAndContinue()` saves and continues only if the save succeeded. `discardAndContinue()` picks the file first, so Cancel in the picker keeps the edits. `cancelPrompt()` closes the prompt. `pickAndRun` is unchanged and still serves Import STEP.
2. **`tpc/src/components/CloseDialog.vue`.** The title reads "before opening another project?" when the next action is Open. Otherwise it reads "before closing". Buttons are unchanged.
3. **`TitleBar.vue` and `App.vue`.** No change this round. Open… calls `openProject`, and Ctrl/Cmd+O calls it too.
4. **Spec.** v4.61 revision note. The D-73 row points to v4.61. Import STEP's behaviour is recorded as unchanged.

**Checks in the app** (after a dev-app restart, to clear stale HMR modules)
* Empty project, Setup 1 added (dirty). Open… shows the prompt with Save greyed (no model). Cancel closes it, keeps Setup 1, and opens no picker.
* Same project. Open…, then Don't Save, then the picker. Cancel in the picker. Setup 1 is still there, the project is not discarded, and nothing is lost.
* Same project. Open…, then Don't Save, then f1.tpc, then Open. F1 loads clean. f1.tpc was opened only, not saved.
* Clean project. Ctrl/Cmd+O opens the picker directly, with no prompt.
* Save path, on a scratch copy. F1 was saved as `/Users/timber/Developer/TPC_SandBucket/open-guard-test.tpc`. Setup 2 was added, which made the project dirty. Open…, then Save. The file was rewritten at 14:41:21, and its `project.json` contains "Setup 2". The picker then opened, and I cancelled it. The project stayed open, clean.
* Not tested: a Save that fails (for example, a read-only file), and Save As chosen from the prompt.

**Incident: a Save As went to the wrong path, and nothing was written**
* While trying to Save As to `/private/tmp`, the leading "/" opened Finder's "Go to" box, and the name field got a garbled path. I cancelled the sheet. `git status` shows no change to `testdata/f1/f1.tpc`, and no scratch file was written.
* On the second attempt, the same "/" behaviour happened. The folder was set by typing into the Go to box, and the file name was typed separately. This was a driver quirk, not an app fault.

**Checks run**
* Not re-run: `cargo test` and clippy. This change touches only the Vue/TS front end and the spec. `npm run build` passed earlier in the session, after the code change.

**Commits**
* None. The change is uncommitted in `tpc/src/session.ts`, `tpc/src/components/CloseDialog.vue`, and `Project Specification.md`. Entry 54 is committed as `7b1cb76`, and it is not pushed.

**Open items**
* Owner: confirm the Open guard wording, and that Import STEP stays refused rather than prompting (D-68 (b)). This is the same question as in v4.61.
* Owner: confirm the D-73 wording, the Save default and Enter, and the greyed Save with no model. Carried from Entry 54.
* Carried from Entry 54: D-72's extra `G0 Z25.000` between OP03 and OP04, the raw cut-direction labels, D-64 refuse or warn, D-70 confirmation, the missing v4.52 revision header, and the float noise in the Setup stock box.
* Not checked: a Save that fails, and Save As chosen from the prompt.
* Created in `TPC_SandBucket`, on the owner's invitation to play there: `open-guard-test.tpc` (F1 with Setup 2). Keep or delete.
* Scratch files outside the repo: `/private/tmp/close-dialog-test.tpc`, `/private/tmp/f1-ui-climb.nc`, `/private/tmp/session-broken.ts`. Say if you want them removed.
* The dev app (`tpc-app`) and vite, started in this session, are still running.

---

## Entry 54 — 2026-12-17

**Summary:** The owner's cut-direction, retract, and close decisions are in the planner, the post, and the UI, with the spec at v4.60. The v4.53–v4.57 in-app checks ran on scratch projects, and almost all of them pass. During the checks, an Update model Apply on the open F1 project overwrote `tpc/testdata/f1/f1.tpc` with an invalid model. It was restored from HEAD, and the workspace tests pass again. The work and this entry are one commit on `main`, not pushed.

**Decisions (owner, 2026-12-17)**
* **D-71, cut direction.** Climb is the default. Under M3, pocket outer walls and crescents are clockwise, islands are counter-clockwise, and contours are counter-clockwise. Conventional reverses every loop. The card's Passes tab has a `cutDirection` dropdown (climb or conventional) for contour and pocket. The start vertex is the largest x, then the lowest y, as a tie-breaker only. F1's OP01 stays on climb.
* **D-72, retract after each canned cycle.** The program writes a `G0 Z` to clearance after every G81 or G83, although G98 already returns Z. The rapid after a cycle is therefore always explicit.
* **D-73, close with unsaved edits.** A dialog replaces the two-click discard: Save, Don't Save, or Cancel. D-69 had kept the second click as an architect's call.

**Work completed**
1. **Cut direction.** `tpc-geom/src/offset.rs` (`Material`, `pocket_levels_sided`, `orient_for_cut`). `tpc-core/src/strategy.rs` (`CutDirection`, the `cutDirection` parameter; unknown values are refused). `tpc-core/src/plan.rs` (orientation applied to each loop). `OperationPanel.vue` (label).
2. **Retract.** `tpc-post/src/lib.rs`: `CycleOff` forgets Z, so the next rapid writes its own Z. New test `a_rapid_after_a_cycle_writes_its_z_retract`. The F1 golden gains a `G0 Z25.000` after OP03, and keeps the one before M9.
3. **F1 golden.** `F1-golden.nc` and `F1.md` were rewritten from the F1.md rules, not from the planner's output. OP01 pocket is climb. OP02 contour is counter-clockwise from (23, -10). The strict golden test passes, 97 of 97 segments.
4. **Close dialog.** `session.ts` (`requestClose`, `saveAndClose`, `discardAndClose`, `cancelClose`). New `CloseDialog.vue`. `TitleBar.vue` (the two-click arm is removed). `App.vue` mounts the dialog. Save uses the Save path, and the project closes only once the save is written. A project with no model has Save greyed, with the reason.
5. **Spec.** v4.58 to v4.60 revision notes. D-71, D-72, and D-73 added. D-69 updated.

**Checks**
* **Cut direction in the app.** The Passes tab shows the cut-direction dropdown with climb and conventional. A Post from the UI with the new emitter has the same motion as the golden, 97 of 97 segments. It was saved to `/private/tmp`.
* **Close dialog in the app.** A dirty empty project shows the dialog with Save greyed. Cancel keeps the project open. Don't Save closes it. A project with a model was saved to `/private/tmp/close-dialog-test.tpc` and then closed.
* **M1b v4.53–v4.57, in-app, on scratch projects. Nothing was saved to `testdata`.**
  * v4.53. Setup adds a folder, and it becomes the active setup. The Edit card has name, WCS, origin, stock box, and machine. WCS is unique: OK refused G54 for a second setup, with "G54 is already used by setup 'S1'".
  * v4.54. Delete from the folder menu runs at once, with the toast "Deleted Setup 2. Undo restores it." Undo restores it. The window stops at 1270 × 900 when shrunk. Its previous size was restored afterwards.
  * v4.55. An empty project shows "No setups yet. Use Setup on the ribbon." Save As is refused with "Import a STEP file before saving: the project has no model yet." Post and Update model are greyed in the empty project. Import STEP into a project with two setups kept both, added no S1, and filled both empty stock boxes. The last setup can be deleted.
  * v4.56. Delete runs at once, with no dialog, and is undoable.
  * v4.57. A new setup, added with no setups left and a model loaded, takes the model's bounding box.
  * D-70. A drill plunge line continues past the top face onto the solid's front face. That fits depth test off. It is one screenshot, so it is a visual check, not a measured one.
  * Not checked: operations added while a setup is active go to that setup. A setup's operations coming back as one undo step. No test setup had operations.
* **Tests.** `cargo test --workspace --no-fail-fast` after the restore: tpc-app 31, tpc-core 184, f4 5, f5 2, tpc-geom 39, tpc-post 3, golden_f1 2. All pass. `cargo clippy --workspace --all-targets` shows no warnings. `npm run build` exits 0.

**Incident: `tpc/testdata/f1/f1.tpc` was overwritten**
* **Cause.** An Update model Apply on the open F1 project, against `m0_block_ap214.step`, saved the container (D-56). The file was saved at 13:52 with a different embedded STEP, and all four operations marked invalid. Earlier notes in this session said the file was unchanged. That was wrong.
* **Recovery.** The working-tree version from before 13:52 was not kept, and I had no copy. The file was restored from HEAD on the owner's instruction. The workspace tests failed against the overwritten file (tpc-core 22, tpc-app 6, f4 4, f5 2, golden_f1 2) and pass against HEAD.
* **Lesson.** Apply writes the open project. Test Apply on a scratch copy only.

**Observations**
* The Setup card shows float noise in the stock box, for example −30.0000001, and a max Z of 1e-7. The stock is slightly larger than the model. It is harmless, but visible. Rounding the bounding box would remove it.

**Commits**
* One commit on `main`, not pushed.

**Open items**
* D-73's wording, the Save default and Enter, and the greyed Save with no model are architect's calls pending owner confirmation.
* D-72's extra `G0 Z25.000` between OP03 and OP04 is flagged for owner confirmation.
* The cut-direction dropdown shows the raw values "climb" and "conventional". The owner earlier described "Climb / Conventional". Decide on the labels.
* Carried from Entry 53: the D-64 decision (refuse or warn on the spindle limit), D-70 owner confirmation (now implemented), and the spec's missing v4.52 revision header.
* Not checked in the app: operations added to the active setup, and a setup's operations coming back as one undo step.
* Scratch files outside the repo: `/private/tmp/close-dialog-test.tpc` and `/private/tmp/f1-ui-climb.nc`. Say if you want them removed.
* The dev app (`tpc-app`) and vite, started in this session, are still running.
* No library records were created in this session. The earlier records, T3 "6mm flat endmill (F1 test)" and T4 "3.3mm drill (F1 test)", are kept.

---

## Entry 53 — 2026-12-17

**Summary:** The owner closed the licence questions from Entry 52. CLAUDE.md now allows `CC0-1.0` and carries an exception for Tauri's window runtime (`tao` and `dpi`). The OCCT licence was checked against the build, and the copyright line keeps `robitn`. With these decisions, every crate linked into the desktop build is now covered by the rules.

**Decisions (owner, 2026-12-17)**
* `CC0-1.0` is on the allow-list in CLAUDE.md. This covers `tiny-keccak`, which comes in through `const-random` and `ahash`.
* Exception for Tauri's window runtime. `tao` (Apache-2.0 only) and `dpi` (Apache-2.0 AND MIT) may be linked into the main binary. The exception covers only these two crates. It rests on the project publishing source only, and it must be reviewed before any binary is distributed.
* The copyright holder stays `robitn`, in `LICENSE` and in `tauri.conf.json`.

**Checks**
* OCCT (through `cadrum` 0.9.3). `cadrum` is MIT. The OCCT 8.0.2 build in `tpc/target` ships `LICENSE_LGPL_21.txt` and `OCCT_LGPL_EXCEPTION.txt` (Open CASCADE exception, version 1.0), which matches the allowed entry in CLAUDE.md. `cadrum`'s README says that distributors must let users rebuild and relink OCCT. Publishing source only meets that, because users build the app themselves.
* `smartstring` 1.0.1 is MPL-2.0 or later, and MPL-2.0 is on the list. No change needed.
* `sync_wrapper` 1.0.3 is Apache-2.0 only, but it comes in only for Android and iOS, through `reqwest`. It is not in any desktop build, so no rule applies to it.
* The audit in Entry 52 covers macOS, Windows, and Linux desktop builds. It checks normally linked crates from `tpc-app`.

**Commits**
* One commit on `main` holds `CLAUDE.md` and this entry. It was pushed to `origin/main`.

**Open items**
* Carried from Entry 51: the D-64 and D-70 decisions, the spec's missing v4.52 revision header, and the machine profile without spindle or feed limits.
* Carried from Entry 50: whether `Scrapbook/*.rs` in the remote's older history needs removing.
* Not run: the Windows build check (OD-7).
* `cargo-about` is still installed in `~/.cargo/bin`. It is not in the repository. Say if you want it removed.
* Commit `f3c56c0`'s subject says "first push". It is pushed history, so it was left as it is. Entry 52 has the correction.

---

## Entry 52 — 2026-12-17

**Summary:** The project now has an MIT license, a README note that it is published as source only, and license fields in the manifests (`da9e876`). This push sends `06b4a39` (Entry 51's work), `da9e876`, and this entry to GitHub. The previous push was at Entry 50. Two Apache-licensed crates (`tao` and `dpi`) and one CC0 crate (`tiny-keccak`) are linked into every desktop build and sit outside the allow-list in CLAUDE.md. The owner has not yet decided on them.

**Work completed**
1. **License.** `LICENSE` at the repo root is MIT, copyright 2026 robitn. The name is taken from the git user name, and the owner has not confirmed it.
2. **Manifests.** The workspace `Cargo.toml` sets `license = "MIT"`, and the four crates inherit it. `package.json` has `"license": "MIT"`. `tauri.conf.json` has `bundle.license`, `bundle.copyright`, and `bundle.licenseFile` (`../../LICENSE`). `bundle.active` is still false, so the bundle path has not been exercised.
3. **README.** A License section gives the MIT terms in plain language. A "Building from source" section says the project is published as source only, with no prebuilt downloads or installers. Checked on 2026-12-17: the repository has no tags and no GitHub releases.
4. **Third-party notices: built, then removed.** `cargo-about` 0.9.3 (a dev tool, installed in `~/.cargo/bin`, not a project dependency) and a small npm script generated a notices file: 169 Rust crates and 34 npm packages, with their license texts. On the owner's instruction, the file, `tpc/about.toml`, `tpc/about.hbs`, and `tpc/scripts/` were deleted before the commit. No file in the repository refers to them.

**Licence audit (desktop targets: macOS, Windows, Linux)**
* Checked from `tpc-app` using normal (linked) edges, with each target's tree from `cargo tree`.
* Most crates are MIT, MIT/Apache-2.0 (MIT elected), BSD, ISC, Zlib, or Unicode-3.0. The npm production packages are all MIT, BSD-2/3, ISC, or Apache-2.0 OR MIT.
* Outside the allow-list, and linked into every desktop build:
  * `tao` 0.38.0, Apache-2.0 only. Tauri's window runtime, pulled in by `tauri-runtime-wry`.
  * `dpi` 0.1.2, Apache-2.0 AND MIT. Pulled in through `tao` and `muda`.
  * `tiny-keccak` 2.0.2, CC0-1.0. Pulled in through `const-random` and `ahash`. CC0 is not on the allow-list.
  * `smartstring` 1.0.1, MPL-2.0+ (through `rhai`). MPL-2.0 is on the list; the "or later" wording is probably fine.
* `sync_wrapper` 1.0.3 is Apache-2.0 only, but it comes in only through `reqwest` for Android and iOS. It is not in any desktop build.
* Not checked: the OpenCASCADE (OCCT) library that `cadrum` builds. CLAUDE.md treats it as LGPL-2.1 with an exception. `cargo metadata` lists `cadrum` 0.9.3 as MIT, but its licence was not verified in the bundled OCCT source.

**Decisions**
* Owner, 2026-12-17: source-only publication. The notices file was removed as unneeded.
* Pending owner decision: `tao` and `dpi`. Either amend the CLAUDE.md Apache-2.0 rule for Tauri's runtime, or change the stack.
* Pending owner decision: `tiny-keccak` (CC0-1.0). Either add CC0 to the allow-list, or change the feature path that pulls it in.

**Checks run**
* `cargo metadata --locked`: passes, and the lockfiles are unchanged.
* `cargo check -p tpc-app`: passes, after the Tauri build script was forced to re-read the edited `tauri.conf.json`.
* `npm run build`: exit 0, after the notices files were removed.
* `cargo test --workspace` was not re-run for the licence commit, since it changes only metadata. Entry 51's 260 passing tests are on the same code as `06b4a39`.

**Commits**
* `06b4a39`: M1b steps 5 to 7 (Entry 51).
* `da9e876`: the MIT license, the README notes, and the manifest licence fields.
* This entry is committed on top of them, and all three are pushed to `origin/main`.
* Both code commits are authored with the GitHub no-reply address, `2889336+robitn@users.noreply.github.com`.

**Open items**
* Owner: decide on `tao` and `dpi` (the rule or the stack), and on `tiny-keccak` (the allow-list or the feature path).
* Owner: check the OCCT licence (through `cadrum`) against the LGPL-2.1 terms in CLAUDE.md.
* Owner: confirm the copyright holder name, `robitn`, on the LICENSE and in `tauri.conf.json`.
* Carried from Entry 51: the D-64 and D-70 decisions, the spec's missing v4.52 revision header, and the machine profile without spindle or feed limits.
* Carried from Entry 50: whether `Scrapbook/*.rs` in the remote's older history needs removing. Pushing did not change this.
* Not run: the Windows build check (OD-7).
* `cargo-about` is still installed in `~/.cargo/bin`. It is not in the repository.

---

## Entry 51 — 2026-12-16

**Summary:** The M1b UI went from steps 1 to 4 (Entry 49) to the playback bar, the tool and machine managers, the card's presets and picking, Post and Update model from the UI, machine choice, and multiple setups. The spec moved from v4.36 to v4.57. The work and this entry are one commit on `main`, not pushed. No entry was written on 2026-12-16, so this one is a catch-up, written on 2026-12-17 from the spec's revision notes, the working tree, and a fresh run of the checks.

**Work completed**
1. **Picking (8.4, D-63, v4.37).** A click on a visible model edge picks its closed loop as the outline or an island. A click on a circle toggles a drill point. Picks are drawn over the part and staged until OK. Loops are built in `tpc-geom/src/edges.rs`, and the UI is in `picking.ts`.
2. **Operation card (8.4, v4.37 to v4.51).**
   * Contour, Pocket, and Drill on the ribbon add an operation. The card has a tool picker, and each field has reset, Set as default, and Restore factory.
   * The card position and the browser view are saved in `ui-state.json`.
   * The field and tab save buttons confirm first, with an inline bar. A native `window.confirm` did not hold the write back in the WebView.
   * Preset choice (D-62) is the first row of Tool & Speeds. A chosen preset is stored as `presetId`, and a typed speed resets to the preset's value.
   * Spindle limit (D-64): an explicit speed above the machine's `max_spindle_rpm` is refused by OK and by Post. The value shows in red.
3. **Playback and toolpaths (M1b step 5, 8.2, v4.38).** `PlaybackBar.vue`, `playback.ts`, `toolpaths.ts`, and `toolpath.rs`. The selected operation's path is drawn bright and the other visible paths are dimmed. The Toolpath toggle hides them. The bar has play and pause, block stepping, start and end, a scrubber, a speed multiplier, and a DRO. Paths are derived from the project and not stored. Times are estimates.
4. **Managers (M1b step 6, 8.6, v4.39 to v4.44).**
   * The tool library and machine profile dialogs open from the Ribbon's Manage section. The tool library also opens from the browser's link.
   * The checks run in `tpc-core`. Save writes atomically, and a failed check writes nothing.
   * A new tool starts with a Default preset. Presets belong to their tool (D-62).
   * App data moved to SQLite, `library.db` (D-22 amended, v4.42).
   * JSON import and export are not built. The first-start migration was removed, so `tool-library.json`, `profiles/*.json`, and `userDefaults.json` stay on disk, unused.
   * Manager footers are Cancel, Accept, and OK.
5. **UI state in Pinia (v4.47).** `pinia.ts`, `browser.ts`, and `managers.ts`. `session.ts` is not a store.
6. **Post and Update model from the UI (v4.48, v4.49).** Post is enabled and calls `post_project`. The file is written through a temporary file and a rename. Update model sits in the title bar and opens a report. Nothing changes until Apply. Files: `UpdateModelDialog.vue`, `updateModel.ts`.
7. **Machine choice (D-65, OD-21 closed, v4.52).** `MachineChooserDialog.vue`. Setup > Machine opens the chooser. OK copies the library profile into the project as one undo step, "Set machine".
8. **Multiple setups and an empty project (D-66, D-67, D-68, D-70, v4.53 to v4.57).**
   * The ribbon Setup command adds a setup folder, and the new folder becomes the active setup. The Setup card (`SetupDialog.vue`) edits the name, the WCS slot (G54 to G59, unique), the origin, the stock box, and the machine. The planner selects each setup's WCS.
   * The F1 golden program gains `G54`. Its motion is unchanged.
   * With no file open, the project is empty. Import STEP fills it. Save and Save As are refused until a model is imported.
   * Any setup can be deleted, including the last, as one undo step ("Delete setup").
   * A new setup takes the model's bounding box when no setups remain. Without this its operations had zero depths and no toolpath.
   * The minimum window size is 1270 × 900 (`tauri.conf.json`).
9. **Confirmations only for what Undo cannot reverse (D-69, v4.56).** Delete runs at once. Confirmations remain for closing with unsaved edits, the managers' Delete, and the card's default-value save. `DeleteSetupDialog.vue` was removed.
10. **Toolpath lines drawn over the part (D-70, v4.57).** The depth test is off, so a cut below the top face shows through the opaque part. Architect's call.

**Decisions**
* Owner (2026-12-16): D-62 amended. Presets belong to their tool. A reset after the Default preset goes to the built-in values, so the Default preset is stored as `presetId: ""`.
* Owner (2026-12-16): D-65 (the machine profile is copied into the project), D-66 (multiple setups), D-67 (any setup can be deleted), D-68 (the project can be empty), and D-69 (confirm only what Undo cannot reverse).
* Architect's calls, not yet confirmed by the owner: D-63 (picking), D-64 (the spindle limit refuses; the owner had asked for a warning), D-66 (a) to (f), D-70 (the depth test), D-62 (a tool change and an unknown preset id), the Default preset's name and values, and the title-bar placement of Update model. The full list is in the spec's revision notes.

**Checks run** (2026-12-17, on the uncommitted tree)
* `cargo test --workspace`: every test binary passes, 260 tests in total, 0 failed. The last count in the spec was 241 (v4.52).
* `cargo clippy --workspace --all-targets`: no warnings or errors.
* `npm run build` (`vue-tsc --noEmit`, then `vite build`): exit 0.
* Licences (CLAUDE.md): `rusqlite` 0.44 and `libsqlite3-sys` 0.41 are MIT. `sqlite-wasm-rs` 0.7.0 and `rsqlite-vfs` 0.2.0 are MIT (pulled in by `libsqlite3-sys` for other targets). `vcpkg` 0.2.15, `hashlink` 0.12.3, `fallible-iterator`, and `fallible-streaming-iterator` are MIT/Apache-2.0, with MIT elected. `pinia` 4.1.1 is MIT.
* In the running app, the spec records checks for the card's save buttons (v4.46), the Pinia move (v4.47), Post (v4.48), Update model (v4.49), presets (v4.50), the spindle limit (v4.51), and machine choice (v4.52). The managers (v4.39) were checked in part. No in-app check is recorded for picking (v4.37), playback (v4.38), the setup work (v4.53 to v4.55), or the depth change (v4.57). None was run for this entry.

**Commits**
* One commit on `main` holds the M1b work and this entry (39 modified and 17 new files). It is not pushed. The commit before it is `9eb3312` (Entry 50's record).
* `package.json` and `package-lock.json` add `pinia`. `tpc-core/Cargo.toml` and `Cargo.lock` add `rusqlite`. `tpc/testdata/f1/F1-golden.nc` gains the `G54` line.

**Limits**
* Times on the playback bar are estimates, not a machine simulation. A first move from an undefined X and Y is not drawn (v4.38).
* `centroid-cnc12` has no spindle or feed limit (both null), so nothing is capped until the Machine manager sets one. Only the spindle speed is capped; the feed limit is not enforced.

**Open items**
* Owner: confirm or change the architect's calls above. Two need a decision: D-64 (refuse or warn, v4.51) and D-70 (the depth test).
* Owner (carried from Entry 50): whether `Scrapbook/*.rs` in the remote's older history needs removing.
* Not built: the G-code line sync (8.2); Apply with failing operations is not checked; the Windows build check (OD-7); the stock outline (S2); the native File and Edit menus (D-33); the S3 stock structure (OD-20).
* Spec: the revision header for v4.52 is missing. Its notes sit under the v4.53 block. Not fixed in this entry.

---

## Entry 50 — 2026-12-15

**Summary:** The owner settled the open items from Entry 49. The `m1b-operation-card` branch was merged into `main` (fast-forward, local only, not pushed). The zip entry timestamps were fixed (uncommitted), and two untracked files were deleted on the owner's instruction.

**Work completed**
1. **Zip timestamps.** `container.rs` entries were dated 1980-01-01 because the zip crate only uses the current time when its `time` feature is on. The `time` feature is now enabled in `tpc-core/Cargo.toml`, and each entry is written with `DateTime::default_for_write()`. A new test, `entries_are_dated_when_saved_not_1980`, checks the year. The `time` crate is MIT OR Apache-2.0, and MIT is elected. `Cargo.lock` changed as a result.
2. **Deleted (owner-confirmed).** `tpc/testdata/Z-Axis Test.tpc` and `tpc/src/F1Check.vue` were untracked and are now removed.
3. **Merge.** `m1b-operation-card` (`9a045a5`) was fast-forwarded into `main` (from `39e2739`). `main` is 52 commits ahead of `origin/main`. Nothing has been pushed.

**Decisions (owner, this session)**
* The cutting placeholders are confirmed: 200 m/min and 0.05 mm per tooth for a mill, 30 m/min for a drill, and Feed Z at one third of Feed XY.
* The machine profile caps are read as caps.
* The stock outline is left out of the viewport until S2.
* Zip timestamps are fixed. The stray test file and `F1Check.vue` are deleted.
* Dialog design for later: use `Scrapbook/Screenshot 2026-12-15 at 7.03.31 PM.png` as the inspiration when building dialogs (M1b steps 6 and later). It is recorded in the owner's memory, not in the spec.

**Checks run**
* `cargo test --workspace` passes. `tpc-core` has 135 tests, including the new zip test.
* `cargo clippy --workspace --all-targets` reports zero warnings.
* The zip change was not checked in the running app.

**Commits**
* The zip fix (`tpc/Cargo.lock`, `tpc/crates/tpc-core/Cargo.toml`, `tpc/crates/tpc-core/src/container.rs`) and this entry are committed on `main` as `e60bc25`.
* The first push was rejected by GitHub with "push declined due to email privacy restrictions". The 53 unpushed commits were authored with the owner's private email, and the account blocks command-line pushes that expose it. The owner chose to rewrite them to the GitHub no-reply address (`2889336+robitn@users.noreply.github.com`). The rewrite changed every hash, and the tree of each commit is the same as before.
* `main` was then pushed: `5d6f4ec..e60bc25`. The push includes the M1b branch (`9a045a5`, now a different hash on `main`) and `5736c5f`, which untracks `Scrapbook/`. That commit removes the three tracked `Scrapbook/*.rs` files from the remote tip. Their content remains in the remote's older history.
* Commit hashes cited in earlier entries for the 53 rewritten commits are now stale. The old hashes are still in `git reflog` on the owner's Mac. The commit messages are unchanged.

**Open items**
* Owner: decide whether the `Scrapbook/*.rs` content in the remote's older history needs removing. Rewriting published history is a separate, destructive step and has not been done.
* M1b step 5: the playback bar and toolpath drawing on selection and visibility. Next when the owner gives the go-ahead.
* M1b step 6: the tool library and machine profile managers, with the material presets panel (D-62). Build the dialogs from the screenshot named above.
* M1b step 7: undo and redo and the Update model report in the UI, and the Windows build check (OD-7).
* Carried from Entries 48 and 49: the card gaps listed in Entry 49 (add-operation actions, tool picker, card position persistence, stored preset id, and Feed Z link). The native File and Edit menus (D-33) are not built.

---

## Entry 49 — 2026-12-15

**Summary:** M1b (the UI port) advanced through steps 1 to 4. The shell, viewport and browser tree were built in the earlier part of the session, and the operation card (step 4) was built and tested in the running app. The owner set the rules for the card: every field has a built-in value, speed and feed are linked, the machine profile sets some values, and material presets in the tool library override them for one operation. The spec moved to v4.36. Nothing is committed.

**Work completed**
1. **Shell and title bar (M1b step 1).** `App.vue`, `TitleBar.vue`, `Ribbon.vue`, and `styles.css` port the mockup. Open, Import STEP, Save, Save As, Close (two clicks when dirty), Undo, and Redo are in the title bar. Ctrl/Cmd+O, S, Shift+S, Z, and Y are bound. The ribbon is one row of sections (D-60).
2. **Viewport (step 2).** `viewport/scene.ts`, `Viewport.vue`, `ViewCube.vue`, and `ViewportBar.vue` show the real model mesh from `get_model_mesh`. The stock box and toolpaths are not drawn yet.
3. **Browser tree (step 3).** `BrowserTree.vue` and `BrowserItem.vue` are rooted at the Setup (spec 8.2). Rows are selectable, the view switches between sequence and by tool, and each row has a visibility toggle. Edit, Rename, Duplicate, Move, and Delete are greyed with reasons, except Edit (step 4).
4. **Operation card (step 4, spec 8.4, D-43).** `OperationPanel.vue` floats over the window. It is generated from the strategy declarations, with one tab per group in spec order. Edits are staged. OK commits them as one undo step, and Cancel discards them. Escape cancels. While the card is open the tree is locked and Undo and Redo are refused. Ctrl/Cmd+Z and Y are passed through while the card is open, so text undo can work in its boxes (not tested in the app).
5. **Backend for the card.** `EditParameters` in `tpc-core/command.rs` is a batch edit with one undo label, "Edit OP01". Every change is checked before anything is written, so a refused change writes nothing. The refusal names the field. A `null` value resets a field to its resolved value. Tauri commands `operation_fields` and `edit_parameters` are registered.
6. **Built-in values for every field (D-61).** Every declared field now has a built-in value. Spindle speed comes from a 200 m/min surface speed over the tool diameter, rounded to a whole rpm. Feed XY is 0.05 mm per tooth × flutes × spindle speed, rounded to a whole mm/min. Feed Z is one third of Feed XY. Depths and Z bottom use the stock bottom. Clearance uses the profile's `clearance_z` when set, else stock top + 25 mm. A drill uses 30 m/min. Coolant is flood, and the cycle is G81.
7. **Linked speed and feed.** The card shows Surface speed and Chip load as derived rows beside Spindle and Feed XY. A change to the spindle or surface speed keeps the chip load, so the feed follows. A change to the feed or chip load keeps the spindle speed. Feed Z is not linked. The linked values are staged together and committed as one step.
8. **Machine profile.** `MachineProfile` gained `max_spindle_rpm` and `max_feed_mm_min`. They cap the built-in spindle speed and feed. `clearance_z` sets the clearance default. The `Tool` struct gained `flutes`, which defaults to 2.
9. **Reset.** A reset button shows only when a field's value differs from its built-in value. The "default" and "edited" tags were removed. Both the backend and the card drop the tag.
10. **Spec.** v4.33 to v4.36. Revision notes cover the ribbon (D-60), the browser tree root (v4.34), built-in values and linked speed and feed (D-61, v4.35), and material presets (D-62, v4.36). Section 4.4 gives the layer order: a material preset overrides the built-in data, the user defaults, and the project defaults, for one operation.

**Decisions**
* D-60 (ribbon in one row, Entry 31): recorded in the spec in v4.33.
* D-61 (owner, this session): every field opens with a built-in value, and the speed and feed are linked. The profile caps are read as caps, not overrides, for speed and feed. The profile's clearance does override the built-in clearance. The cutting data is a placeholder for aluminium and needs the owner's confirmation.
* D-62 (owner, this session): material presets in the tool library override the built-in cutting data, the user defaults, and the project defaults, for one operation. The library panel is M1b step 6 and is not built.

**Bugs found and fixed**
* A built-in default computed as `0.4 × 6` came out as `2.4000000000000004`, so a stored `2.4` showed as edited. Built-in numbers are now rounded to 1e-6.

**Tests**
* `tpc-core`: 134 unit tests. New tests cover the batch edit (one undo step, exact undo, refusal naming the field, empty and undeclared batches), reset to built-in, the field view, the built-in value of every field, the linked values, and the profile clearance, cap, and fallback.
* `tpc-app`: 19 unit tests. One covers the field view and the batch edit, including the cutter in the response.
* `tpc-geom`: 31. `tpc-post`: 2. F1 golden: 2. F4: 5. F5: 2.
* `cargo test --workspace` passes. `cargo clippy --workspace --all-targets` has zero warnings. `npm run build` passes, with `vue-tsc`.

**In the running app (F1 fixture, read-only)**
* OP01 opens with its tabs in spec order. A stepover of −1 is refused, the message names `stepover`, and the card stays open.
* OK on a valid change adds one undo step, labelled "Edit OP01". Reset works.
* While the card is open, the tree is locked and Undo is disabled. Cancel closes the card and unlocks the tree.
* Surface speed 200 gives 10610 rpm and 1061 mm/min. Chip load 0.1 gives 2122 mm/min. A typed spindle of 8000 gives 1600 mm/min. Reset returns 10610 and 2122.
* The fixture was not saved. Its values are hand-set, so the card shows reset buttons on them.

**Checks not done**
* Save As, Save with a path, Ctrl/Cmd+S, and Ctrl/Cmd+Shift+S were not tested in the app. Only the build covers them.
* The profile caps were tested by unit test only, not in the app.
* Escape, double-clicking a row, and Ctrl+Z with the card open were not tested in the app.
* The bottom half of the card was covered by the devtools panel during the screenshots.
* The Windows build check (OD-7) has not been run.

**Process note**
* AppleScript clicks reached the app only when it was frontmost, and sometimes not even then. Clicks on the devtools panel returned errors. Keyboard shortcuts and the devtools console worked reliably, so the console was used for most of the in-app checks.
* A Rust rebuild restarted the dev app and dropped the open project, so the project was reopened by hand.
* Earlier in the session, a background automation step wrote `tpc/testdata/Z-Axis Test.tpc` and may have typed into another app. It is still untracked and awaits the owner's decision. Nothing was deleted.
* `tpc/testdata/f1/f1.tpc` was rewritten by a Save, and the git copy was restored. It matches HEAD.

**Commits**
* None. Everything in this entry is uncommitted: the spec (v4.33 to v4.36), `History.md`, the Rust crates and Tauri host, and the `tpc/src` changes.

**Limits**
* The built-in cutting data is a placeholder. Material presets (D-62) will replace it through the library.
* Feed Z is not linked to the speed, and the card does not yet have Fusion's ramp, lead-in, lead-out, transition, or plunge feeds.
* The chosen preset is not stored on the operation, so a reset cannot yet return to a preset's value.
* The card position is in memory only. Spec 8.5 wants it in `ui-state.json`.
* The tool picker and the Set as default and Restore factory actions are not in the card.
* The Add operation actions (Contour, Pocket, Drill) are still greyed.
* The stock outline is not drawn.

**Open items**
* Owner: confirm the cutting placeholders (200 m/min and 0.05 mm per tooth for a mill; 30 m/min for a drill) and the profile caps read as caps.
* Owner: the zip timestamp fix (the entries are dated 1980-01-01 because `container.rs` uses the default options). Yes or no.
* Owner: keep or delete `tpc/testdata/Z-Axis Test.tpc`. It is not deleted until the owner confirms.
* Owner: the stock outline in the viewport. Omit until S2, or draw a box from the part's bounds.
* Owner: whether to commit this session's work. Nothing has been committed.
* M1b step 5: the playback bar and toolpath drawing on selection and visibility.
* M1b step 6: the tool library manager, with the material presets panel (D-62), and the machine manager.
* M1b step 7: undo and redo and the Update model report in the UI, and the Windows build check (OD-7).
* Carried from Entry 48: no UI calls `post_project` or `update_model` yet. The native File and Edit menus (D-33) are not built.

---

## Entry 48 — 2026-12-15

**Summary:** Post now checks every operation against the embedded model before it plans the G-code, so a stale stored result cannot let an invalid program through. The owner confirmed D-58 (the planner refuses the whole program while any operation is invalid) and D-59 (Post re-runs the checks first). Spec v4.32 records both as confirmed. M1b has not started.

**Work completed**
1. **Post gate (spec 4.6, D-59).** `Session::plan_for_post` re-runs the 4.6 checks for every operation against the embedded STEP. Stored results that are out of date are replaced in one undoable step, "Check model" (`RefreshModelChecks`). If any operation fails, nothing is planned and every failed check is listed. Otherwise the program is planned.
2. **Shared stored form.** `OpCheck::stored()` is the one conversion from a check result to the `modelCheck` stored in an operation. Every command that stores a check uses it.
3. **Post command.** `post_project` (Tauri) returns the G-code and the session summary. Its output matches planning and emitting F1 directly. A refusal leaves any refreshed checks in place, so the summary shows them.
4. **Earlier work in this entry's scope:** the planner refusal (D-58), the parameter and insert checks, and the finite-coordinate checks were committed in Entry 47.

**Decisions**
* D-58 confirmed: the planner refuses the whole program while any operation is invalid. This is the whole-project refusal raised in Entry 47, and the owner has chosen it over a partial program.
* D-59 confirmed: Post re-runs the checks for every operation before planning, and stores out-of-date results in one undoable step.

**Tests**
* Stale file (F1 stored results, F4 (d) model): refused, with OP03's failed check named, and the fresh result stored.
* Valid project: posts, and adds no undo step.
* Undo restores the stale result.
* Post output equals planning and emitting F1 directly. The motion check against the golden file stays in `tpc-post`.
* With the refresh disabled, both stale-file tests fail, so they test the gate.

**Checks**
* `cargo test --workspace`: tpc-core 125 unit, 5 F4 and 2 F5 integration; tpc-app 17; tpc-geom 31; tpc-post 2; F1 golden 2. All pass.
* `cargo clippy --workspace --all-targets`: zero warnings.

**Process note**
* The commit attempts for this work were blocked twice by the auto-mode classifier. The first commit went through after the owner's explicit request. The History write and commit were blocked again. The owner then added `Bash(git add *)` and `Bash(git commit *)` to the global settings (`~/.claude/settings.json`), and the entry was retried with plain `git add` and `git commit` commands.

**Commits**
* `b7f8aae`: the post gate, the shared stored form, the post command, and the tests.
* `f45d461`: spec v4.32, D-58 and D-59 confirmed.

**Limits, not checked**
* Post makes the session dirty when a stored result is out of date, because the refresh is an edit. The user has to save it.
* No UI calls `post_project` yet. That is part of M1b.
* A setup with a non-identity WCS refuses the checks, and so refuses post. M1 may not produce such a project. Not confirmed.

**Open items**
* Owner: the mockup backup, and whether to rewrite history.
* Code-review nits not yet done: the `Source.sha256` and `Operation.model_check` doc comments; the `F1Fixture` doc paragraph in `tpc-geom/src/lib.rs`; `README.md` still lists `Scrapbook/` as repository content.
* Back burner, owner's decision: `container.rs` reads each zip entry without a size limit, and `open_project` reads the whole file. A crafted `.tpc` sent from outside could exhaust memory on open. It needs no unzip step: a `.tpc` is a zip, and the app opens it directly. The owner rates this low, because the app is single-user and the file has to be opened on purpose. The limits are still to be chosen, and the STEP reads in import, preview and update have no limit either.
* M1b (the UI port) has not started. It needs your go-ahead. It includes the UI calls to `post_project`, `update_model` and `close_project`.
* Carried from Entry 42: no frontend calls to the Tauri commands, no viewport re-picking, no native file dialogs, no undo entry for Save As, and the import's user-folder profile lookup is not tested.

---

## Entry 47 — 2026-12-15

**Summary:** Fixed the two important findings from the `/code-review high` run: the planner planned operations that the model had invalidated, and parameter edits and inserts were not checked against the model. Also corrected the NaN handling that Entry 45 described wrongly, and allowed MIT-0 as a dependency licence. Spec v4.30 records the planner and edit rules as D-58, which is pending owner confirmation. M1b has not started.

**Corrections to Entry 45**
* Entry 45 said NaN distances were "rejected explicitly" and that the `is_nan()` guards were defensive. The guards never fired: `distance_to_edges` folds with `f64::min`, which drops NaN, so a NaN coordinate produced `inf` and the message read "inf mm". The `update.rs` test passed only because it checked a message prefix. Fixed in this entry: a non-finite loop vertex or drill coordinate is now reported as "is not a finite number", and the dead guards are removed.
* The `tool.rs` and `offset.rs` NaN guards are real. Those values are compared directly, and their tests in Entry 45 are valid.

**Work completed**
1. **Planner (spec 4.6, D-58).** `plan()` refuses the whole program while any operation's stored `modelCheck` is invalid, and names the operations. It does not skip them, so a program cannot be missing a step without an error. `ModelCheck::is_invalid` is the one rule for "invalid", and the session summary uses it.
2. **Parameter edits and inserts (spec 4.5, D-58).** `SetParameter` and `InsertOperation` now run the 4.6 checks, through the helper that `SetGeometry` uses (`stored_check_for`). A failed check is stored and the edit is kept, as with D-57. `SetParameter`'s undo also restores the stored check.
3. **Finite coordinates.** See the correction above.
4. **CLAUDE.md.** `MIT-0` is in the allowed dependency licences, as the owner accepted. `constant_time_eq` 0.6.2, pulled in by `zip` 9.9.0, is `CC0-1.0 OR MIT-0 OR Apache-2.0` (checked in the local registry copy, not on crates.io), and it is elected under MIT-0. It is not Apache-2.0-only.

**Decisions**
* D-58 holds the architect's choices (refuse the program while any operation is invalid; re-check parameter edits and inserts). The owner has not confirmed them.

**Checks**
* `cargo test --workspace`: tpc-core 122 unit, 5 F4 and 2 F5 integration; tpc-app 15; tpc-geom 31; tpc-post 2; F1 golden 2. All pass.
* `cargo clippy --workspace --all-targets`: zero warnings.
* Red first: the five planner and command tests and the two NaN message tests failed before the change.

**Limits, not checked**
* Parameter edits now require a readable STEP and an identity WCS. A project with another WCS would refuse a parameter edit. No test covers it, and I have not confirmed whether M1 can produce such a project.
* Re-running the checks on each parameter edit reads the embedded STEP every time. Not measured.

**Commits**
* `66e4a2f`: planner refusal, parameter and insert checks, finite-coordinate checks, and their tests.
* `8d7a412`: spec v4.30 and D-58.
* `d58db32`: CLAUDE.md, MIT-0.

**Open items**
* Owner: confirm or change D-58, and confirm D-56 and D-57 are as recorded in Entry 46.
* Code-review nits not yet done: the `Source.sha256` and `Operation.model_check` doc comments; the `F1Fixture` doc paragraph in `tpc-geom/src/lib.rs`; `README.md` still lists `Scrapbook/` as repository content.
* Code-review item not yet done: `container.rs` reads each zip entry without a size limit, and `open_project` reads the whole file. A crafted `.tpc` could exhaust memory on open. The reviewer rated it a nit. I would rate it higher, since a user opens these files.
* Owner: the mockup backup, and whether to rewrite history.
* M1b (the UI port) has not started. It needs your go-ahead.
* Carried from Entry 42: no frontend calls to the Tauri commands, no viewport re-picking, no native file dialogs, no undo entry for Save As, and the import's user-folder profile lookup is not tested.

---

## Entry 46 — 2026-12-15

**Summary:** The owner confirmed D-56 (the Update model rules) and D-57 (a geometry edit re-runs the 4.6 checks). The spec is v4.29. No code changed. M1b has not started.

**Decisions**
* D-56 confirmed: Update model is refused while a project with a file has unsaved edits, the apply is tied to the previewed file by SHA-256, and closing with unsaved edits needs an explicit discard.
* D-57 confirmed: a geometry edit re-runs the 4.6 checks for that operation against the embedded model and stores the result. It replaces the clearing rule that D-54 set.

**Work completed**
* `Project Specification.md` v4.29: the D-56 and D-57 rows now record the owner's confirmation, and a revision note says so. The v4.27 and v4.28 notes keep their "pending" wording, which was true when written.
* Entry 45 lists D-56 and D-57 as open. This entry closes them. Entry 45 was not edited.

**Commits**
* `6d97009`: spec v4.29.

**Open items**
* Owner: the mockup backup, and whether to rewrite history.
* M1b (the UI port) has not started. It needs your go-ahead.
* Carried from Entry 42: no frontend calls to the Tauri commands, no viewport re-picking, no native file dialogs, no undo entry for Save As, and the import's user-folder profile lookup is not tested.

---

## Entry 45 — 2026-12-15

**Summary:** Fixed the four review findings left open in Entry 44. A geometry edit is now checked against the embedded model, an operation whose stored check says invalid is shown invalid, NaN distances are rejected explicitly, and the NaN guards in `tool.rs` and `offset.rs` have tests. Spec v4.28 records the geometry-edit rule as D-57, which changes the clearing rule D-54 set. The owner has not yet confirmed D-57. M1b has not started.

**Work completed**
1. `SetGeometry` runs the spec 4.6 checks for the edited operation against the embedded model, in the same command. `modelCheck` holds the failed checks, or is cleared when all pass. Undo restores geometry and check. New `check_operation_model` in `update.rs`, shared with the model-update path.
   * Two old tests asserted the clearing and were rewritten. New tests cover a point or outline that misses the model.
   * A setup with a non-identity WCS now refuses a geometry edit, because the checks take model-frame coordinates only.
   * The edit re-reads the embedded STEP each time. This may be slow on a large model. Not measured.
2. `update.rs`: distance checks use `d.is_nan() || d > TOLERANCE_MM`. This was not a live bug: a NaN vertex already failed, and removing the guard still passes the new test. The guard is defensive.
3. `summarize` shows an operation as invalid when its stored `modelCheck` has `valid: false`, even with an empty `failedChecks`.
4. New tests for the rewritten NaN guards: `tool.rs` (NaN, zero and negative diameter) and `pocket_levels` (NaN, zero and negative stepover). Removing either guard makes its test fail.
* `Project Specification.md` v4.28: the 4.5 `modelCheck` rule, a revision note, and D-57.

**Decisions**
* D-57 is the architect's choice. A geometry edit re-runs the checks instead of clearing `modelCheck`. It replaces the clearing rule in D-54. The owner said to fix the finding but has not confirmed the new rule.

**Corrections**
* A test I wrote assumed the 40 × 20 box outline is off the F1 model. It is not: F1's contour is a 40 × 30 shape with vertices at X ±20. The test now uses vertices that are on no model edge.

**Checks**
* `cargo test --workspace`: tpc-core 116 unit, 5 F4 and 2 F5 integration; tpc-app 15; tpc-geom 31; tpc-post 2; F1 golden 2. All pass.
* `cargo clippy --workspace --all-targets`: zero warnings.
* The new SetGeometry and summary tests failed before the change. The `tool.rs`, `offset.rs` and NaN-vertex tests passed on first run, so they are regression tests. The `tool.rs` and `offset.rs` guards were mutation-checked. The `update.rs` guard was not caught, as noted above.

**Commits**
* `71d7821`: the four fixes, their tests, and spec v4.28.

**Open items**
* Owner: confirm or change D-56 and D-57.
* Owner: the mockup backup, and whether to rewrite history.
* M1b (the UI port) has not started. It needs your go-ahead. The UI must pass the preview's `sha256` to `update_model`, use `close_project`, and handle a refused geometry edit.
* Carried from Entry 42: no frontend calls to the Tauri commands, no viewport re-picking, no native file dialogs, no undo entry for Save As, and the import's user-folder profile lookup is not tested.

---

## Entry 44 — 2026-12-15

**Summary:** Reviewed the day's code on request and fixed the first three findings: Update model no longer saves the user's other unsaved edits, an unsaved project can now be closed with an explicit discard, and the Update model apply is tied to the previewed file by a SHA-256. Spec v4.27 records the rules as D-56. The owner has not yet confirmed D-56. M1b has not started.

**Review findings** (from reading `session.rs`, `update.rs`, `command.rs`, `project_commands.rs`; the tests were not re-run for the review, and `tpc-geom`, `import.rs`, `container.rs` and the frontend were not read)
* Fixed: items 1 to 3 below.
* Not fixed, awaiting the owner:
  * `SetGeometry` clears `modelCheck` without re-checking, so an edited operation shows valid although it was not checked. This follows spec 4.5 and D-54.
  * `d > TOLERANCE_MM` in `update.rs` lets a NaN distance pass. JSON cannot carry NaN, so it is not reachable from files.
  * `summarize` derives `valid` from an empty `failedChecks` and ignores `modelCheck.valid`.
  * The NaN checks rewritten in `tool.rs` and `offset.rs` have no direct test.
* Repository: the mockup in `Scrapbook/ui-mockup/` has one copy and no backup is confirmed. Untracking did not remove the old `Scrapbook/` files from earlier commits. Whether the repository has a remote is not known.

**Work completed**
1. `Session::apply_model_update` is refused when the project has a file and unsaved edits. The apply saves the container, which would also write those edits. A project with no file yet is not refused.
2. New `close_project(discard)` command and `close_in`. Unsaved edits are refused unless `discard` is true. A clean project, or none open, closes without error. A fresh import is dirty, so this is the way to drop it.
3. `preview_update` returns `sha256` of the bytes it checked. `update_model` takes `expected_sha256` and refuses a file that changed since the preview. Before this, the two commands read the path separately.
* Tests: one session test and four project-command tests. The session test failed by behaviour first. The project-command tests failed to compile first. The SHA comparison was not mutation-checked.
* `Project Specification.md` v4.27: rules in Section 4.6, a revision note, and D-56.

**Decisions**
* D-56 holds the architect's choices (refuse while dirty, SHA-tied apply, explicit discard). The owner has not confirmed them.

**Checks**
* `cargo test --workspace`: tpc-core 112 unit, 5 F4 and 2 F5 integration; tpc-app 14; tpc-geom 30; tpc-post 2; F1 golden 2. All pass.
* `cargo clippy --workspace --all-targets`: zero warnings.
* `cargo fmt --check` flags `main.rs` near line 101. That code predates this work and was not changed.

**Commits**
* `eb69a51`: the three fixes, their tests, and spec v4.27.

**Open items**
* Owner: confirm or change D-56.
* Owner: the four unfixed review findings above, the mockup backup, and whether to rewrite history.
* M1b (the UI port) has not started. The UI must pass the preview's `sha256` to `update_model` and use `close_project`.
* Carried from Entry 42: no frontend calls to the Tauri commands, no viewport re-picking, no native file dialogs, no undo entry for Save As, and the import's user-folder profile lookup is not tested.

---

## Entry 43 — 2026-12-15

**Summary:** Took `Scrapbook/` out of the repository and recorded that in the spec as v4.26. The folder is git-ignored and no longer tracked, and its 2,139 files stay on disk on the owner's Mac. The UI mockup in `Scrapbook/ui-mockup/` is still the source for the M1b port. M1b has not started.

**Work completed**
* `181c165`: `.gitignore` ignores `Scrapbook/`. Files already tracked stay tracked.
* `5736c5f`: removed the 89 tracked `Scrapbook/` files from the index. The files stay in the working folder. Earlier commits still contain them. History was not rewritten.
* `4c7658c`: `Project Specification.md` v4.26.
  * Revision note: `Scrapbook/` is local, not in the repository.
  * Each `Scrapbook/` reference now says "local, not in the repository": D-52, the MPM and TLM drafts, the main window layout, Section 8, OD-11, and Section 15.2.
  * The M1b archive item (after M1b exit) notes that the mockup is local.
  * 11.5 (AP242 sample): the Motor Mount file is a Fusion export, not a SolidCraft export. The repo copy is `tpc/testdata/z_axis_motor_ap242.step`.
* `CLAUDE.md` is unchanged. Line 13 still says `Scrapbook/` holds reference samples. It does not say the folder is local-only.

**Decisions**
* The owner's direction: `Scrapbook/` is used only for development on the Mac. The mockup files are worth keeping, and the rest will be useless once development is done.

**Checks**
* `git ls-files Scrapbook`: 0 files tracked.
* `find Scrapbook -type f`: 2,139 files on disk.
* `git status`: clean after the spec commit.

**Corrections to Entry 42**
* Entry 42 said 15 `Scrapbook/` files were deleted in the working tree and that nothing in `.gitignore` had changed for them. Both statements were true when written. Commits `181c165` and `5736c5f` have since resolved them.

**Open items**
* Owner decision: whether a backup of the mockup is kept outside the repository. It is not decided.
* Owner decision: whether `CLAUDE.md` line 13 should say `Scrapbook/` is local-only. Not changed.
* Owner decision: whether to rewrite history to remove the old `Scrapbook/` files from earlier commits. Not done, and not recommended without an explicit go-ahead.
* M1b (the UI port) has not started. It needs your go-ahead.
* Carried from Entry 42: no frontend calls to the Tauri commands, no viewport re-picking, no native file dialogs, no undo entry for Save As, and the import's user-folder profile lookup is not tested.

---

## Entry 42 — 2026-12-15

**Summary:** Closed the M1a engine work. The owner's F5 fixture (the Fusion export of F1, as AP214 and AP242) is in `testdata/` and passes, the owner confirmed the import defaults, the picked-geometry rules and the no-real-projects assumption, and the ten workspace clippy lints are fixed without a behaviour change. The M1a gate is met on the engine side. M1b (the UI port) has not started.

**Work completed**
* `testdata/F_testblock-AP214.step` and `testdata/F_testblock-AP242.step`: the owner's Fusion export of F1. Both read with the F1 volume (40758.8327 mm³), the F1 bounds (60 × 40 × 20 mm), and the same 14 circular edges as the F1 model.
* `tpc-core/tests/f5_owner_export.rs` (new): both exports read as F1, and every F1 operation passes the model-update checks against them. Two tests. The expected values come from the F1 closed form, so this checks the files against the spec, not against an earlier read.
* Clippy: the ten lints in the workspace are fixed.
  * Negated float comparisons (four, in `plan.rs`, `tool.rs`, `offset.rs`): written as explicit `is_nan()` checks. NaN is still rejected. A plain `<=` would have let NaN through.
  * `map_or` (four, in `strategy.rs`, `plan.rs`, `tpc-post`): `is_some_and` and `is_none_or`.
  * Index loops (two, in `plan.rs` and `tpc-post`): iterator loops that keep the NaN skip.
  * `plan.rs`: a new test, `depth_levels_refuses_nan_and_non_increasing_depths`.
* `Project Specification.md`: v4.25. F5 points to the owner's files. Section 5.1 records the import defaults. Section 4.5 records the picked-geometry rules and the confirmation that there are no real projects in the old form. D-55 records the confirmations.

**Decisions**
* The owner confirmed the import defaults (setup `S1` "Top", identity WCS at `G54`, stock box equal to the model's bounding box with no allowance), the picked-geometry rules (drills take points; milling takes loops of at least three vertices), and that no real projects exist in the old `project.tpc.json` form.
* The clippy fixes keep the NaN rejection that the negated comparisons provided. Two of the rewritten checks, in `tool.rs` and `offset.rs`, have no direct test. They follow the same pattern as the tested `depth_levels` change.

**Correction**
* In an earlier message I said two of the ten clippy lints were negated comparisons. The breakdown is four negated comparisons, four `map_or` simplifications, and two index loops. Entries 40 and 41 are correct: they give ten in total and no breakdown.

**Checks**
* `cargo test --workspace`: tpc-core 111 unit and 5 F4 integration and 2 F5 integration, tpc-app 10, tpc-geom 30, tpc-post 2, F1 golden 2. All pass.
* `cargo clippy --workspace --all-targets`: zero warnings.

**Commits**
* `452c093`: the clippy fixes and the NaN test.
* `c8fb7f9`: the F5 fixtures, the F5 test and spec v4.25.

**M1a gate (spec 12)**
* F1 golden test: passes.
* F4 fixtures (a) to (d): pass.
* F5 fixtures: pass.
* Command stack: passes its tests.

**Open items**
* M1b (the UI port) has not started. It needs your go-ahead.
* Not built: a frontend that calls the Tauri commands, viewport re-picking, and native file dialogs.
* Not built: an undo entry for Save As, which is not a command.
* Not tested: the import's user-folder profile lookup. It runs only inside the app.
* Scrapbook: 15 tracked files are deleted in the working tree (`Scrapbook/*.svg` and `*.svg.png`), and some untracked files are present (the dialog notes and two STEP files). These are kept out of the repository, as the owner asked, and nothing in `.gitignore` has changed for them.
* Nothing else from this work is uncommitted. The only pending changes are the Scrapbook entries above.

## Entry 41 — 2026-12-15

**Summary:** Added the geometry-edit command, so re-picking an operation's outline, islands or drill points clears that operation's `modelCheck` in the same undoable step (spec 4.5). Wired it through Tauri as `set_geometry`. The viewport re-picking itself is M1b work, and no frontend calls the commands yet.

**Work completed**
* `tpc-core/src/command.rs`: `SetGeometry` replaces an operation's geometry and clears its `modelCheck`. Undo restores both. A drill cycle (`drill.cycle`) takes points only, and at least one. A milling strategy (`contour`, `pocket.contour_parallel`) takes an outline loop, with optional island loops, and each loop needs at least three vertices. The command does not check the model; Update model does that. Six tests.
* `tpc-app/src/project_commands.rs`: `set_geometry_in` and the `set_geometry` command, which is one undo step. One test.
* `tpc-app/src/main.rs`: registers `set_geometry`.
* `tpc-core/src/command.rs`: unused imports for the tests moved into the test module, so the build has no warnings in this file.

**Decisions**
* The geometry rules are my choice. The spec says a geometry is "picked loops or points" (Section 4.4) and gives no minimum vertex count or kind check. I chose a drill takes points, a milling strategy takes loops, and three vertices is the smallest loop.
* The command does not check the new geometry against the model, so a re-pick is accepted as the user's current picks. The model check runs only at Update model, as spec 4.6 defines it.

**Checks**
* `cargo test --workspace`: tpc-core 110 unit and 5 F4 integration, tpc-app 10, tpc-geom 30, tpc-post 2, F1 golden 2. All pass.
* Clippy: no warnings in the files changed in this entry. The ten lints in the workspace predate this work, in `plan.rs`, `strategy.rs`, `tool.rs`, `offset.rs` and `tpc-post/src/lib.rs`.
* Process: the tests were written first and failed to compile before the implementation, both in the core and in the Tauri crate.

**Commits**
* `53e59ab`: the geometry-edit command.

**Open items**
* Not built: a frontend that calls the commands, and re-picking in the viewport (M1b).
* Not built: native file dialogs.
* Not built: an undo entry for Save As, which is not a command.
* Not tested: the import's user-folder profile lookup. It runs only inside the app.
* Not decided: the import's setup, stock box and WCS defaults. The spec is silent. Owner to confirm, and the spec may need a rule.
* Not decided: the geometry kind rules above. Owner to confirm, or the spec may need a rule.
* F5, the owner's own F1 export, is still needed for the M1a gate (spec 11.1).
* Ten clippy lints predate this work. Not fixed, pending a decision.
* Uncommitted and not this work: the deletions of `Scrapbook/*.svg` and `*.svg.png`, and the untracked Scrapbook dialog notes and STEP files.
* Assumed, not checked: the owner has no real projects in the old `project.tpc.json` form (spec 4.5).

## Entry 40 — 2026-12-15

**Summary:** Added the Update model preview (spec 4.6), so the report for a new STEP can be shown before anything is applied. The preview runs the same checks as Apply, and it leaves the session unchanged. Also checked the IDE's Problems tab: its stale diagnostics came from an earlier file state, and the frontend dependencies were not installed.

**Work completed**
* `tpc-core/src/session.rs`: `Session::preview_model_update(new_step)` returns the 4.6 report for a new STEP, with the session unchanged. Four tests. The preview and the recorded failures agree after an apply, which one test checks.
* `tpc-core/src/update.rs`: `read_solids` moved here from `command.rs`, so the session and Apply share it.
* `tpc-app/src/project_commands.rs`: `preview_update` returns the frame shift and each operation's validity, failed checks and flags. It is refused when no project is open. Two tests.
* `tpc-app/src/main.rs`: registers `preview_update`.

**Problems tab**
* The Problems tab showed 17 entries. Seven were `rustc` errors in `project_commands.rs`, at lines 41 to 63, saying `open_in` and related functions were not found. Those lines match the file before the functions were added. The current file compiles with no errors, so the IDE was showing an earlier state. Reloading the window or restarting rust-analyzer clears them.
* The other ten are probably the clippy lints listed below, if clippy is enabled in the IDE. I have not confirmed this.
* `tpc/node_modules` was missing. I installed the locked dependencies with `npm ci`. The directory is git-ignored, and no tracked file changed. `vue-tsc --noEmit` then passes with no errors.
* Compiler warnings: none.

**Decisions**
* The preview is a separate method, not a flag on Apply, so the UI can show the report and then apply the same STEP. Apply still runs the checks itself, so a stale preview cannot be applied.

**Checks**
* `cargo test --workspace`: tpc-core 104 unit and 5 F4 integration, tpc-app 9, tpc-geom 30, tpc-post 2, F1 golden 2. All pass.
* Clippy: no warnings in the files changed in this entry. The ten lints in the workspace predate this work, in `plan.rs`, `strategy.rs`, `tool.rs`, `offset.rs` and `tpc-post/src/lib.rs`.
* Process: the preview tests were written first and failed to compile before the implementation, both in the core and in the Tauri crate.

**Commits**
* `bd4929d`: the Update model preview.

**Open items**
* Not built: clearing `modelCheck` when an operation's geometry is re-picked. This needs a geometry-edit command, which does not exist yet (spec 4.5).
* Not built: a frontend that calls the commands, including the preview.
* Not built: native file dialogs.
* Not built: an undo entry for Save As, which is not a command.
* Not tested: the import's user-folder profile lookup. It runs only inside the app.
* Not decided: the import's setup, stock box and WCS defaults. The spec is silent. Owner to confirm, and the spec may need a rule.
* F5, the owner's own F1 export, is still needed for the M1a gate (spec 11.1).
* Ten clippy lints predate this work. Not fixed, pending a decision.
* Uncommitted and not this work: the deletions of `Scrapbook/*.svg` and `*.svg.png`, and the untracked Scrapbook dialog notes and STEP files.
* Assumed, not checked: the owner has no real projects in the old `project.tpc.json` form (spec 4.5).

## Entry 39 — 2026-12-15

**Summary:** Wired the project session into the Tauri app, so the frontend can open, edit, save, undo and update a project through commands. Started a project from a STEP file, and made the import's profile come from the user folder. No frontend calls the commands yet, and the Update model preview is not built.

**Work completed**
* `tpc-app/src/project_commands.rs` (new): the open session sits in Tauri's managed state. Commands: `session_state`, `open_project`, `import_step`, `save_project`, `save_project_as`, `set_parameter`, `undo`, `redo`, `update_model`. Each returns a summary with the path, the dirty flag, the undo and redo labels, warnings, and each operation's validity and failed checks. The logic is in plain functions over `Option<Session>`, so seven tests run without a window.
* `tpc-app/src/main.rs`: registers the state and the commands. `tpc-app/Cargo.toml`: `serde` and `serde_json` (both MIT OR Apache-2.0, MIT elected, already in the tree).
* `tpc-core/src/import.rs` (new, earlier in this session): `new_project_from_step` makes an unsaved project with one setup, `S1` "Top", at the identity WCS, and the stock box equal to the model's bounding box. `stock_from_bounds` refuses a model with no extent on any axis. Six tests.
* `tpc-core/src/command.rs`: `Command` now requires `Send`, because the session is shared across threads.
* The unsaved-edits refusal for open and import is in `project_commands.rs` (see Decisions).

**Decisions**
* Opening or importing a project is refused while the current one has unsaved edits. The spec does not say this. I chose it so that the user's work is not dropped silently. The frontend can add a discard option later.
* `import_step` reads the default machine profile from the user folder (`centroid-cnc12`). The spec does not say where the import takes its profile. The user folder is the only source of profiles in D-22.
* The commands take file paths from the frontend. Native file dialogs are the frontend's job.
* The import's setup, stock box and WCS are my defaults, as recorded in Entry 38. The spec does not define them.

**Checks**
* `cargo test --workspace`: tpc-core 100 unit and 5 F4 integration, tpc-app 7, tpc-geom 30, tpc-post 2, F1 golden 2. All pass.
* Clippy: no warnings in the changed files.
* Process: the Tauri tests were written first and failed to compile before the implementation. The first build then failed on three kinds of error in the wiring: a missing `Send` bound on `Command`, a lifetime on the lock helper, and type inference on the lock guard. All three were fixed. None was in the tested logic.

**Commits**
* `ccfc9fc`: the Tauri commands over the project session.
* `cfcde42`: the STEP import (earlier in this session).

**Open items**
* Not built: a frontend that calls the commands.
* Not built: native file dialogs.
* Not built: the Update model preview, which spec 4.6 says is shown before Apply. The commands apply the update directly.
* Not built: clearing `modelCheck` when an operation's geometry is re-picked. No geometry-edit command exists yet.
* Not built: an undo entry for Save As, which is not a command.
* Not tested: the import's user-folder profile lookup. It runs only inside the app.
* Not decided: the import's setup, stock and WCS defaults. The spec is silent. Owner to confirm, and the spec may need a rule.
* F5, the owner's own F1 export, is still needed for the M1a gate (spec 11.1).
* Uncommitted and not this work: the deletions of `Scrapbook/*.svg` and `*.svg.png`, and the untracked Scrapbook dialog notes and STEP files.
* Assumed, not checked: the owner has no real projects in the old `project.tpc.json` form (spec 4.5).

## Entry 38 — 2026-12-15

**Summary:** Built the M1a engine pieces after the model update checks: the Update model apply as one undo step, a project session with Open, Save and Save As, and starting a project from a STEP file. Added the Fusion AP242 Motor Mount fixture, and recorded the invalid-operation state in the spec (v4.24, D-54). Nothing in the Tauri app is wired to these yet.

**Work completed**
* `tpc-core/src/command.rs`: the command stack now edits a `Document` (the project plus its embedded STEP bytes), so undo covers the model as well as the operations. The six existing commands moved across unchanged, and their 12 tests pass.
* `tpc-core/src/command.rs`: `ApplyModelUpdate` runs the 4.6 checks against the document's current model and the stored coordinates. On apply it replaces `model/part.step`, sets `source.sha256`, and sets or clears each operation's `modelCheck`. It refuses an unreadable STEP with nothing changed. Undo restores the step, the source and every `modelCheck`. Seven tests.
* `tpc-core/src/project.rs`: `Operation.model_check` (`ModelCheck`, spec 4.5) round-trips through the container. The failed-check messages are stored, not the flags. `save_project` refuses a project whose `schemaVersion` is newer than this build, and refuses to overwrite an existing container whose `project.json` is newer. Before this, Save As could overwrite a newer file.
* `tpc-core/src/session.rs` (new): `Session` holds the document, its file path, the undo stack and a dirty flag. `open` starts clean and refuses a newer schema. `new_unsaved` is for a project with no file yet. `save` refuses without a file. `save_as` moves the path only on success. `apply_model_update` applies the update and saves when there is a file. Eleven tests.
* `tpc-core/src/import.rs` (new): `new_project_from_step` makes an unsaved project from STEP bytes, with `source.sha256` set. It has one setup, `S1` "Top", at the identity WCS, and the stock box equal to the model's bounding box. `stock_from_bounds` refuses a model with no extent on any axis. Six tests.
* `tpc-core/src/container.rs`: `sha256_hex` moved here from `command.rs`, so the import and Update model share it.
* `tpc-geom`: the Fusion AP242 Motor Mount, copied from `Scrapbook/` to `testdata/z_axis_motor_ap242.step`. The test checks the AP242 header, one body, declared mm, volume 137780.94 mm³ to 0.01, size 92 × 24 × 92 mm, and tessellation. The expected values come from an earlier read with the same reader, so this is a regression check, not an independent one.
* `Project Specification.md`: v4.24. Section 4.5 adds the optional `modelCheck` key, and section 4.6 points to it. D-54 records the decision. It was written as the architect's recommendation, which the owner accepted.
* `.gitignore`: `TTD.md` replaces `WishList.md` in the ignore list. `WishList.md` is no longer ignored.
* `README.md`: added to the repository.

**Decisions**
* The STEP import's setup, stock and WCS are my defaults. The spec does not define them. The stock box has no allowance, and the setup is named "Top" with `G54`.
* Apply does not write a file by itself. The session saves when the project has a path, and reports "update applied but not saved" if the write fails. The update stays applied and the project stays dirty.
* The newer-version guard is in `save_project`, so every save path gets it, not only Save As.

**Checks**
* `cargo test --workspace`: tpc-core 100 unit and 5 F4 integration, tpc-geom 30, tpc-post 2, F1 golden 2. All pass.
* Clippy: no warnings in the files changed in this entry.
* Process: the Apply and import tests were written first and failed to compile before the implementation. The `update.rs` and `session.rs` tests were written in the same step as their code. Two session tests failed on the missing newer-version guard, which was then added. The rest passed on the first run. `update.rs` was checked by a mutation (loop tolerance loosened to 0.5 mm, which two tests caught).

**Commits**
* `05919bd`: the Motor AP242 fixture and its test.
* `afe4e33`: `.gitignore`.
* `4c5b4a1`: `README.md`.
* `12b8726`: spec v4.24.
* `ab827a7`: the Apply command.
* `07f31e8`: the session and the newer-version guard.
* `cfcde42`: the STEP import.

**Open items**
* Not built: the Tauri commands for open, save, Save As, the STEP import and Update model. The session belongs in Tauri's managed state.
* Not built: the user-folder lookup for the machine profile. The import takes the profile from its caller.
* Not built: the preview report for Update model. Spec 4.6 says the report is shown before Apply.
* Not built: clearing `modelCheck` when an operation's geometry is re-picked. No geometry-edit command exists yet.
* Not built: an undo entry for Save As, which is not a command.
* Not decided: the import's setup, stock and WCS defaults. The spec is silent. Owner to confirm, and the spec may need a rule.
* F5, the owner's own F1 export, is still needed for the M1a gate (spec 11.1).
* Uncommitted and not this work: the deletions of `Scrapbook/*.svg` and `*.svg.png`, and the untracked Scrapbook dialog notes and STEP files.
* Assumed, not checked: the owner has no real projects in the old `project.tpc.json` form (spec 4.5).

## Entry 37 — 2026-12-15

**Summary:** Built the model update checks of spec 4.6 (D-26) in `tpc-core` and ran F4 (a) to (d) against `f1.tpc`, which now embeds a Fusion AP214 export of F1. Fixed the depth-check reading and the F4 (b) and (d) cases in the spec (v4.23, D-53), and committed the work as `c4ac1d9`.

**Work completed**
* `tpc-core/src/update.rs` (new): `check_model_update(project, old, new)` runs the 4.6 checks per operation and returns a report with the frame shift and each operation's failures and flags. Loop vertices must lie within 0.01 mm of a model edge, on the plane at `depthTop`. Drill points must lie within 0.01 mm, radially in X and Y, of a circle centre. The depth check uses `depthBottom`, or `zBottom` for a drill cycle. A model top below `depthTop` is a flag, not a failure. Retract must be at or above the stock top, within the tolerance. Eleven unit tests.
* `tpc-core/tests/f4_model_update.rs` (new): F4 (a) to (d) on `f1.tpc`, plus a test that records the limit of check 2 (an outward wall move passes).
* `tpc-geom/src/lib.rs`: `F1Fixture` builds the F4 cases from F1.md. `PocketWallMoved` moves the wall 2 mm inward. `PocketWallMovedOut` moves it outward and is used only for the limit test. `Shifted` moves the body 3 mm in +Y. `ShallowBottom` raises the bottom to Z −6. Also `distance_to_edges` and `circle_edges`. `Solid` and `DVec3` are re-exported for `tpc-core`.
* `tpc/testdata/f1/f1.tpc`: `model/part.step` is now `f1-fusion.step`, the Fusion AP214 export of F1 (declared mm, one solid, volume 40758.83 mm³, the same as the F1 closed form). The source name is updated. The project JSON is unchanged.
* `tpc/testdata/f1/f4/`: the three changed cases, `f4-b-pocket-wall-moved.step`, `f4-c-shifted.step` and `f4-d-shallow-bottom.step`. Case (a) is `f1-fusion.step` itself.
* `Project Specification.md`: v4.23. Revision notes for the check 4 depth reading, the F4 (b) inward wall, and the F4 (d) wording. D-53 records the decisions. The "Not checked" paragraph in 4.6 now notes that an outward wall move can pass.

**Results**
* F4 (a): all four operations valid, frame shift 0.
* F4 (b): OP01 invalid, on outline vertices 0 and 1 (the corners at X +15, 2 mm off the moved wall). OP02, OP03 and OP04 valid. Shift 0.
* F4 (c): all four operations invalid. Shift 3.000.
* F4 (d): OP03 and OP04 invalid on depth. OP01 and OP02 valid. Shift 14.000.
* `cargo test --workspace`: tpc-core 76 unit and 5 F4 integration, tpc-geom 29, tpc-post 2, F1 golden 2. All pass.
* Clippy: no warnings in the new code. One doc-list warning in the `F1Fixture` comment was fixed.

**Decisions**
* Check 4 depth reading (owner, D-53): `depthBottom` must not be below the new model's bottom, within 0.01 mm. The v4.22 wording was inverted. It failed F4 (a) because −4 is above the stock bottom at −20.
* F4 (b) uses the inward move (owner, D-53). An outward move passes check 2, because the outline corners still lie on the longer pocket edges. This is the "not checked" limit in 4.6.
* F4 (d) invalidates OP03 and OP04, not one operation (architect's call, v4.23). Both drills have depth −8, so the single-operation wording in 11.1 cannot be met without changing the F1 design.
* Drill tolerance is radial in X and Y. A 0.009 mm offset on each axis is 0.0127 mm radially and fails. This is my reading of "in X and Y".
* Only the identity WCS is supported. Any other WCS returns an error.
* The frame shift is reported and does not invalidate an operation on its own.

**Process**
* `update.rs` and its tests were written in one step, so I did not see the tests fail first. To check they can fail, I loosened the loop tolerance to 0.5 mm. Two unit tests failed, and I restored the code.
* A test in `update.rs` used the wrong block edge (x = 10 instead of 20). It was fixed before the first passing run.

**Commits**
* `edd7e7c`: `CLAUDE.md` licensing rewrite, with MPL-2.0 added to the allowed list. The commit also contains the owner's pre-existing rewrite and the removal of "Build Sources".
* `c4ac1d9`: M1a model update checks and F4 fixtures.

**Open items**
* The owner's real F1 model (spec 11.1 F5). `f1-fusion.step` is a Fusion export of F1 built from F1.md, not the owner's part. Replace `f1.tpc`'s model when the owner's export arrives, and check it against F1's bounds.
* The Fusion document holding the F1 body is unsaved, and the body is named `Body3`.
* Not built: the STEP import that sets `sha256`, the Tauri command for `Update model…` (apply as one undo step), and the report UI.
* Not decided: whether the owner overrides the F4 (d) reading. The spec notes the architect's call.
* Uncommitted and not this work: the deletions of `Scrapbook/*.svg` and `*.svg.png`, and the untracked `README.md`, `TTD.md`, and the Scrapbook dialog notes and STEP files.
* Assumed, not checked: the owner has no real projects in the old `project.tpc.json` form (spec 4.5).

## Entry 36 — 2026-12-15

**Summary:** Built the `.tpc` project container (D-25) in `tpc-core`, with `project.json` and `model/part.step` in a zip, atomic saves, and a STEP check on load. Replaced the old `project.tpc.json` form in the repo with `f1.tpc`, which embeds a stand-in F1 part built from F1.md. Nothing else in the STEP import or the F4 fixtures is built yet.

**Work completed**
* `tpc-core/src/container.rs` (new): `read_archive` and `write_archive`. Both `project.json` and `model/part.step` are required. A save writes `<name>.tpc.tmp` beside the target and renames it over the target, so a failed save leaves the previous file intact. Entries the app does not write are kept on save. Six tests.
* `tpc-core/src/project.rs`: `load_project` reads the container, parses `project.json`, and checks that the STEP reads as at least one solid. New `save_project`. `LoadedProject` carries the STEP bytes. `Source` now has the spec's fields (`kind`, `entry`, `originalName`, `sha256`), and the old `path` field is gone. Five new tests.
* `tpc-geom`: new `read_step_bytes`, which returns an error for data with no solid. `read_step_file` calls it. New `f1_standin_part()` and `f1_standin_expected_volume()`, built from F1.md (see Decisions). Two tests. New example `examples/write_f1_standin.rs` regenerates the STEP.
* `testdata/f1/f1.tpc` (new): the F1 project with the stand-in STEP. `testdata/f1/f1-standin.step` (new) is the STEP. `testdata/f1/project.tpc.json` is deleted (owner confirmed). Callers in `tpc-core`, `tpc-post` and `src-tauri` now open `f1.tpc`.
* `tpc-core/Cargo.toml`: `zip` 9.9.0 with `default-features = false` and `features = ["deflate-flate2"]`. The `deflate` feature pulls in `zopfli`, which is Apache-2.0 only, so it is not used.

**Decisions**
* The F1 model is a stand-in, not the owner's part. Spec 11.1 F5 still names the owner's Fusion AP214 export as the F1 model. The stand-in is built from F1.md, which is internally consistent once read: the contour at ±23 × ±18 with R8 is the tool path around a 40 × 30 R5 boss, the flange drops to Z −4 with the pocket floor, so the drills at x = ±26 start at Z −4, and the stock is 60 × 40 × 20 from Z −20 to 0. Features: R5 boss, pocket 30 × 20 with a Ø6 island, two Ø3.3 holes 4 mm deep.
* `save_project` refuses to overwrite an existing file it cannot read as a container.
* `MPL-2.0` is added to the allowed licences in `CLAUDE.md` (owner decision). This is not in the commit; see Open items.

**Checks**
* `cargo test --workspace`: tpc-core 65, tpc-geom 23, tpc-post 2, F1 golden 2. All pass.
* Clippy: the warnings in tpc-core (`plan.rs`, `strategy.rs`, `tool.rs`) and in `tpc-geom/src/offset.rs:114` predate this work. Not touched.
* `option-ext` 0.2.0 (MPL-2.0, reached through `dirs`) predates this work. It is now on the allowed list.
* The two Scrapbook STEP files (`Z-Axis Motor_AP242.step`, `Z-Axis Stepper_AP214.step`) both read: one solid each, in mm, with a display mesh. The Stepper file is identical to `testdata/z_axis_stepper_mount_ap214.step`. Neither is F1: the Motor Mount is 92 × 24 × 92 mm and the Stepper Mount is 200 × 12 × 120 mm, and neither has the F1 features. Both headers say Autodesk Translation Framework (Fusion's exporter). The spec labels the Motor Mount a SolidCraft export, which the header does not support.

**Open items**
* The real F1 model: the owner's Fusion AP214 export (F5). Replace `model/part.step` in `f1.tpc` when it arrives, then check its bounds against the F1 stock.
* The spec's labels for the Scrapbook files: Section 11.1 and Section 5.1 refer to the old names, and the Motor Mount is labelled a SolidCraft export.
* `CLAUDE.md`: the MPL-2.0 edit sits inside an uncommitted rewrite of the licensing section that predates this work, and the "Build Sources" section is gone from the working tree. Not committed. Owner to decide.
* Not built: the STEP import that creates a container and sets `sha256`, the Tauri save and open commands, and the F4 fixtures.
* Assumed, not checked: the owner has no real projects in the old form. Spec 4.5 asks for confirmation before M1 closes.

## Entry 35 — 2026-12-15

**Summary:** Started M1a with the undo/redo command stack in `tpc-core` (D-35). `tpc-geom` now reports the length unit a STEP file declares, so the UI can show it, while the solids stay in mm. Nothing is committed yet.

**Work completed**
* `tpc-core/src/command.rs` (new): a `Command` trait and a session-only `CommandStack` with undo, redo, and undo and redo labels. Six commands so far: SetParameter, ChangeTool, RenameOperation, InsertOperation, DeleteOperation, MoveOperation. Each records the state it replaces. A failed command is not recorded and leaves the project unchanged. A new command clears redo. I wrote the 12 tests first and saw them fail (the types did not exist), then implemented.
* `tpc-geom`: `read_step_file` now returns `StepFile { solids, declared_unit }`. `DeclaredUnit` is Millimetre, Centimetre, Metre, Inch, or Other(name). The unit is the one that `GLOBAL_UNIT_ASSIGNED_CONTEXT` refers to. Other `LENGTH_UNIT` entities in the file are ignored: the Fusion AP214 fixture has an unused metre unit beside its millimetre one. Two different units in the context are refused. A file with no unit in its context reports `None`.
* The unit is read by parsing the STEP text, since cadrum has no declared-unit API. Conversion to mm is still done by OCCT (`Step { unit: Millimeter }`).
* Two parser bugs surfaced by a cadrum-written file and were fixed: a space before `(` in `GLOBAL_UNIT_ASSIGNED_CONTEXT`, and a `#1` inside a string being read as a reference.

**Tests**
* `inch_file_reads_as_mm` passed on its first run, because OCCT already converted. To check that it can fail, I read the file with the wrong unit and it failed, then I restored the reader.
* A table test covers mm, cm, m and inch files written by cadrum: each reports its declared unit and reads back at the right size in mm. The cadrum-written files are not independent of OCCT, the same caveat as I2.
* Text-level tests cover no context, an unused unit, a named conversion unit, conflicting units, and a `;` inside a string. The bundled fixtures declare mm.

**Checks**
* `cargo test --workspace`: tpc-core 54, tpc-geom 19, tpc-post 2, F1 golden 2. All pass.
* Clippy reports one warning, in `tpc-geom/src/offset.rs:114`. This session did not touch that file.
* `xxhash-rust` is not in the dependency tree (`cargo tree` finds no package), so the BSL-1.0 question is moot.

**Decisions**
* Solids stay in mm, and the declared unit is reported alongside them, not used to rescale. Conflicting units are refused.

**Open items**
* The UI does not use `declared_unit` yet. The display unit, and whether to store the declared unit in the project file (`Source`), are not decided.
* Spec 5.1 is not updated for the reader. Section 11.5 check 7 still says "not yet built", which referred to monstertruck.
* The M1a gate still needs F4 (model-update fixtures). That needs the `.tpc` container (D-25) first.
* The command stack covers six commands. Setup, geometry, and model-update commands, and the Tauri and Edit-menu wiring, are not built.
* Not committed. The commit waits for the owner's go-ahead.

## Entry 34 — 2026-12-14

**Summary:** Rebuilt the mockup's View Cube as a chamfered 3D navigation widget with an arrow ring, taking the FreeCAD navigation cube as inspiration only (the design and code are my own).

**Work completed**
* `ViewCube.vue` is now a small Three.js scene: a chamfered cube with 26 facets (6 faces, 12 edges, 8 corners), face labels, an axis triad at the lower front-left corner, and hover highlight with a tooltip naming the view. The cube turns with the main camera. Clicking a facet rotates the view to it.
* Arrow ring (SVG): four step arrows orbit by 15°, two curved arrows turn the view 90° about the vertical axis, Home returns to the isometric view. ISO | PER (orthographic or perspective) stays under the cube as asked earlier.
* `scene.js`: added `orbitBy(dAz, dEl)`; `setViewDir` can keep the current pan target.
* Checked in headless Chrome with real mouse events: facet hover and click, tilt, quarter turns both ways, Home, no console errors. Found and fixed unclickable curved-arrow hit areas.

* Added drag-to-orbit on the cube (follow-up request): the model turns with the pointer at 0.6° per px, the viewport follows live, and a drag of more than 3 px does not count as a click. Left-drag in the viewport already orbits in Orbit mode, and the cube follows it. Verified with real mouse events.

**Open items**
* No roll arrows; FreeCAD's cube has roll arrows and a menu button, which were not copied.
* Step size (15°), bevel width and colours are my choices.
* The earlier DOM/CSS cube and its test selectors (`.zone`, `.face`) are gone.

## Entry 33 — 2026-12-14

**Summary:** Set the milestone for porting the UI mockup into `tpc/`: a second stage of M1 (M1b), gated on the engine stage (M1a). Recorded in the spec as v4.22 and D-52.

**Decisions**
* D-52 (my call, owner may move it): the port starts when F1 golden, F4 and F5, and the `tpc-core` command stack pass. The mockup is frozen at that point, mock state is not ported, and the frontend binds to Tauri commands shared with the MCP server.
* Reasons: the mockup draws invented toolpaths and keeps its own JS undo stack, while the spec puts the command stack in `tpc-core` (D-35), so porting earlier would be thrown away. The M1 exit gates were all engine-side, and the UI items were listed in M1 without a gate.

**Work completed**
* Added the M1 staging block, port rules, port order and M1b exit to Section 12, a v4.22 revision note, and D-52.

**Open items**
* The owner confirms the gate and the split, or moves them.
* After M1b, archive or remove `Scrapbook/ui-mockup/` (owner confirms).

## Entry 32 — 2026-12-14

**Summary:** Restructured the mockup's Browser so the root is the Setup, holding the stock, machine, origin and the Operations container, per the owner's last note in `1) Mockup-UI.md`.

**Work completed**
* `BrowserTree.vue`: root `Setup 1` (collapsible) containing Stock, Machine, Origin, a greyed Workholding placeholder, and a collapsible Operations container with the `BrowserItem`s and the Sequence / By tool toggle. Tool Library moved to a footer link outside the setup. Machine opens the Machine Profile Manager.
* Added a 16 px origin icon. Checked in headless Chrome: rows, both collapse toggles and the Machine link work, with no console errors.

**Open items**
* The owner's "?tbd" item after Origin: the owner confirmed Work holding / Fixture library and Stock to part offset, and said more will follow. Both are greyed rows in the mockup with no behaviour.
* The Origin row shows only "WCS G54 · Z+ up". It has no coordinates and no editing.

## Entry 31 — 2026-12-14

**Summary:** Worked through the new `Scrapbook/1) Mockup-UI.md` list in the UI mockup: ribbon, View Cube, playback and the Browser items. Tested the interactions in headless Chrome over the DevTools protocol.

**Work completed**
* Copied the ribbon icons into `ui-mockup/src/ribbon-icons/` and dropped the `@ribbon` alias. Seven 48 px placeholders (files 12 to 18: stock, contour, pocket, edit, delete, machine profile, workholding) and seven 16 px item icons (status, eye, menu, chevron) were drawn in the same style.
* Ribbon: removed the tabs, the View tab and the `group-box` boxes. It is now one row of labelled, divided sections (Setup, 2D, 3D, Drill, Actions, Manage) with 48 px icons. Unbuilt commands are greyed with a reason.
* View Cube: 3×3 click zones per face (26 views), hover highlight shared by zones with the same view, smooth camera animation, and an ISO | PER toggle (orthographic or perspective camera).
* Playback: new `playback.js`. The cursor advances by elapsed time using each block's feed, so it glides along blocks. Fixed-width scrub bar (320 px). « and » go to the start or end of the operation; ‹ and › go to the previous or next block end. Fixed a negative-time bug on the first frame found in testing.
* Browser: new `BrowserItem.vue` for every operation (expand to the tool, eye toggle, 16 px operation and status icons, menu with Edit, Rename, Duplicate, Show/Hide, Move up/down, Delete). All visible toolpaths are drawn; the selected one is bright. Added duplicate, rename, delete-by-id and visibility actions to `state.js`.
* Verified by script: 26 distinct cube directions; cube angles for Top, Bottom and a corner; ISO | PER toggle; smooth playback samples; next/prev from a fractional position; menu actions; no console errors on the final run.

**Open items**
* Status icons: 'warning' appears only when an operation is flagged for regeneration after an edit; 'error' when validation fails. Other warning causes are not defined.
* Placeholder icons (files 12 to 18) and the 24 px viewport-bar icons are mine and may be replaced.
* "Simulate" only toggles playback. Facing, Engrave, 3D, Adaptive, Tap, Stock and Workholding are greyed placeholders.
* The mockup has no automated tests; the interaction checks were a throwaway script that was not kept.

## Entry 30 — 2026-12-14

**Summary:** Did item 1 of `TTD.md` (`Scrapbook/1) Mockup-UI.md`) in the UI mockup: fixed the View Cube orientation and added the bottom viewport bar. Also cleared my temporary files from `/tmp`.

**Work completed**
* View Cube: the camera elevation had the wrong sign, so Top and Bottom were swapped. It now uses `rotateX(-el)`. Checked in headless Chrome at the ISO view: Top is up, Front and Right match the model. Other views (Bottom, Left, Back) were not checked.
* Bottom panel: already removed from `App.vue`. The empty `DesignHistory.vue` stub and the unused `.history` CSS were deleted with owner confirmation.
* New borderless viewport bar, centred at the bottom: Orbit, Pan, Zoom and Fit, then Grid, Axes, Stock outline, Part and Toolpath toggles. The left mouse button follows the chosen mode (`scene.js` `setMode`, `fit`, `setDisplay`).
* `cam-ribbon-icons-48px` holds only operation icons, so nine new 48 px SVGs in the same style are in `Scrapbook/ui-mockup/src/icons/`.
* Owner corrections: the viewport bar icons are 24 px (the nine SVGs now render at 24 px), and the top ribbon uses the icons in `cam-ribbon-icons-48px` (`01` for Add pocket and Add contour, `03` Add drill, `08` New setup, `09` Tool library, `11` Post). `04`, `05`, `06`, `07` and `10` have no ribbon button in the mockup yet. Added a `@ribbon` alias and `server.fs.allow` in `vite.config.js`.
* Moved the "browser locked" note above the bar. README updated. The mockup builds.
* Deleted `/tmp/mt-eval` and my other scratch files. Left the Autodesk socket, `cc-socks`, `claude-501` and the root-owned `powerlog`, which are not mine.

**Open items**
* The icons are my drawings; the owner may want to replace them.
* Items 2 onward in `TTD.md` are not started.

## Entry 29 — 2026-12-14

**Summary:** The owner decided to keep `cadrum`/OCCT after the monstertruck test, so the spec was reverted to that kernel (v4.21, D-51) and OD-19 closed.

**Work completed**
* Updated Sections 5.1, 9.1, 11.5 and 13, and the `tpc-geom` crate comment, to say `cadrum`/OCCT is kept. Section 11.5 stays as a record of the monstertruck results.

**Decisions**
* D-51 supersedes D-50. The `cadrum` exception in D-44 is permanent. No migration is planned.

**Open items**
* None added. The scratch crate and fixtures in `/tmp/mt-eval` are not in the repo.

## Entry 28 — 2026-12-14

**Summary:** Per owner direction, replaced `cadrum`/OCCT with `monstertruck` 0.4.3 as the STEP kernel under test, tested it in a scratch crate outside the repo, and recorded the plan and results in the spec (v4.20, D-50). monstertruck passes the geometry checks but fails STEP length units, and one transitive crate has a licence that needs an owner ruling. No source code in `tpc/` was changed.

**Work completed**
* Built a scratch crate at `/tmp/mt-eval` (`monstertruck-io`, `-meshing`, `-topology`, `-modeling`, `-assembly`, all `=0.4.3`) that reads STEP, meshes, fits circles from edge curves, and runs the Section 4.6 update checks.
* Ran it on the Fusion AP214 file (I1), the SolidCraft AP242 Motor Mount, the M0 control, and a feature part built in FreeCAD (I2, with three F4 variants). Checked reference values against OCCT through FreeCAD.
* Results: all files read with nothing dropped; every face meshes; bounds exact; mesh volume within 0.006% at 0.002–0.007 mm tolerance; 46/46, 67/67 and 14/14 circles match OCCT; vertex-on-edge check accepts 0.009 mm and rejects 0.011 mm on a line and a circle; F4 (a), (c), (d) behave as specified, and (b) shows the known Section 4.6 limit.
* **Failed:** STEP length units. An inch file reads 25.4 times small; OCCT reads it correctly.
* Cost: clean release build 35 s, 314 MB; debug build 18 s, 0.45 s rebuild; no C compiled; `cargo check` passes for Windows MSVC and Linux (link and run not tested). Installed the `x86_64-pc-windows-msvc` and `x86_64-unknown-linux-gnu` rustup targets for this.
* Licence audit: all 115 crates from crates.io; `xxhash-rust` 0.8.21 is BSL-1.0, outside the `CLAUDE.md` list.
* Updated the spec: v4.20 revision note, Section 5.1, Section 11.5 rewritten as the monstertruck plan with results, OD-19 reopened, D-49 marked superseded, D-50 added.

**Decisions**
* D-50: owner direction to replace `cadrum`/OCCT with monstertruck. D-14 and the D-44 `cadrum` exception stay until `tpc-geom` is migrated.

**Open items**
* Rule on `xxhash-rust` (BSL-1.0).
* Implement unit reading (or reject non-mm files) in `tpc-geom`.
* Test a freeform-surface file (B-spline, torus, sphere) and a multi-solid file.
* Windows link and run (OD-7).
* Migrate `tpc-geom`: reader, display mesh and normals, test-part builder and STEP writer. Not started; waiting for owner go-ahead.
* Fixtures for I2 variants and the inch file are in `/tmp/mt-eval/files` and are not yet in `tpc/testdata/`.

## Entry 27 — 2026-12-14

**Summary:** Verified the independent Fusion/AP214 `Z-Axis Stepper Mount.step` fixture through the existing `cadrum`/OCCT geometry path, and closed OD-19 without adopting SolidCore or truck.

**Work completed**
* Copied the owner-supplied fixture into `tpc/testdata/z_axis_stepper_mount_ap214.step`.
* Added a focused `tpc-geom` regression test that reads every solid, validates finite non-zero bounds and volume, tessellates the display mesh, and checks triangle/index integrity.
* The test passed: one solid, volume 271517.752121 mm³, bounds `-100.0000001/-0.0000001/-60.0000001` to `100.0000001/12.0000001/60.0000001`, 2486 vertices, 2496 triangles, and 7488 indices.

**Decisions**
* Closed OD-19 and recorded D-49.
* Retained `cadrum` 0.9.3/OCCT under D-14; neither candidate replacement is adopted.

**Open items**
* None added by this verification.

## Entry 26 — 2026-12-13

**Summary:** Completed the focused truck-stepio AP214 ingest test. Truck passed a known-volume AP214 export, but the raw Fusion AP214 export failed during ruststep parsing, so independent Fusion AP214 support is not established.

**Work completed**
* Exported the M0 solid as AP214 and added it as `tpc/testdata/m0_block_ap214.step`.
* Built a scratch `truck-stepio` 0.3.0 evaluation crate outside the repository.
* The AP214 M0 export parsed as one shell with nine faces, every face tessellated, 380 triangles were produced, bounds matched exactly, and mesh volume was 48101.768921 mm³ against 48101.16 exact.
* Tested a local Fusion AP214 export, `SHF12 v3.step`. Raw parsing failed at `DATA;` in ruststep 0.4.0 before geometry conversion.
* Repeated the Fusion test after removing header comments and after normalizing the header and line endings; the parser still failed at `DATA;`.

**Decisions**
* Recorded D-48 and v4.18. Truck is not considered proven for independent Fusion AP214 support.
* D-14 remains in force. OD-19 remains open.

**Open items**
* Continue OD-19 with SolidCore and truck on independent, complex, inch, model-update, and Windows cases.
* The scratch truck evaluation crate remains outside the repository.

## Entry 25 — 2026-12-13

**Summary:** Dropped the Design History feature from the current design. The project will keep an ordered operations list and session-only Undo/Redo, without rollback markers or history traversal.

**Decisions**
* Added D-47 to supersede D-34 and remove Design History from the project schema, UI layout, posting rules, browser behavior, and model-update behavior.
* Updated D-35 to remove marker-navigation rules. D-37, D-40, and D-43 are amended to describe the Design-History-free layout.

**Work completed**
* Updated the README and the engineering specification for the dropped feature.
* Removed Design History requirements from M1 scope, project schema, frontend layout, and acceptance expectations.

**Open items**
* None.

## Entry 24 — 2026-12-13

**Summary:** Added a repository README describing the ToolpathCraft project, current M1 status, repository layout, prerequisites, development commands, fixture testing, and implementation milestones.

**Work completed**
* Created `README.md` from the current specification and verified workspace structure.
* Documented the Tauri/Vue/Rust architecture, implemented foundations, in-progress M1 scope, and build/test commands.

**Open items**
* No implementation behavior was changed.

## Entry 23 — 2026-12-13

**Summary:** The follow-up test plan for OD-19 is recorded, so SolidCore and truck can be compared on evidence that is independent of SolidCraft. Nothing in this plan has been run, no product code was changed, and the plan is not yet written into the spec.

**Decisions**
* Both candidates (SolidCore and truck) are tested on the same files before OD-19 is decided. D-14 (`cadrum`) stays, under the interim exception in D-44, until then.

**Planned (not run)**
* **Input files:**
  * An AP214 part exported from Fusion. This is fixture F5, which does not exist yet (Section 11.1), so the owner must supply it.
  * A part with through holes, blind holes, pockets, an island, and fillets, ideally from a CAD application other than SolidCraft.
  * A file in inches, to check unit handling. Both candidates were only run on a millimetre file.
* **Checks for each candidate, on each file:**
  * It reads with no refusals, and the volume and bounds match the CAD application's own figures.
  * Every face meshes. For truck this means checking each face's `Option` result from `CompressedShell::triangulation`, because a face can come back empty.
  * Circle centres and radii can be read for every drilled hole, which is the Section 4.6 drill-point check, including full circles with one vertex.
  * Edge and loop queries support the Section 4.6 vertex-on-edge check at the 0.01 mm tolerance.
  * The F4 model-update cases (a to d) can be built from the file.
* **Cost measurements not yet taken:**
  * A debug build and an incremental build time for each candidate, since daily work uses those, not a clean release build.
  * The size of the Cargo Git checkout for SolidCore as a Git dependency.
  * A Windows build for each candidate (OD-7).
* **Decision inputs after the run:** correctness on the files above, build cost, API stability, and whether a thin interface in `tpc-geom` keeps the swap cheap. If SolidCore is chosen, pin an exact commit.

**Not verified**
* Everything above is a plan. No result for an independent file, a messy part, inches, or Windows exists for either candidate.

**Open**
* Owner to supply the Fusion AP214 export and a more complex part.
* Decide whether the plan is added to the spec (for example under OD-19 or Section 11.1).
* The earlier entries are committed locally and not pushed. This entry is not committed. `Scrapbook/ui-mockup/` is still untracked.

---

## Entry 22 — 2026-12-13

**Summary:** The S3 stock gap is recorded in the spec: one top-down heightfield per setup does not carry removed material between setups with different orientations. The structure is left open as OD-20. Nothing changes in S1 or S2, and no code was changed.

**Decisions**
* Keep the Z-map (heightfield) for S1 and S2. No tri-dexel code is built before S3 (architect's call from the discussion of the truck suggestion; the owner agreed by asking for it to be recorded).
* The S3 stock structure is not chosen. It is decided when S3 starts (OD-20).

**Changed**
* `Project Specification.md` v4.15: Section 5.5 gains a "Cross-setup stock (S3, gap, OD-20)" bullet. It lists three options: a tri-dexel grid in the stock frame, a voxel grid, and resampling the heightfield into each setup's frame. It notes that a polar or cylindrical grid may suit S4 wrapping. OD-20 is added to Section 13.1, and a v4.15 revision note is added.
* `History.md`: this entry.

**Reasoning recorded (not tested)**
* A tri-dexel grid is exact for A indexes of 0, 90, 180, and 270 degrees because they line up with the machine axes, and approximate at any other angle.
* Resampling loses undercut and side-wall detail.
* The removal itself is a per-cell minimum over the tool profile, so it needs no `parry3d`. `parry3d` is for the holder and part collision checks.
* `fast-surface-nets` and `transvoxel` (both MIT or Apache-2.0 on crates.io) are only relevant if a dexel or voxel grid is chosen. A heightfield is already a triangle grid.

**Not verified**
* The tri-dexel exactness claim and the resampling losses are reasoning, not checked against a prototype or a reference.
* No performance or memory figures exist for any option.

**Open**
* OD-20: choose the S3 stock structure at the start of S3.
* OD-19 still needs the independent AP214 and holes-and-fillets tests on both candidates.
* The spec change (`d02e17b`) is committed locally and not pushed. This History entry is not committed. `Scrapbook/ui-mockup/` is still untracked.

---

## Entry 21 — 2026-12-13

**Summary:** truck (`truck-stepio`, `truck-meshalgo`, `truck-modeling`) was run against the M0 STEP fixture as a second OD-19 candidate, and a fork to fix its `SameVertex` limit was assessed. truck passed on the fixture, with one limit on closed circular edges. No product code was changed.

**Decisions**
* The test crate in `/tmp/truck-eval` is deleted (owner confirmed).
* D-14 stays. Both candidates are to be tested on an independent AP214 part and a part with holes and fillets before OD-19 is decided.

**Verified (run, M0 fixture only)**
* Parse in 4 ms: 1 shell, 9 faces, 18 edges, 12 vertices. Lines exact. The four circles decode from their transform matrices to the right centres and radii. 380 triangles in 1.3 ms at tolerance 0.01. Bounds correct. Mesh volume 48101.77 mm³ against 48101.16 exact.
* Clean release build 39 s, 332 MB `target`, 109 crates, all permissive.
* `Shell::extract` fails with `SameVertex` on the closed circles. The cause is in `truck-topology` 0.6.0: `Edge::try_new` refuses an edge whose front and back vertex are equal (`edge.rs`, read in the local registry source).
* `truck-meshalgo` 0.4.0 has a separate tessellation for `CompressedShell` (`cshell_tessellation`), which is the path that worked.

**Fork assessment (reasoning, not tested)**
* Apache-2.0 allows a fork, and a Git dependency is allowed by `CLAUDE.md`.
* The `SameVertex` rule is a topology invariant of the whole crate, so removing it would touch the topology, modeling, and tessellation code. A fork is not needed for ToolpathCraft's read, edge query, and mesh needs, because the compressed path already avoids it.
* A fork would only matter if Shell-level operations were wanted. They are not in the spec.
* The cost of a fork is maintaining a kernel that has had no release since September 2024.
* Not checked: whether `cshell_tessellation` meshes every face on harder parts. Its result is an `Option` per face, so a face can come back empty.

**Changed**
* `Project Specification.md`: OD-19 records the truck result. The version stays v4.14.
* `History.md`: this entry.

**Not verified**
* An independent AP214 file, a larger part, units other than mm, and Windows, for both candidates.

**Open**
* OD-19 test on an independent AP214 part and a part with holes and fillets, for both candidates.
* Nothing from this entry is committed. `Scrapbook/ui-mockup/` is still untracked.

---

## Entry 20 — 2026-12-13

**Summary:** SolidCore (tangency-labs) was run against the M0 STEP fixture as the first test for OD-19. It passed on that fixture, but the test is not independent and several checks remain. The scratch folder used for the test was deleted. No product code was changed.

**Decisions**
* `Unicode-3.0` is added to the permissive licences in `CLAUDE.md` (owner).
* The scratch folder `~/Developer/scratch-solidcraft-eval` is deleted (owner confirmed). The first delete attempt reported "directory not empty", and a retry removed it.
* `Scrapbook/ui-mockup/` stays uncommitted (owner).

**Done**
* Cloned `tangency-labs/solidcraft` at `9798044` outside the repo. Built a small program on `solidcraft-kernel-solidcore` and ran it on `tpc/testdata/m0_block_v1.step`. The build also installed Rust 1.99.1 through rustup, because the clone pins that toolchain.

**Verified (run, M0 fixture only)**
* Import in 23 ms: one closed body, 9 faces, no refusals.
* Volume 48101.1593 mm³ against the closed-form 48101.16. Bounds (−30, −20, 0) to (30, 20, 30).
* 18 edges queryable as exact lines or circles. The four circles have the expected centres and radii. A display mesh was produced in 2.5 ms.
* Dependency graph read with `cargo metadata`: 118 crates, all permissive, no UI crates, no copyleft. One is `Unicode-3.0`. `LICENSE-BRAND` covers branding and icon artwork, not these crates.
* Clean build about 12 minutes, 753 MB `target`.

**Not verified**
* The fixture was exported by SolidCraft, so the read is not independent. A Fusion AP214 read (F5), a larger or messier part, mesh contents, the model-update checks, and a Windows build were not tested.
* Whether other crates in the tree are on crates.io. Only `solidcore-step` was seen to be `publish = false`.
* The test program and its output are deleted, so the numbers above cannot be re-run from this repo.

**Changed**
* `Project Specification.md`: OD-19 now records the first test run, its cost, and what is untested. The version stays v4.14. D-14 is unchanged.
* `History.md`: this entry.

**Open**
* OD-19: get a Fusion AP214 export and a more complex part, then run the untested checks and a Windows build. D-14 stays until then.
* Pin the SolidCraft commit and decide how to depend on it (Git dependency) if SolidCore is chosen.
* Nothing from this entry is committed. `Scrapbook/ui-mockup/` is still untracked.

---

## Entry 19 — 2026-12-13

**Summary:** The spec and `CLAUDE.md` were reviewed. The new Build Sources rules in `CLAUDE.md` now override earlier decisions, SolidCore is to be tested as an OCCT replacement, R arcs return as a user-selectable format, and two S1 details were settled (tool `hOffset`, G81 and G83 only). Stale spec text was fixed. The spec is v4.14. No product code was changed.

**Decisions**
* `CLAUDE.md` Build Sources rules override earlier decisions where they conflict (D-44). Conflicts are resolved with the owner one at a time.
* SolidCore (tangency-labs) is tested as a possible OCCT replacement (OD-19). D-14 stays until the test decides. D-24 is relaxed for geometry and STEP crates only. The SolidCraft UI, theme, and look crates stay excluded (D-44).
* Interim exception: `cadrum` and its prebuilt OCCT download stay allowed until OD-19 decides. They are removed if SolidCore passes. If it fails, the owner is asked again (D-44).
* `arc_format` is `IJK` (default) or `R`, user-selectable (D-45, amends D-29 and D-12). Under `R`, a sweep over 180° takes a negative R, and a full circle or a 180° arc is split in two. The split rule and the 0.1° tolerance at 180° are architect's calls. The sign rule is checked only against the CNC12 manual.
* A tool carries an optional `hOffset`, the H number for `G43`, defaulting to the tool number (D-46).
* S1 canned cycles are G81 and G83 only. G82, G84, and G85 move to a later stage (D-46).
* The `New Direction.md` deletion in the working tree is intended (owner confirmed).

**Changed**
* `Project Specification.md` v4.14: revision notes for v4.13 and v4.14, Sections 1.1, 4.1, 4.2, 4.3, 4.5, 6.1, 7.1, 7.2, 7.3, 8.2, 8.6.2, 11.3, 12, and 13, OD-19 added, OD-12 to OD-15 added to the answered table, D-44 to D-46 added, D-12 and D-29 amended.
* Stale text fixed: the Post dialog rationale, `TimelineBar.vue` renamed `PlaybackBar.vue`, the Machine ribbon reference, the tool example in 4.5, F6 operation names, and the S3 exit wording. Decision rows and the v3 revision notes are back in order.
* `CLAUDE.md`: the spec version number is dropped from the Sources of truth line. The Build Sources section was already in the working tree.

**Verified**
* Code check by grep only, not by running tests: `tpc/crates/` holds `tpc-core`, `tpc-geom`, and `tpc-post`. The code still reads `project.tpc.json`, still has `face_name`, and has no `arc_format` or `hOffset`.

**Not verified**
* The licences of `cadrum` and OCCT against the new permissive-only rule. The OCCT licence is recalled from memory, not checked.
* The R sign rule on any controller other than the CNC12, and the H offset range of 1 to 200.
* The SolidCore crates are not yet named or tested.

**Open**
* OD-19 test plan: name the SolidCore crates and run the checks listed in the spec.
* OD-16, OD-10, and the G18 arc sense remain open.
* Owner to define the TLM Speeds fields and further tabs. Architect's calls from Entry 17 are still open.
* Section 12: M1's remaining scope needs splitting into work items.
* Nothing is committed: `CLAUDE.md`, `History.md`, and `Project Specification.md` are modified, `New Direction.md` is deleted, and `Scrapbook/ui-mockup/` is untracked.

---

## Entry 18 — 2026-12-12

**Summary:** A standalone, clickable Vue mockup of the v4.12 UI is built in `Scrapbook/ui-mockup/`, separate from the real `tpc/` app, so the owner can try the layout, the floating operation card, the locks, Design History and the two library managers. No spec decision changed and no product code was touched.

**Decisions**
* Mockup location is `Scrapbook/ui-mockup/` (architect's call; the owner may move it to `tpc/`). It is a separate Vite + Vue 3 + Three.js project with its own `package.json`.
* Mockup behaviour follows the spec as written: library edits are not undoable (Entry 15); "Set as default" and "Restore factory default" act at once, with no confirmation (Section 8.4).

**Changed**
* `Scrapbook/ui-mockup/`: `package.json`, `vite.config.js`, `index.html`, `README.md`, `.gitignore`, and `src/` (App, title bar, ribbon, browser tree, viewport with View Cube, playback bar, Design History, floating operation card, Tool Library and Machine Profile managers, state, geometry, scene).
* `tpc/src/App.vue` (the M1 F1 check harness) is not changed.

**Verified**
* `npm install` and `npm run build` pass.
* Loaded in headless Chrome: the title bar, ribbon, browser tree, viewport, playback bar and Design History render.

**Not verified**
* The card, the two dialogs, drag-reorder, playback and the locks were not exercised in a browser. Only the first load was checked.

**Mockup simplifications (not decisions)**
* Geometry is invented (60 x 44 mm block, 52 x 36 mm outline). Toolpaths are simple patterns, not planner output.
* View Cube orientation is approximate. Post writes nothing. Operations are not persisted; tools, profiles, defaults and UI layout use `localStorage`.
* Stock is outline only; material removal is S2 (D-36).

**Open**
* Owner to try the mockup and mark what to change. Architect's calls from Entry 17 (View Cube position, commands enabled while the card is open, picks) are still open.
* Owner to define the TLM Speeds fields and further tabs.
* Not committed.

---

## Entry 17 — 2026-12-12

**Summary:** The operation card floats, which changes the right-docked placement in D-40. While the card is open, the viewport stays usable (orbit, pan, zoom, View Cube, and geometry picks), and the browser tree and Design History are locked. No code was changed.

**Decisions**
* Operation card floats, movable, position saved. OK commits and closes; Cancel discards and closes (D-43).
* While open: viewport orbit, pan, zoom, View Cube, and picks work. Browser tree and Design History are locked. Undo and Redo are disabled.
* Picks are not in the owner's list. They are included because the Geometry tab needs them (D-8).

**Changed**
* `Project Specification.md` v4.12: Sections 3, 8.2, 8.4, 8.5, 8.9, D-40 note, D-43 added.
* `Scrapbook/ui-floating-card-v1.svg` and its PNG preview.

**Open**
* Architect's calls to confirm: View Cube position (viewport top-right), which commands stay enabled while the card is open, and the picks inclusion.
* Owner review.
* Not committed.

---

## Entry 16 — 2026-12-12

**Summary:** The Machine Profile Manager (MPM) is designed with the same look and feel as the TLM. Its tabs are a proposal for the owner to confirm. The machine profile table gains `native_units` and loses the R arc option. No code was changed.

**Decisions**
* MPM (D-42, owner review pending): dialog, list left, tabbed panel right. Proposed tabs: Controller, Travel, Spindle, Rotary (greyed in S1), Margins, Strategies.
* `arc_format` is IJK only (D-29). `native_units` is added to the profile, as Section 7.3 requires.

**Changed**
* `Project Specification.md` v4.11: Section 7.2 table, Section 8.6.2 (new), D-42 added.
* `Scrapbook/ui-machine-profile-v1.svg` and its PNG preview.

**Open**
* Owner to confirm the MPM tab grouping and the Rotary tab in S1.
* Owner to define the TLM tabs (after a day's thought, per the owner).
* Not committed.

---

## Entry 15 — 2026-12-12

**Summary:** Two UI corrections and the tool library manager design. The App menu no longer lists the standard items by hand, because Tauri supplies them. The tool library manager (TLM) is a dialog with a list and a tabbed right-hand editor. No code was changed.

**Decisions**
* App menu: Tauri supplies About, Hide, Hide Others, Show All, and Quit. ToolpathCraft adds Preferences (Section 8.5, D-33).
* Tool library manager (TLM, D-41, owner review pending): dialog, list left and tabbed editor right. The header always shows the tool. Tabs: Cutter and Holder, plus Speeds (fields TBD by the owner), with further tabs TBD. Checks run on Save. Changes are not project edits and are not undoable.

**Changed**
* `Project Specification.md` v4.9 and v4.10: Section 8.5 App menu line, Section 8.6.1 (new, tabbed editor), D-41 added.
* `Scrapbook/ui-tool-library-v1.svg` (superseded by v2) and `Scrapbook/ui-tool-library-v2.svg`, each with a PNG preview.

**Open**
* Architect's calls to confirm: the unsaved-edits prompt, Duplicate naming ("<name> (copy)"), and the Delete confirmation wording.
* Owner to define the Speeds fields and the remaining tabs.
* Owner review of D-41 and the mockup.
* Not committed.

---

## Entry 14 — 2026-12-12

**Summary:** UI design, first pass. The owner chose a main-window layout and Section 8 of the spec now describes it. The operation card commits on OK, and the Design History strip spans the bottom of the window. No code was changed.

**Decisions**
* Operation card: edits are staged and commit on OK as one undo step. Cancel discards them (D-39). Set as default and Restore factory act at once on `userDefaults`.
* macOS system menu bar: App, File, Edit, Window, Help (D-33).
* Layout (D-40, owner review pending): document tab bar with model status, ribbon with per-operation tabs, browser tree left, viewport centre with the playback bar, View Cube and operation card right, Design History strip bottom.
* Post settings are a dialog from the Post tab, not a docked drawer. Library managers are dialogs.

**Changed**
* `Project Specification.md` v4.7 and v4.8. Section 8 rewritten (8.2, 8.4, 8.5, 8.6, 8.7 wording, new 8.9). Section 3 title bar line. D-39 and D-40 added.
* `Scrapbook/ui-main-window-v1.svg` and its PNG preview: the draft layout, with OK and Cancel.

**Open**
* Architect's calls to confirm: ribbon contents, View Cube behaviour, Set as default and Restore factory acting at once, and the Windows App-menu mapping.
* Owner review of the layout (D-40). The Windows variant is not drawn.
* Not committed.

---

## Entry 13 — 2026-12-12

**Summary:** Spec v4.1 and v4.2 take the owner's review of v4.0 and split the edit history into Undo/Redo and Design History (v4.3). Arcs are emitted as I/J/K with no split, so full circles are one command. Library managers, `userDefaults`, window and dialog persistence, the menu bar and ribbon, and the edit-history timeline are added. No code was changed.

**Arcs (D-29, supersedes D-5 for the emitter)**
* Checked against the CNC12 mill manual 12.3 and GandMcodes Method 1. A negative R selects the larger arc. R cannot describe a closed circle, which needs I/J/K. The owner's point holds.
* The emitter writes I/J/K for every arc and does not split. The offset library still splits, because `cavalier_contours` limits bulges to 180° (Section 14.4). That split is internal and not a G-code rule.
* Ingest: coincident start and end is a full circle. Any other coincident pair is a reject.

**Library managers and storage (D-30)**
* Tool library manager and machine manager: S1. Workholding library manager: S2, with the fixture-bounds check. OD-16 stays open until S2.
* Machine profile gains `travel_mm`, `home_mm`, and `spindle_nose`. Values are not measured.

**Dialog defaults (D-31)**
* `presets/` is replaced by `userDefaults.json`. Set as default and restore factory default are in S1, not S2.

**Shell and history (D-32, D-33)**
* Window and dialog geometry and general preferences are S1.
* Undo/Redo and Design History are separate (v4.3, D-35 and D-34). Undo/Redo is a session-only command stack over every edit. Design History is the saved, ordered operation list in `project.json`, with a rollback marker. Editing an operation marks it and every later operation dirty.
* macOS: a minimal system menu bar (App, File, Edit, Window, Help). Windows: an in-window menu bar with the same five menus. The ribbon carries the rest.

**Changed**
* `Project Specification.md` v4.1 through v4.6 in the same session (v4.4 material-removal display, v4.5 left browser tree, v4.6 two Operations views) (Undo/Redo and Design History split, macOS system menu, Windows in-window menu): header, revision note, Sections 2.1, 3, 4.2, 4.3, 4.4, 5.2, 5.5, 6.1, 7.1, 7.2, 7.3, 8.4, 8.5, 8.6, 8.7, 9.1, 11.1, 11.3, 12, 13, and the arc notes in 14.4.
* Decisions D-5 (superseded for the emitter), D-6 (superseded by D-36), D-22 (presets renamed), D-32 (superseded by D-34 and D-35), D-29 to D-39 added. OD-16 re-timed. OD-18 added.

**Not changed**
* No Rust or Vue code. The arc emitter still splits (`tpc-post`), and `presets/`-based code still exists. Both must change in M1.

**Open**
* Owner to confirm the stage split (managers S1, workholding S2).
* OD-18 closed by the owner (2026-12-12): material-removal display is wanted, built in S2 (v4.4, D-36, which supersedes D-6). Selecting an operation shows its toolpath in S1.
* Architect's call to confirm: `userDefaults.json` as a JSON file, not the macOS preferences system. Design History is saved in `project.json` (owner direction, v4.3).
* Machine values (`travel_mm`, `home_mm`, `spindle_nose`) need measuring on the mill.
* Not done: an independent review of v4.1. Nothing committed or pushed.

---

## Entry 12 — 2026-12-12

**Summary:** The project is now a standalone CAM app for the owner's mill. The SolidCraft companion design is withdrawn. Spec v4.0 records the new direction: a `.tpc` container, a model-update command with coordinate checks, complete G0 and M6 output, and an in-app MCP server. No code was changed.

**Direction (owner, this session)**
* Standalone application for one user, a hobby machinist. Milling only for version one (the CNC mill). Lathe, router, and plasma are not in this version.
* Input is a STEP file from any CAD application, starting with Fusion. Opening a `.step` is the first action.
* The output is never restricted. G0 rapids and M6 tool changes are emitted in full. The Fusion personal-licence limit on those codes is the reason for this requirement, and it is not written into the spec (CLAUDE.md).
* A model update re-imports a changed STEP and invalidates the operations whose picks no longer match. The owner chose the coordinate check (Option A) over feature matching and invalidate-all.

**Changed**
* `Project Specification.md` is v4.0. A revision note sets out the new direction.
* Sections 1, 2, 3, 4.4, 4.5, 5.1, 6, 7.1, 8.1, 9, 11, and 12 are updated. Section 4.6 (model update) is new.
* SolidCraft items are withdrawn or superseded in Section 13 and 14: OD-3, OD-8, OD-9 withdrawn; D-8 and D-16 superseded by D-24 and D-25.
* New decisions D-24 to D-28. Their sources are recorded in the table.
* M1 now includes the container, STEP import of AP214 and AP242, and the model-update command. A new M1.5 covers the MCP server.

**Checked in the code (read only)**
* Geometry is stored as coordinates: `Geometry.outline` and `points` (`tpc-core/src/project.rs`). `face_name` is reserved and unused.
* The project file is `project.tpc.json`. The M1 code still reads it.

**Not changed**
* No Rust or Vue code. The container, model update, `face_name` removal, and the CSS file rename are still to do.
* The Section 8 UI layout is unchanged. The UI design is the next task.

**Open**
* Not verified: the mill runs the Centroid CNC12 controller. The spec assumes it (OD-2).
* Assumed: the owner has no real projects in the old `project.tpc.json` form. Confirm before M1 closes.
* Owner to review: the MCP placement after M1 (D-28), and proposals-only setup automation (Section 9.4). Both are my calls.
* Not done: an independent review of the v4.0 text. The F5 AP214 fixture is not yet in `tpc/testdata/`.
* Nothing committed or pushed.

---

## Entry 11 — 2026-12-11

**Summary:** Closed the open question on the `per_axis` clearance hop: it stays. The safest choice is to travel in XY at clearance height (25 mm), not at retract (5 mm). The spec records this under D-18.

**Reasoning**
* The Centroid G0 note (GandMcodes, G28) says Z moves first when going up. A loop start at retract is reached from cut depth by going up, so the control would raise to 5 and then travel in XY at 5 mm above the stock top.
* The clearance hop travels in XY at 25 mm. Fixtures, clamps, and holders are not in the project, so the higher travel height is the safer margin.
* The emitter never sends a combined XY and Z move, so the hop does not depend on the controller's order.

**Changed**
* Spec D-18: the closure note.

**Open**
* Golden review: owner-reviewed by a non-expert only (11.2).
* Not verified: the Tauri app run and the `npm`/Vue build.
* Nothing committed.

---

## Entry 10 — 2026-12-11

**Summary:** A Z-only rapid is now one move under `per_axis`, following the Centroid G0 convention. The F1 golden is updated to match. Spec v3.11 records the change as D-23. The golden comparison and all Rust tests pass.

**Convention used**
* Centroid's G0 description and the G28 note (`GandMcodes.md`) say Z moves separately: Z up first, then XY, then Z down last.
* The CNC12 mill manual (10.7.1) says a rapid with a higher Z is raised first, then moved in XY, and a lower Z is moved in XY first, then plunged.
* A move with no XY change has nothing to clear, so it is one Z move.

**Changed**
* `tpc-post` emitter: a `per_axis` rapid with no XY change emits one Z move. A rapid that changes XY keeps the three-move sequence. New test `per_axis_z_only_rapid_is_one_move`.
* Golden (`F1-golden.nc`): the OP02 level change (same XY) is one `G0 Z5.000`. Its earlier two-move form is removed.
* Spec: 7.1, the v3.11 revision note, and D-23 (the decided list). F1.md rapid rule.

**Verified**
* `cargo test --workspace`: `tpc-core` 42, `tpc-geom` 10, `tpc-post` 2 unit, `golden_f1` 2. All pass.

**Open**
* Under `per_axis`, a loop start at retract is still lifted to clearance first (D-18). The manual's order (Z up first) would let a single rapid do that. Keep the clearance hop as a conservative choice, or switch to the controller's order? Owner to decide.
* Golden review: owner-reviewed by a non-expert only (11.2).
* Not verified: the Tauri app run and the `npm`/Vue build.
* Nothing committed or pushed.

---

## Entry 9 — 2026-12-11

**Summary:** Fixed the two planner defects found by the F1 golden comparison. `f1_matches_golden` now passes. The planner no longer emits a redundant retract before each XY rapid, and no longer emits M9 before M6 (D-17).

**Fixed (`tpc-core::plan`)**
* Redundant retract: the planner no longer emits a separate retract move before each loop's XY rapid. The rapid goes straight to the loop start at retract height. With `per_axis`, the emitter lifts to clearance first (spec 7.1). With `linear`, the planner emits the Z lift to retract first, so a diagonal G0 never runs low over the part. The loop end stays at cut depth. The last loop before a tool change or program end still goes to clearance.
* M9 before M6: the tool-group start no longer emits `CoolantOff`. M6 stops coolant, and coolant is re-issued after the tool change (D-17).

**Tests**
* `tpc-core`: 42 pass (2 new). `no_coolant_off_before_tool_change` checks that only the program-end M9 is emitted. `linear_mode_lifts_before_any_xy_rapid` checks that no XY rapid starts from a cut in `linear` mode. The linear test fails when the lift is disabled, and passes when restored.
* `tpc-geom`: 10 pass. `tpc-post`: 1 unit pass, 2 golden pass (`f1_plan_has_expected_structure`, `f1_matches_golden`).

**Open**
* Spec question (unchanged): under the literal per_axis rule, a Z-only rapid with no XY change becomes two moves (Z 25, then Z target). The golden follows the rule as written. Owner to confirm.
* Golden review: owner-reviewed by a non-expert only (11.2).
* Not verified: the Tauri app run and the `npm`/Vue build after these changes. `src-tauri` is a workspace member, so `cargo test --workspace` compiled it. It calls only `plan()`, whose signature is unchanged.
* Nothing committed or pushed.

---

## Entry 8 — 2026-12-11

**Summary:** Regenerated the F1 golden by hand from `F1.md` and spec 7.1, with the crescent loops (D-21), no M9 before M6 (D-17), and per-axis rapids (D-18). The golden is not copied from planner output. The live golden test still fails on two planner defects, which are not yet fixed.

**Golden (`tpc/testdata/f1/F1-golden.nc`)**
* One rapid per move, expanded as Z to clearance, XY at clearance, Z to target. Steps that do not change an axis are omitted.
* Crescent loops for level 1 at each depth, written from the geometry in `F1.md`. Order per level: outer, island, crescent left, crescent right.
* OP03 (G81) and OP04 (G83) split; no M9 before the drill's M6.

**Verified**
* A scratch copy of the planner output with the two defects below removed matches the golden segment for segment (temporary comparison, deleted).
* `f1_plan_has_expected_structure` passes. `f1_matches_golden` fails on the live planner output at segment 5 (output 116 segments, golden 98).

**Planner defects (not fixed; see spec 11.2)**
* The planner emits a retract move (`G0 Z5`) before each clearance move. Every XY rapid is preceded by a redundant up-and-down pair: 18 lines in F1.
* The planner emits `M9` before `T2 M6`. D-17 rules this out.

**Open**
* Fix the two planner defects, or decide otherwise. Both are planner changes, so they wait for the owner's go-ahead.
* Spec question: under the literal per_axis rule, a Z-only rapid (for example, Z −2 to retract 5 with no XY change) becomes two moves (Z 25, then Z 5). The golden follows the rule as written. Owner to confirm.
* Golden review: owner-reviewed by a non-expert only (11.2). A CNC-experienced review is still needed.
* Nothing committed or pushed.

---

## Entry 7 — 2026-12-11

**Summary:** Reworked the M1 code to spec Section 4.4: operations carry a `strategy` block with declared parameters, four-layer defaults, validation, and unknown-key preservation at every level. F1 is now one G81 and one G83 operation (OP03, OP04). The code is not committed. The golden test still fails, as expected, and the operation dialog is not started.

**Built (uncommitted, `tpc/`)**
* `tpc-core::strategy`: parameter declarations for `contour`, `pocket.contour_parallel`, and `drill.cycle`, grouped as in 4.4. Named rules (`stockTop`, `stockTop + 5`, `toolDiameter`, `0.4 * toolDiameter`). Visibility, ranges, enums. Layer fill (project defaults, then preset, then built-in), validation, unknown-key reporting, and a typed `OpSettings` view for the planner.
* `tpc-core::project`: `strategy` block on each operation, `tools` and `machine` snapshots, `new_operation` (resolves and validates through the layers), and `load_project` checks for strategy id, profile allow-list, and schema version. A newer or older `schemaVersion` is refused.
* `tpc-core::userdir`: `load_preset` reads `presets/<id>.json`. The app does not call it yet.
* `tpc-core::plan`: reads the typed settings. Lead-in other than `none` is rejected in M1.
* `tpc-core::profile`: `allowed_strategies` (defaults to the S1 set).
* `tpc/testdata/f1/project.tpc.json`: converted to the 4.4 and 4.5 shape. OP03 is G81 at (−26, 0), OP04 is G83 peck 2 at (26, 0), both on tool 2.
* `tpc/testdata/f1/F1.md`: OP03 and OP04 split to match. The tool table and the tool-change note are updated.

**Verified**
* `cargo build --workspace`: clean.
* `cargo test --workspace`: `tpc-core` 40 pass. `tpc-geom` 10 pass. `tpc-post` unit 1 pass. `golden_f1`: `f1_plan_has_expected_structure` pass. `f1_matches_golden` FAIL at segment 6 (116 planner segments against 57 in the golden). This is the expected difference from D-17, D-18 and D-21.

**Not verified**
* The app binary and the `npm`/Vue build were not run after this rework.
* Window restore and save-on-close are still unverified.
* The app reads its startup errors from the terminal only.

**Decided**
* None new. The split of F1 OP03 into two operations follows from the one-`cycle`-per-operation rule in 4.4. Both operations share tool 2, so there is still one tool change.

**Open**
* Regenerate `F1-golden.nc`: per-axis rapids, no M9 before M6, and hand-written crescent blocks from `F1.md`.
* Operation dialog (8.4), preset writing (S2), and the startup error dialog.
* Migrations: a lower `schemaVersion` is refused until one exists.
* `.gitignore`: whether to remove the `Claude.md` line. It matches the tracked `CLAUDE.md` on this case-insensitive setup.
* Commit: waiting for the owner's go-ahead. Nothing committed or pushed.
* M2 not started.

---

## Entry 6 — 2026-12-11

**Summary:** Owner chose persistence option A (CAM data stays in `project.tpc.json` beside the part). Drafted spec v3.8 for the operation model: strategy parameters declared per strategy, dialogs generated from those declarations, four-layer defaults, and unknown keys preserved. The M1 code is not reworked and is not committed.

**Decided**
* D-16: `project.tpc.json` beside the part is the only store for CAM data. No SolidCraft `.sc` plugin route.

**Spec v3.8 (draft)**
* Section 4.4: operations carry a `strategy` block (id, schemaVersion, parameters). Parameter declarations, types, named rules, visibility, and the S1 strategy and group tables.
* Section 4.4: defaults from four layers (built-in, user preset, project defaults, operation). Each operation stores its resolved values.
* Section 4.4: unknown keys are preserved on save. A higher `schemaVersion` is rejected. A bad value is rejected on load.
* Section 4.5: example updated to the new shape. Stock top is now 10 mm, so the 15 mm retract is at or above it (D-3). The v3.7 example had a retract below its stock top.
* Sections 6.1, 6.2, 7.2, 8.4, 11.1 (F3), 11.2, 11.3, 12: updated to match.
* Section 11.2: the golden is recorded as owner-reviewed by a non-expert, not expert-validated.

**Decided by the architect (owner may override)**
* D-17: M6 stops the spindle and coolant (GandMcodes §M06). No separate M9 before M6. Spindle and coolant are re-issued after M6. Raised by the owner: the golden's M9 before M6 is redundant.
* D-18: the CNC12 profile uses `per_axis` rapids. The G28 note in GandMcodes says the control moves Z separately (Z up first, Z down last). The emitter does not rely on that order. The F1 golden's single-move rapids change to match.
* D-19: operation model (OD-12 proposal), with ranges as initial values.
* D-20: S1 pocketing is contour-parallel only. Adaptive and trochoidal clearing come in S2 (OD-13 proposal).

* Spec v3.10, owner direction (D-22): the tool library, machine profiles, presets, UI settings, and the future workholding library live in the OS user folder. macOS `~/Library/Application Support/ToolpathCraft/`, Windows `%APPDATA%\ToolpathCraft\` (unverified). A project keeps snapshots of the tools and machine profile it uses. The folder name is set explicitly: Tauri's default app data path uses the bundle identifier `app.tpc.desktop` (checked in the Tauri 2.13 source, not tested).
* "Scope" in the wishlist entries meant which content a library holds and whom it serves. Now open as OD-16 (workholding) and OD-17 (MCP server).
* M1 rework, part 1 (uncommitted): `tpc-core::userdir` resolves the user folder (`TPC_USER_DIR` overrides it), seeds the CNC12 profile and an empty tool library, and loads profiles, the library, settings, and UI state. `Project` now carries `tools` and `machine` copies, and `load_project` reads only the project file. The app host loads the user folder at startup and restores and saves the window rectangle. The F1 project was converted to the snapshot shape, and the profile now uses `per_axis` (D-18). Tests: `tpc-core` 21 pass. The golden fails on the expected per-axis split, not on a new fault.
* `.gitignore` expanded: OS files (`Thumbs.db`, `desktop.ini`, `._*`), editor folders, root `target/`, npm and Vite logs, `*.local`, secrets (`.env*`, `*.pem`, `*.key`, `credentials.json`, `.claude/settings.local.json`), and `*.tmp`. Your `WishList.md` and `Claude.md` lines are kept.
* Not verified: window restore and save-on-close (the app started, but no window was moved or closed). Startup errors show only in the terminal.
* Not done in M1 rework: the strategy model and unknown-key preservation in the project (Section 4.4), and the operation dialog. The F1 testdata `profiles/` folder was deleted on the owner's confirmation. The shipped profile is `tpc/resources/profiles/centroid-cnc12.json`. The F1 `tool-library.json` is kept as the source for the snapshot test.
* Spec v3.9: the four wishlist items are placed in the sections they belong to, marked "wish, unscheduled": rest machining (5.2), workholding library (5.5), UI settings and menus (8.5), MCP server (9.4). `WishList.md` is left in place.
* D-21 (resolves OD-14, architect's decision on the owner's instruction): the F1 crescent loops are kept and cut. A stdlib coverage check (`/tmp/od14/check.py`, scratch) shows the golden's loops leave 4.44 mm² of inner slivers per level, and 0.00 mm² once the crescents are added. The narrow-loop reject is removed. Self-intersection stays a reject. Sharp-corner residual (about 7.7 mm² per level) becomes a warning.
* `F1.md` corrected: level 1 is not empty. Its crescents are narrower than the tool, with a maximum radial width of 2.24 mm at the rectangle corners.

**Open (owner to decide)**
* None from OD-14. The corner residual warning and the golden regeneration are the next implementation steps under D-21, D-17 and D-18.

**Not done**
* M1 code in `tpc/` is unchanged and uncommitted. It has fixed operation fields and drops unknown keys. It needs rework to Sections 4.4 and 4.5 before any commit.
* The F1 profile (`g0_interpolation: linear`) and the golden (separate M9 before M6, single-move rapids, no crescent blocks) need changing under D-17, D-18 and D-21. The golden is not regenerated yet. Its crescent blocks are to be written by hand from `F1.md`.
* No commit or push.
* M2 has not started.

---

## Entry 5 — 2026-12-11

**Summary:** Built M1 (Stage 1) except its exit test. The F1 program now comes out of the project file, through the planner, the emitter, and the Centroid Rhai dialect. It matches the hand-written golden segment for segment, except for four pocket loops that the golden does not have. M1 exit is not met until the owner decides three points below. M2 has not started.

**Built**
* `tpc-geom`: 2D offsets via `cavalier_contours` 0.7.0 (pinned). Pocket levels use boolean ops for islands. Contour offset.
* `tpc-core`: cutter-location IR and event stream. Tool library with validation (duplicate ids and numbers, numbers at least 1, inch conversion). Machine profile. Project file loader. Planner with the reject rules that apply to S1. Preview segments for the viewport.
* `tpc-post`: emitter with modal state, which writes only changed axes, and `per_axis` rapids (spec 7.1). Centroid dialect `centroid.rhai`, run by Rhai 1.27.0.
* `tpc-app`: `get_f1_gcode` and `get_f1_toolpaths`. The F1 project is read from `testdata/f1` (a development path; no file picker yet).
* Viewport: toolpath lines, G-code panel, and four checks (two tool changes, bounds, cut segments, rapid segments).
* `testdata/f1`: `project.tpc.json`, `tool-library.json`, `profiles/centroid-cnc12.json` (`g0_interpolation` set to `linear`, see below). Tool lengths other than diameter are placeholders and do not affect the output.

**Checks**
* `cargo test --workspace`: 23 pass. Planner reject tests (12), offset tests (2), per-axis rapid test (1), tool and geometry tests, and the F1 structure test. One fails: `f1_matches_golden`.
* `f1_matches_golden`: the output matches the golden segment for segment up to segment 18. The difference is four crescent loops, two per level at Z-2 and Z-4 (32 segments). A scratch test with those blocks removed matched the golden exactly. The scratch test was deleted.
* `npm run build` (`vue-tsc` and Vite): pass.
* `tauri dev`: the window title reads "ToolpathCraft · M1 (F1)" and the status is PASS. Checked by screenshot.
* Not done: the Windows build check (OD-7) at M1 exit.

**Owner decisions needed**
1. **Narrow pocket loops.** F1.md says the next offset level is empty, using a 5.4 mm island offset. That arithmetic is wrong. Level 1 has the outer loop at 5.4 mm and the island at 8.4 mm radius, and they overlap. The result is two crescent loops per level, about 4.4 mm² of material per level that the golden leaves uncut. Spec 6.1 rejects loops narrower than one tool diameter, which would reject F1. The build keeps the loops (recommended: the tool can reach them). Options: keep the loops and regenerate the golden for those blocks; or drop narrow loops, as the golden does, and accept the residual. The spec and F1.md need a revision either way.
2. **Rapid form.** Spec 7.1 `per_axis` is the default. The golden writes single G0 moves, which only `linear` produces. The F1 profile is set to `linear` to match the golden. Confirm that choice, or change the golden.
3. **Coolant off before tool change.** The golden emits M9 before `T<n> M6`. The spec does not say so. The build does the same. Add it to spec 7.1 if confirmed.

**Open**
* Not committed. The M1 changes are unstaged in `tpc/`, with new crates `tpc-core` and `tpc-post`.
* The spec has no revision yet. Decision 1 changes spec 5.2 and 6.1.
* `meshCodec.ts` (M0) is no longer imported. Left in place pending confirmation.
* `WishList.md` at the repo root is untracked and is not part of this work.

## Entry 4 — 2026-12-11

**Summary:** Renamed the project from CraftCAM to ToolpathCraft, alias `tpc`, because the name CraftCAM was already in use. The folder, crates, project file, and Tauri identifier are renamed to match. The rebuild passes in the new location. Entries 1 to 3 keep the old name, as they were written.

**Rename**
* Display name: `ToolpathCraft`. Alias: `tpc`.
* Folder `craftcam/` → `tpc/`. Crates `craftcam-geom` → `tpc-geom` and `craftcam-app` → `tpc-app`, with Rust identifiers `tpc_geom`.
* Project file `project.craftcam.json` → `project.tpc.json` (spec only; not yet written by code). Tauri identifier `app.craftcam.desktop` → `app.tpc.desktop`.
* `.gitignore`, `CLAUDE.md`, the spec (now v3.6, with a revision note), the archive header, and the F1 golden comment are updated. `Scrapbook/` is unchanged.

**Checks**
* `cargo test -p tpc-geom`: 8 of 8 pass.
* `cargo build -p tpc-app` and `npm run build` (vue-tsc and Vite): pass.
* `tauri dev` window title reads `ToolpathCraft`, and the on-screen PASS panel passes all three checks. Confirmed by the owner and checked by screenshot.

**Open**
* Committed as `0cccbad` (rename). This entry's check results were added afterwards and are not yet committed.
* The `Scrapbook/LinuxCncToolTableProvider.rs` sample still says "Generated by CraftCAM". It is reference material and is not built, so it was left alone.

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
