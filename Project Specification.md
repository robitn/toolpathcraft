# ToolpathCraft — Technical Specification (v5.02)

> **Status:** Active. Standalone CAM application for a single user. Replaces the Fusion-based design (archived in `archive/Project Specification - Fusion Archive (v2.2).md`).
> **Project name:** `ToolpathCraft` (alias `tpc`)
> **Geometry input:** STEP files from any CAD application (AP214, AP242). No CAD companion or live link.
> **Target stack:** Tauri v2 + Rust + Vue 3 (TypeScript / Pinia) + Three.js
> **Current focus:** milling. Lathe turning is deferred (OD-10).
> **Decisions:** Section 13. Open items are listed in Section 13.1.

## Contents

1. [Strategic Pivot & Rationale](#1-strategic-pivot--rationale)
2. [Scope & Delivery Stages](#2-scope--delivery-stages)
3. [Repository & Cargo Workspace](#3-repository--cargo-workspace)
4. [Core Contracts (`tpc-core`)](#4-core-contracts-tpc-core)
5. [Geometry, Toolpaths & Motion (`tpc-geom`, `tpc-sim`)](#5-geometry-toolpaths--motion-tpc-geom-tpc-sim)
6. [Ingest Validation, Rejects & Warnings](#6-ingest-validation-rejects--warnings)
7. [Post-Processing & G-code (`tpc-post`)](#7-post-processing--g-code-tpc-post)
8. [Data Flow & Frontend](#8-data-flow--frontend)
9. [Platform & Input](#9-platform--input)
10. [Out of Scope](#10-out-of-scope)
11. [Testing & Acceptance](#11-testing--acceptance)
12. [Implementation Milestones](#12-implementation-milestones)
13. [Open Decisions](#13-open-decisions)
14. [Resolution Record (2026-12-11)](#14-resolution-record-2026-12-11)
15. [Parked Idea: Tool-Setup Sync (OD-11, not scheduled)](#15-parked-idea-tool-setup-sync-od-11-not-scheduled)

**Revision notes (v5.02, 2026-12-20):**
- **Facing lifts to retract too (5.6, D-94 amended, D-98).** Owner direction, 2026-12-20. Between passes (and at a zig-zag link that lifts) the tool lifts to the retract height, crosses and drops to the feed height, as Adaptive, Slot and Bore do (v5.01). The approach after a tool change still crosses at clearance. The facing help text, which already said retract, now matches the code.

**Revision notes (v5.01, 2026-12-20):**
- **Several bores per operation (5.9, D-97 amended).** Owner direction, 2026-12-20. A bore is now a drill-style point with a hole radius (`points[].radius`, absent for a drill point), so one operation bores every picked hole, one after the other, each cut in full (all levels) before the next. This is the design as first presented, and it supersedes the v5.00 scope decision (a circular outline, one bore per operation). Clicking a hole's wall adds the hole; clicking it again removes it. As for drills, the holes of one operation share one bottom. The model check (4.6) compares each point's centre and radius with a circular edge of the model. The MCP `set_geometry` takes `[x, y, radius]` points for a bore.
- **Retract height inside Adaptive, Slot and Bore (5.7, 5.8, 5.9, D-98).** Owner direction, 2026-12-20: the tool lifts to the retract height (`heights.retract`, stock top + 5 mm by default), not to clearance, between chains, between loops, between bore levels and between bores. The approach after a tool change stays at clearance until the tool is over the cut, then drops to the feed height; clearance is still where the tool goes at the end of an operation when the next operation changes tool. Facing follows in v5.02. Retract is user-set and must stay at or above the stock top (D-3): it must also clear any clamp the tool crosses over.

**Revision notes (v5.00, 2026-12-20):**
- **Bore is built (5.9, D-97).** Owner direction, 2026-12-20: a Bore strategy for the large hole in a part, picked the way a drill hole is picked, with a helix into the material at each stepdown, then a spiral out to the wall. The strategy `bore.spiral` (a new Bore ribbon button in the Drill section) takes a hole's cylindrical wall as its geometry. The wall gives the centre, the radius and the bottom (a blind hole's floor, or a through hole's model bottom, as D-81 does for a drill), and the depth is adjusted with the existing Bottom offset from floor. Owner decision: the wall pick covers blind and through bores.
- **Scope decision: one bore per operation (superseded by v5.01).** The design as presented stored a radius on each drill point so one operation could bore several holes. The built version stores the bore as a circular outline, two vertices each a half-turn arc (bulge 1), in the operation's `outline`, like a pocket. That reuses the pocket depth and stock rules and needs no change to the project file format; several bores are several operations. Picking a second hole replaces the first.
- **Model check (4.6).** A bore's outline is not checked vertex by vertex against model edge points (check 2): its two vertices are on a circle and may fall between the edge's sample points. It is checked as a circle: its centre and radius must match a circular edge of the model within 0.01 mm.
- **Known limits.** The spiral is a polyline (about 180 points a turn), the wall circle is two arcs. The whole disc is milled away, so a through bore leaves no slug; milling it all is slower than cutting a ring, which a later option could do.

**Revision notes (v4.99, 2026-12-20):**
- **Trochoidal slot reaches the slot ends with a smaller tool (5.8).** Owner report: with a smaller mill the entry and loops stopped about one slot width short of the end, so the wall pass took a near full-width cut there. Cause: near a flat end the isolines of the distance field are arcs round the seed corner, and the end-trim dropped them until they spanned the slot. The station line is now carried on, straight, at both ends (re-centred across the slot on the roomiest point) while a loop of at least 0.85 of the end reach still fits. The helix goes at the first station, so it now sits at the slot's end.

**Revision notes (v4.98, 2026-12-20):**
- **Trochoidal slot is built (5.8, D-96).** Owner direction, 2026-12-20: trochoidal next, after adaptive. The strategy `slot.trochoidal` (a new Slot ribbon button in the 3D section) takes the slot's floor face as its geometry, as a pocket does, and clears it with circular loops that advance along the slot, then the exact wall loops. Owner choices: geometry from the slot floor face; circular loops where the advance per loop sets the load; a helix into the first roomy loop and a wall pass at the end.
- **Engine (5.8).** `trochoid.rs` shares the adaptive raster and distance field (`adaptive.rs` now exposes `Grid`, `Raster`, `finish` and `Clear`). Stations are isolines of the distance field from one end of the slot; each loop's radius is the clear distance to the wall at the station less a small gap. A region wider than 3 tool diameters across the loops is refused ("use Adaptive"); a hairline region is refused ("too narrow"); an open outline is refused in the planner.
- **Measured.** 40 x 8 mm slot, 6 mm tool, advance 0.6 mm: median arc engagement 0.604 mm (equal to the advance), 95th percentile 1.69 mm, peak 1.83 mm where a loop meets a wall. Only the four corners a round tool cannot reach are left.
- **Known limits.** Loop sides at the walls run up to about three times the advance. A branched slot gets one slot path (the rest is left to the wall pass). Flat slot ends are left to the wall pass. No chip-thinning feed boost, no arc fitting (the loops are 32-point polylines), and every chain lifts to retract (D-98).

**Revision notes (v4.97, 2026-12-20):**
- **Adaptive pocket is built (5.7, D-95).** Owner direction, 2026-12-20: adaptive next; wall-following adaptive pocket, helical entry, lift to clearance between cuts; trochoidal slotting is a later, separate strategy. The strategy `pocket.adaptive` takes a pocket's geometry (floor pick, islands with tops, open outline) and depth rules, and clears each level with rings of a constant radial engagement. D-20 said adaptive needs the S2 stock model; it does not for a pocket, because every level is cleared whole and the engine keeps its own raster of the level. D-20 is superseded for this strategy; the S2 stock model is still needed for engagement along a path that starts in partly cut stock. The Adaptive ribbon button, the card (Passes with Optimal load, and a new Entry tab) and the profile strategy list are enabled; a machine profile saved before adaptive existed also allows it.
- **How it clears (5.7).** The tool-centre region is rasterised; a distance field grows from the entry point; ring k is the contour of the field k engagements out. Each ring cuts a strip of about the optimal width, rings stop at the walls, and the exact wall and island loops (at the radial stock to leave) are cut last, so the finished wall does not depend on the raster. Measured on a 60 x 40 pocket with a 6 mm tool and 0.72 mm optimal load: median engagement 0.81 mm, 95th percentile 1.03 mm, peak 1.5 mm; the rings plus the wall loop clear everything but the four corners the round tool cannot reach.
- **Known limits.** Rings near the entry hole and where two fronts meet (behind an island, in a narrow strip) run above the optimal load, up to about twice it. There is no chip-thinning feed boost and no corner slowing yet. A pocket narrower than the helix plunges at its roomiest point instead. Trochoidal slots, "stay at depth inside cleared ground" links, and arc fitting of the ring polylines are not built.

**Revision notes (v4.96, 2026-12-20):**
- **Facing is built (5.6, D-94).** Owner direction, 2026-12-20: face milling first, then adaptive. The strategy `face.parallel` cuts the whole stock top with parallel passes: one way (every pass climb, or every pass conventional) or zig-zag, along the long side, the short side or an angle. Passes are spaced evenly from the stepover, so the last is not a strip, and the first engages one stepover of material, not a full slot. Every plunge, turn and lift is outside the stock (tool radius plus an edge clearance), so no ramp is needed. The depth is a picked top face (Z plus offset) or, with no pick, a skim below the top; stepdown levels as for a pocket. Between one-way passes the tool lifts to retract height (v5.02; clearance until then), crosses, and rapids down to the feed height (outside the stock, so it is safe), then plunges at the plunge feed. A new tool type `face_mill` (flat endmills also face; a face mill cannot cut a pocket or contour). The Facing ribbon button, card and top-face pick are enabled. The "Moves outside stock" question raised after D-93 does not arise here, because facing has no air stretch in a ring.
- **Strategy and tool rules (4.4, 4.3).** `tool_fits` in `strategy.rs` decides which tools an operation takes (drill takes a drill, pocket and contour a flat or ball endmill, facing a flat endmill or a face mill); the card lists only those. A machine profile saved before facing existed lists the three original strategies, and it also allows `face.parallel` (`MachineProfile::allows_strategy`).
- Adaptive clearing followed facing (5.7, D-95, v4.97).

**Revision notes (v4.95, 2026-12-20):**
- **An operation's path no longer goes missing after OK on a cleared card (8.2, 8.4).** Owner report, 2026-12-20: after a Contour Floor clear card was cleared, re-picked and OK'd, the path did not draw until the item was moved in the browser. Cause: a cleared card holds its operation's path back, OK applies the edit while the hold is still on, so the refresh skips that operation, and nothing asks again when the card closes. Fix: the toolpath store reads the path when the hold ends (`toolpaths.ts`). Reproduced and checked in the app on F1-d81 (OP05: Clear, floor re-pick, OK; before, the path was missing and the playback bar said "loading"; after, it draws at once).
- **The open-outline clear now loops the whole way round an island, at any stepover or stock allowance (5.2, D-93).** Owner report, 2026-12-20: the path does not loop all the way round to remove all the material; reproduced with radial stock to leave 0.2 mm (0.1 passed). Two causes in the D-92 clear. (1) Level k was the stock-edge ring stepped in by k x stepover, minus the island ring grown by the same. When the two met, the boolean pinched them into C-shaped pieces (radial 0.2 on F1-d81 OP05: the boss ring at y = 20.6 coincides with the stepped-in stock ring), or dropped the level entirely, and the island ring of that level lost stretches that still cut stock. A sweep over tool diameters 3 to 16 mm, stepovers 0.2 to 1.0 x diameter and radial 0 to 0.5 found uncut stock in 16 of 96 combinations (6.35 mm at 5.08, 10 mm at 6, 12.7 mm at 7.62 among them); the default stepover (0.4 x diameter) with no allowance passed. (2) `touches_stock` tested vertices only, so a large arc bulging into a stock corner with both ends outside the stock was dropped as air. Fix (D-93): with an island standing, the clear is the island's own offset rings, kept whole, until a ring is a tool radius past the farthest stock point; `touches_stock` now tests the chords and arcs. Checked: 280-combination sweep (8 diameters x 7 stepovers x 5 allowances x 2 depths) with no uncut stock and no gouge; two new regression tests that fail on the old planner and pass now; checked in the app on F1-d81 OP05 at radial 0.2 (full loops, no C pieces). Trade-off: rings the stock edge no longer clips are cut as whole loops, so part of an outer ring may run in air (the default case plans about 750 segments against about 470 before).

**Revision notes (v4.94, 2026-12-20):**
- **The viewport draws the cutter at the cursor (8.9, 8.2).** Owner request, 2026-12-20, then two corrections the same day. The cutter is drawn at the playback cursor, the toolpath point, from the tool tip up, in two translucent sections: the flutes (tool diameter, flute length) and the shank above them (shank diameter, up to the overall length). If the flute length is 0 or past the overall length, the whole length is drawn as flutes, and a shank diameter of 0 falls back to the tool diameter. Ball ends, shoulder (neck) length, and the holder are not drawn. Which tool: while an operation card is open, the card's tool, staged choice included, so it follows the card before OK. With no card open, the selected operation's saved tool, so playback shows it. It is hidden when there is no cursor, when the toolpath display is off, and when the tool has no size. It has depth testing and depth writes off and renders last, so it shows over the part and the toolpaths; flutes opacity 0.3, shank 0.15. The playback cursor sphere stays. The shape comes from the tool through `ToolStatus` (the operation's saved tool) and `ToolChoice` (the card's choices): `flute_length`, `shank_diameter`, `overall_length`. Checked by type check and the Rust test suite, and in the running app on a scratch project (TPC_SandBucket/cylinder-check.tpc): with no card open the selected operation shows its tool; staging the 12.7 mm endmill widens it and staging the 3.3 mm drill shows the 6 mm shank over the thin flutes; Cancel returns it to the saved tool. Its size was not measured against the tool.
- **A wide endmill loops all the way round an island near the stock edge (5.2, D-92).** Owner report, 2026-12-20: a 12.7 mm endmill did not loop all the way around. On F_testblock's surround (a 5 mm band between the 40 x 30 boss and the stock edge) the boss ring, 6.35 mm off the boss, reaches 1.35 mm past the stock edge, and the open-outline clear was bounded by the stock edge, so that ring was clipped to two C-shaped pieces and the band was left uncut. Now an open outline's clear may run a tool radius past the stock edge, where the tool is in air. The rings start there and step in, and a loop that stays a full radius outside the stock cuts nothing and is dropped. The radial stock allowance no longer shifts the open stock edge, only islands and walls. The test is a coverage and gouge check on F_testblock for 6 mm and for 12.7 mm (every stock point outside the boss within a tool radius of the path, no path point nearer the boss than a tool radius).
- **D-91 changed: a warning, not a reset (8.4).** Owner preference, 2026-12-20. Switching Outside profile and Floor clear keeps the Bottom offset. The Geometry tab warns when the offset is not zero ("the cut ends n mm below the picked Z") in the warning colour, beside "Cuts down to Z n".

**Revision notes (v4.92, 2026-12-20):**
- **The card shows where the cut ends, and a pick switch drops the Bottom offset (8.4, D-91).** Owner report, 2026-12-20: contour OP04 cut to Z -8 on a floor at Z -4. It was an edge-pick contour with Bottom offset -4 (cut 4 mm below the edge loop at Z 0). Switched to Floor clear with the floor at Z -4, the offset carried over: -4 + -4 = -8. The Geometry tab now says "Cuts down to Z n" (picked Z plus offset, live as the offset is staged), and switching Outside profile and Floor clear stages a reset of the Bottom offset.

**Revision notes (v4.91, 2026-12-20):**
- **A tool change carries the diameter-based fields with it (8.4, D-90).** Owner report, 2026-12-20: changing an operation's tool to another diameter did not change its passes. Checked on the running app: the tool changed and the path moved by the new radius, but Stepover and Stepdown kept the values stamped from the old tool (2.54 and 2.1167 from a 6.35 mm tool, left on a 6 mm tool), so the ring spacing did not follow. Fields whose default comes from the tool diameter (stepover, stepdown, lead-in length, peck) now take the new tool's default when the stored value is still the old tool's default. A value the user set stays. Also: the MCP `set_geometry` tool takes `pick`, `islandTops` and `outlineOpen` (D-89), and Clear and Clear islands on the Geometry tab hide the operation's stored toolpath until OK or Cancel.

**Revision notes (v4.90, 2026-12-20):**
- **Floor clear: holes are voids, and an open outline runs to the stock edge (8.4, 5.2, D-89).** Owner report, 2026-12-20, from a screenshot of the F_testblock surround at Z -4: the clear avoided the two drill holes and did not reach the stock perimeter. Amends D-88. (1) An inner loop of a floor face with no material above the floor inside it is a hole, a void: it is not an island, and the tool passes over it. (2) A floor pick whose outline has no raised wall on it is open: no face above the floor lies on the outline. The clear is then bounded by the stock footprint grown by the tool radius, so the stock edge is cut. A walled outline (a pocket wall) is the wall, as before. The flag is stored as `outlineOpen` (absent means walled). (3) A Pocket picked on an open outline clears the same way. Architect's calls, pending owner check in the running app: a mixed outline (some walls, some open) is treated as walled; the radial stock allowance still applies inward to an open boundary; a model update does not re-check `outlineOpen` or `islandTops`.

**Revision notes (v4.89, 2026-12-19):**
- **Contour pick modes (5.2, 8.4, D-88).** Owner direction, 2026-12-19, option A chosen by the owner. A contour takes one of two picks. (1) An edge loop on the bottom perimeter cuts the outside profile from the stock top to that loop's Z (`pick` = `edge`; a geometry with no `pick` plans as `edge`). (2) A floor face clears everything inside its outline down to the floor and keeps the islands standing (`pick` = `floor`). The floor pick is planned by the pocket's level planner. Each island stores its top Z (`islandTops`) and is avoided only at the levels below that top, so stock above a lower island is cut. (3) An edge-picked contour is refused when the model is wider above the bottom loop (overhang). D-81's contour rules and D-87 item (3) are amended. Architect's calls, pending owner check in the running app: the island top is the highest model surface inside the island's footprint; `islandTops` absent means full height, so existing files plan as before.
- **Contour roughing from the stock edge; pocket islands confirmed (8.4, 5.2, D-87).** Owner direction, 2026-12-19, after the F1 contour was cut inside a larger stock: the toolpath is inferred from the selected B-rep geometry, not one naive cut. (1) Roughing is opt-in: the contour's Passes tab has `roughing` (`none`, the default, or `stockEdge`), and `stepover` shows when it is `stockEdge`. With `stockEdge` and a stock box larger than the part, the contour gets roughing passes first. Level k is the stock edge inset by `tool radius + k × stepover` (the Passes tab's `stepover`), cut where it does not enter the part's finishing loop (the outline offset by `radialStockToLeave` plus the tool radius). The passes run from the outside edge inward, the finishing loop comes last, and both repeat at each `stepdown` level. A stock that is no larger than the part gives no rough passes. With `roughing` = `none` (the default), the contour is cut in its finishing loop only, so the F1 golden is unchanged. (2) A pocket on a floor with islands already keeps each island clear by the tool radius, cuts at `stepdown` levels, and steps by `stepover`; this is the existing pocket, not new. (3) Not done: a contour does not yet cut to reveal islands, and the rough pass that lies on the finishing loop repeats that cut once. Owner direction, 2026-12-19: roughing is opt-in, so the F1 golden stays as it is.
**Revision notes (v4.87, 2026-12-19):**
- **Setup card origin choices built (8.5, D-83).** Owner direction, 2026-12-19: the origin choices come before new operations. The card has a "Set from stock" choice: Top centre, four Top corners, Bottom centre, or four Bottom corners. A choice sets X, Y and Z once, from the setup's stored stock box; the fields stay editable until OK. Front is the lowest Y, back the highest, left the lowest X, right the highest. Not yet checked in the running app.
- **Bore operation (owner, 2026-12-19).** A bore is more like an inside contour than a drill: owner's reference screenshot is in Documents. Not scheduled; to be specified before it is built.

**Revision notes (v4.85, 2026-12-19):**
- **Golden spindle within the machine maximum (11.2, D-64).** Owner direction, 2026-12-19: the real spindle maximum is 3000 rpm, and the F1 golden spindle is changed to match. The pocket's S12000 becomes S3000 in `F1-golden.nc`, and `F1.md` says so. The drill's S2000 is within the maximum and is unchanged. The feeds are unchanged, so the cut-shape comparison (D-75) is unaffected; spindle speed is not part of it. The machine feed maximum (600 mm/min in the profile) is still a placeholder until a real machine is available.

**Revision notes (v4.84, 2026-12-19):**
- **MCP tool and preset tools (9.4, 4.3, D-62, D-64).** Owner direction, 2026-12-19: "Build the tool and preset tools." Three tools are added. `list_tools` gives the user's tool library, each tool's id, kind, `isDrill`, diameter, flutes and presets. `machine_limits` gives the project's maximum spindle speed and feed (null when the machine sets none). `set_operation_tool` sets an operation's tool and preset, as the card does: a drill for `drill.cycle` and a mill otherwise, with the preset one of the tool's (or `""` for the Default preset). A chosen preset stages its linked spindle and feed (D-61, D-62), so a stored speed does not stay in place of the preset's. The reply gives the linked `spindleRpm`, `feedXY` and `feedZ`. The client chooses the tool and the preset from the list, which holds the material; the server applies the linked rule and the machine caps.

**Revision notes (v4.83, 2026-12-19):**
- **MCP write paths are guarded (9.4).** An automated security review of the committed M1.5 server found that `post` and `save_project_as` could write any path and overwrite files. A write path must now be absolute, with no `..` and no symlink, and carry its file's extension. An existing file is replaced only when the call sets `overwrite`. Reads are not limited; a configured folder for reads and writes is open for the owner. Verified: the MCP and UI programs for the demo project are byte-identical.

**Revision notes (v4.82, 2026-12-19):**
- **MCP transport confirmed: stdio (D-86).** Owner direction, 2026-12-19: keep the stdio transport (`tpc-app --mcp`, a headless JSON-RPC 2.0 server). The in-window server is not built. D-86 is no longer pending.

**Revision notes (v4.81, 2026-12-19):**
- **M1.5 started: the MCP server is built (9.4, 12, D-86).** Owner direction, 2026-12-19: "start M1.5". The server is the app binary run with `--mcp`: JSON-RPC 2.0 over stdio, one message a line, no window. Its tools call the same command layer as the UI (`project_commands`), so a post is the UI's post. The tools are `state`, `open_project`, `import_step`, `save_project_as`, `add_setup`, `add_operation`, `set_geometry`, `set_parameter`, `preview_model_update` and `post`. Geometry is set by the client in the D-81 shape (outline and islands as `[x, y, bulge]` loops, the floor Z, drill points), so the server needs no viewport pick. Tool failures are results with `isError`. A test over the server matches an MCP-built pocket's program with the same project's program from the UI path, and the stdio binary was run end to end (import, pocket, post: 74 lines). The M1.5 exit is met by the test; the GUI was not driven for it.
- **Transport is an architect's call, pending owner confirmation (D-86).** The spec says "inside the app". The first build is a headless stdio mode of the same binary, not a server inside the running window. An in-window server would need an HTTP transport, a new dependency, and a live link to the open session. The owner may override.

**Revision notes (v4.80, 2026-12-19):**
- **M1b exited (Section 12).** Owner direction, 2026-12-19: M1b is marked exited. The exit conditions are on the record as listed in v4.78 and v4.79. The Windows build check stays outside the exit (D-76). M1.5 (MCP server) is next in Section 12, and it is not started until the owner asks.

**Revision notes (v4.79, 2026-12-19):**
- **Stepper mount sample: its horizontal holes are left out of S1; orienting a part in a setup is S3 (D-85).** Owner decision, 2026-12-19. The sample `z_axis_stepper_mount_ap214.step` has its bore and holes along Y. The drill pick accepts vertical cylinders only, so those holes are not drilled in S1. Orienting a part so such holes are vertical is S3 work, with rotated setups. This was the last open item of the M1b exit (Section 12).
- **M1b exit items on the record:** F1 end to end, with the golden feeds, passes D-75 (v4.78). Undo/Redo and Update model work in the UI. The Windows check is not part of the exit (D-76). The stepper mount question is closed by D-85.

**Revision notes (v4.78, 2026-12-19):**
- **F1 in the app meets the golden by D-75 (11.2, M1b exit).** The F1 scratch project, opened in the app, had its pocket and contour set to the golden feeds (plunge F400, cut F1200) and the drills at F150, then was posted. The posted file, `TPC_SandBucket/F1-golden-feeds.nc`, passes `f1_compare_posted_file` (cut shape matches). The same check on the earlier default-feed post fails on feed alone, which shows the feed is compared. Spindle speeds, the drill tool number and the repeated axis words are not part of the cut shape. The M1b exit's F1 item is met on this evidence; the stepper mount decision remains open.
- **Scrapbook folder moved out of the project folder by the owner (2026-12-19).** The M1b archive step is closed (Section 12).

**Revision notes (v4.77, 2026-12-19):**
- **Setups may share a WCS (D-84, amends D-66).** Owner correction, 2026-12-19: "All setups added to a project can share the same WCS." The unique-slot rule is removed from the setup add and edit checks and from the planner. The slot must still be G54 to G59. A new setup takes the first free slot, or G54 when all six are used. The program selects the slot and writes no offset; the operator sets the control's offset for a shared slot to the setup's origin before it runs. The owner confirmed this rationale: the program cannot read the control's offset table, and re-zeroing between part flips is normal CNC practice. Post comments that advise the operator are later work (not M1b). The Setup card's help text and refusal list are updated to match.

**Revision notes (v4.76, 2026-12-19):**
- **Setup from the ribbon opens its card; the origin triad (8.2, 8.5, D-66, D-83).** Owner direction, 2026-12-19: the ribbon Setup command adds "Setup n" and opens its Setup card at once. A setup added this way takes the Top Centre origin (D-83), the same as an import. While a setup's folder has keyboard focus, the viewport draws an X, Y, Z triad at that setup's origin in the model frame; the triad hides when the folder loses focus. The triad is a view aid only: it is not saved and not part of the program. The generic axes at the grid corner are unchanged.

**Revision notes (v4.75, 2026-12-19):**
- **Import default: the work zero at Top Centre of the stock (5.1, D-83).** Owner direction, 2026-12-19: a STEP import puts the work zero at the Top Centre of the stock, which is the middle of the stock in X and Y and its top in Z. Before this, the code put only Z at the stock top, and the spec and a code comment still said identity WCS; both are corrected. The Setup card will let the operator choose the origin: Top Centre, one of four Top Corners, or Bottom Centre or Bottom Corner. Those choices are not built. For M1b, the origin is Top Centre. A project saved before this (`StepperMount.tpc`, origin 0) keeps its stored origin, since its setup is not changed on open.

**Revision notes (v4.74, 2026-12-19):**
- **Move up and Move down in the row menu (8.2, 8.7).** The browser row menu moves an operation one place up or down within its setup. It sends the same undoable command as drag-to-reorder (`MoveOperation`, one undo step, label "Move operation"). The target is the neighbouring operation's program index. Move up is greyed for the first operation in a setup, and Move down for the last. Drag-to-reorder is not built yet.
- **Status:** the F1 check in the running app is complete for the cut shapes (D-75). The program is pocket, contour, G81, G83, as in the golden. Update model check 5 on a moved floor passes its F4 case in the app (`f4-d-shallow-bottom.step`: the two drills are flagged). A hole picked on a true through hole passes on the M0 block (hole bottom at the model bottom). The owner's stepper mount sample has through holes and a bore only along Y, which a Z-axis drill cannot reach: the pick refuses them ("that face is not a vertical hole"). Spindle speeds differ from the golden and are not part of the cut shape. Feeds differ too (F100/F300 against F400/F1200 for the project's defaults), and feed is part of the cut shape (D-75), so this app run does not yet meet D-75. The golden test (`golden_f1.rs`) on the F1 project is the check that passes.

**Revision notes (v4.73, 2026-12-19):**
- **Clear islands on the Geometry tab (8.4, D-82).** Owner direction, 2026-12-19, after the F1 check showed that an outside contour cannot be picked without the pocket. The top face's outline comes with the pocket as an inner loop, and the card could not remove that loop. The Geometry tab of a floor-picked operation has a Clear islands button. It drops the islands and keeps the outline and the floor. It is staged until OK, like the other picks. Clear still drops everything.
- **Status:** the F1 check in the running app is not complete. The contour is the open step; the posted pocket and drills match the golden's cut shapes, apart from the contour and the drill order.

**Revision notes (v4.72, 2026-12-19):**
- **Owner confirmations (D-62 to D-81, Section 12).** Owner direction, 2026-12-19: the architect's calls in D-62 to D-81 are confirmed as written. This includes D-81 (picks by face, the key names, zero default offsets, and the refusals of a face with no single outer boundary or a floor above the top), and the D-77, D-78 and D-79 calls. Wherever a note or a D entry says "pending owner confirmation", this note supersedes it. The stock origin at the stock top (4.4, 4.6) is confirmed too.
- **Stock open item closed (8.5, D-80).** The question of the stock (Setup card, ribbon Stock button, or a stock allowance) is closed by the two stock modes of D-80. The ribbon Stock button stays greyed until S2.
- **G-code line sync is deferred past M1b (8.2).** Owner direction, 2026-12-19. It is not built. The playback bar shows block numbers until a G-code view exists.
- **Edge-pick code removed (8.4, D-81).** The viewport's edge-pick helpers (`pick.ts`, `pick.test.ts`), the `get_model_edges` command and `EdgeView` are deleted. Face picking (D-81) replaces them. The `tpc-geom` model edges stay: the update check and the face picks use them.
- **Scrapbook mockup after M1b exit (Section 12).** Owner direction, 2026-12-19: archive it outside the repository, not remove it. It moves when the M1b exit passes.

**Revision notes (v4.71, 2026-12-18):**
- **Operation geometry is picked by face; depths start from the stock top or the model top, and the floor comes from the picked face (4.4, 4.5, 8.4, D-81).** Owner direction, 2026-12-18, after a survey of the operation card. A contour or pocket is picked by its floor face: the face's boundary is the outline, and its inner boundaries are islands. The top is the start point plus an offset, with the stock top as the default. The bottom is the picked face's model Z plus an offset, signed Z as stored now. The edge picks for outline and islands, and the floor-height rule of D-74 (2), are replaced for contour and pocket.
- **Stock to leave is split (4.4, 4.5, D-81).** `stockToLeave` is renamed `radialStockToLeave` (the sideways allowance). `axialStockToLeave` is new: the allowance left above the picked floor for a finishing pass.
- **Drill depth comes from the hole (4.4, 4.5, D-81).** A drill is picked by its hole face. The bottom is the hole's model bottom plus an offset: the bottom of a through hole, or the floor of a blind hole. The drill point angle is not used.
- **Old operations are replaced, not converted (D-81).** The owner will re-pick them.
- **Status:** the code for v4.71 is built (tpc-core, tpc-geom, the Tauri picks, the viewport and the operation card). Its Rust tests pass, and the TypeScript build passes. It is not yet checked in the running app. Architect's calls are listed in D-81.

**Revision notes (v4.70, 2026-12-18):**
- **The fixed size box is sized by width, depth and height, with a model position (8.5, D-80, amends v4.69).** Owner direction, 2026-12-18: adopt Fusion's width, depth and height with a model position, which is easier to grasp than min and max. Each axis has a size and a position on the model: Center, Min or Max, plus an offset from it. The box follows its position when the model is updated, and keeps its size. A fixed box in a file written before this change, which stores min and max alone, keeps the place it has: it is sized from its own place when the file is opened. Architect's calls, pending owner confirmation, are listed in D-80.

**Revision notes (v4.69, 2026-12-18):**
- **The Setup card's stock has two modes (8.5, 5.1, D-80).** Owner direction, 2026-12-18: "Fixed size box" is useful, and "Mode" allows a choice; two modes are enough. A relative size box is the model's bounding box plus the side, top and bottom offsets, rounded up to a step if set, and it follows the model when the model is updated. A fixed size box keeps the min and max it stores. The greyed "Stock offset (tbd)" row is replaced by the Mode choice. Architect's calls, pending owner confirmation, are listed in D-80.

**Revision notes (v4.68, 2026-12-18):**
- **Closing the window or quitting with unsaved edits asks to save (8.9, D-79, extends D-73).** Architect's call, pending owner confirmation. Closing the window (the title bar's close, or closing the last window) and Quit (Cmd+Q) hold the exit while the project has unsaved edits, and show the Save, Don't Save, or Cancel dialog of D-73, worded "before quitting". Save saves as Close does (Save As when there is no file). Don't Save quits without saving. Cancel keeps the app open. A project with no edits quits at once.

**Revision notes (v4.67, 2026-12-18):**
- **Post warns when the operations' clearance Z differs, and the user may proceed (4.4, 8.5, D-78).** Architect's call, pending owner confirmation. Post needs one clearance Z for the whole program (M1). Before Post, the app checks each operation's clearance against the program clearance: the highest standard clearance of the setups that hold operations, which is the stock top plus the profile's `clearance_z` (25 mm when unset). Operations that differ are named in a dialog. Cancel posts nothing. Proceed posts every operation at the program clearance; the project keeps each operation's own value.

**Revision notes (v4.66, 2026-12-18):**
- **Project tool copies can be refreshed from the Tool Library dialog (4.5, 8.6, D-77).** Architect's call, pending owner confirmation. A renumbered library can leave a project with two tool copies on one T number, and the planner then refuses the program (the message names both tools, "T number 1 is used by ..."). The new "Refresh project" button in the Tool Library dialog copies the tools the operations use again from the library, as Section 4.5 already says. It is one undo step. It is greyed with no project open, or while the selected tool has unsaved edits.

**Revision notes (v4.65, 2026-12-17):**
- **The Windows build check is not part of M1 (12, 13.2 OD-7, D-76).** Owner direction, 2026-12-17: "Remove Windows from M1." The M1 exit and the M1b exit no longer include the Windows build check. Windows stays a target (Section 10, OD-7), and its build check is done after M1, with macOS first as before. The M1b exit criteria are otherwise unchanged. Earlier notes that name the Windows check at M1b exit are kept as history.

- **The golden comparison checks the cut shape, not the line-by-line motion (11.2, D-75).** Owner direction, 2026-12-17. The F1 island written by the app (three 120° arcs from a 3-vertex circle, starting at its largest-x vertex) cuts the same circle as the golden (two half-circles from (6, 0)). The old index-based comparison counted 65 differences from that one shift. The comparison now reduces both programs to the cut: each XY feed move as a directed piece at its Z level with its feed, arcs broken at fixed 15° angles, collinear lines that run the same way joined, and drill cycles compared by their parameters. Rapids, plunges, the loop start point, the piece order and tool numbers are not compared. The golden test (`f1_matches_golden`) and the posted-file check (`f1_compare_posted_file`, ignored, reads `F1_COMPARE_FILE`) use this rule. The exact tolerances (0.001 mm, 15°) were confirmed by the owner, 2026-12-17.
- **Loop check is XY-projected; depths fill from the model; the work zero starts at the stock top (4.4, 4.6 check 2, 5.3, 8.4, D-66 amended, D-74).** Owner direction, 2026-12-17, after a contour picked on the part's bottom edge produced no toolpath. The 3D check put each loop vertex at `depthTop` and measured it against the model's edges, so a loop on any edge not at `depthTop` failed, although the planner cuts only the loop's XY. (1) Check 2 now measures each vertex in the XY plane against the model's edges projected onto XY, at any height, within 0.01 mm. Checks 3 to 5 are unchanged. (2) When an outline is picked on the operation card, Depth bottom that still holds its built-in value and has nothing staged takes the lowest height of the picked edges, so a pocket picked on its floor cuts to the floor. Depth top stays at the stock top. A value the user set stays. The card says so in a toast. (An earlier draft filled Depth top and Depth bottom from the model's box; it cut a pocket to the model's bottom.) (3) A new project, or a setup with an empty stock box that takes a model, puts its work zero at the stock top (X and Y stay at the STEP's zero). An origin the user already set, and existing projects, are not changed. Architect's call, pending owner confirmation: the owner was unsure about the origin default.
- **Default clearance is above the stock top (4.4).** The default `heights.clearance` was the profile's `clearance_z` used as a model-frame height, while retract is stock top + 5. A model whose stock top is above 20 mm (the STEP's own zero) gave clearance below retract, so the planner refused every operation of the three strategies, and the row still showed a green check. The default is now stock top + `clearance_z`. Operations already stored keep their values. A planner refusal of a valid operation now shows as a toast for the selected operation.
- **An invalid operation says why after OK (8.4).** After OK, an operation that fails the model check shows a toast with the first failed check and the count of the others. Before, only the red row and the card banner showed it.

**Revision notes (v4.62, 2026-12-17):**
- **"Restore factory default" is staged like other card edits (8.4, D-31, amends v4.45).** Owner direction, 2026-12-17. The button on a field that has a user default now stages the removal, and the card shows the button as pending. OK writes it after the operation's edit, so a refused edit removes nothing. Cancel and Escape drop it. A second click unstages it. The removal is not an undo step. The confirmation bar is dropped for this button, because OK is the confirmation: an architect's call, pending owner confirmation. The save buttons ("Make this change the default", "Make this tab the default") still write at once, as v4.45 says.

**Revision notes (v4.61, 2026-12-17):**
- **Open asks first when the project has unsaved edits (D-73, extended).** Owner direction, 2026-12-17, superseding the v4.60 text where it differs. Open… and Ctrl/Cmd+O show the same Save, Don't Save, or Cancel dialog as Close before the file dialog opens, so no other project opens over unsaved edits. Save saves first and then opens the chosen file. Don't Save chooses the file first and drops the edits only once a file is chosen, so Cancel in the file dialog keeps the project. Import STEP is not changed: it is still refused while the project has unsaved edits (D-68 (b)). Architect's call, pending owner confirmation.

**Revision notes (v4.60, 2026-12-17):**
- **Closing with unsaved edits asks first, with a dialog (D-73).** Owner direction, 2026-12-17. The two-click Close is replaced. Close on a clean project closes at once. Close on a project with unsaved edits shows "Save changes to <name> before closing?" with Don't Save, Cancel, and Save (the default, Enter). Save saves in the same way as the Save button (Save As when the project has no file yet) and closes only once the save is written; a cancelled Save As keeps the dialog open. Don't Save discards the edits and closes. Cancel and Escape keep the project open. A project with no model cannot be saved, so Save is greyed with its reason. The title bar's Close button no longer changes its label.

**Revision notes (v4.59, 2026-12-17):**
- **Every canned cycle is followed by a Z retract to clearance (D-72).** Owner direction, 2026-12-17. G98 already returns Z to the initial level, but the program writes the retract anyway, so each rapid is explicit (D-27). The emitter used to drop the retract because its modal Z already matched clearance. It now forgets Z after each cycle, so the next rapid writes its Z. The F1 golden gains the retract between OP03 and OP04 as well as the final one before M9.

**Revision notes (v4.58, 2026-12-17):**
- **Cut direction is a setting, and climb is the default (5.2, D-71).** Owner direction, 2026-12-17. The pocket and contour parameter `cutDirection` is `climb` (default) or `conventional`. Climb puts the uncut material on the left of travel, which is climb milling under M3 (clockwise spindle, GandMcodes M03). Pocket walls are clockwise, islands and crescents are counter-clockwise, and contours are counter-clockwise, all under climb. The planner orients each loop from its uncut side, not from the vertex order of the input.
- **Loop start is a tie-breaker only (D-71).** Each loop starts at its vertex with the largest x, and the lowest y on a tie, so output is deterministic and golden diffs are clean.
- **F1 golden updated to climb (D-71).** `testdata/f1/F1-golden.nc` and `F1.md` now give clockwise pocket walls and crescents, counter-clockwise islands and contour, and the largest-x, lowest-y start of each loop. The F1 pocket stays on climb. The golden test passes on the strict ordered comparison.

**Revision notes (v4.57, 2026-12-16):**
- **Toolpaths appear for a setup added to a project with a model (8.2, 8.3, D-70).** A new first setup took an empty stock box even when a model was loaded. Its depths then default to zero, and the planner refuses a zero-depth operation, so the operation had no toolpath. A new setup now takes the model's bounding box when no setups remain (this amends D-68 (c) for projects that have a model). An existing operation keeps its stored depths, so an operation created with zero depths still needs its depths set.
- **Toolpath lines draw over the solid part (8.2, D-70).** The part is opaque, so a cut below its top face was hidden inside it. The toolpath lines are now drawn with the depth test off. Architect's call, pending owner confirmation.

**Revision notes (v4.56, 2026-12-16):**
- **Confirmation only for what Undo cannot reverse (D-69).** Owner direction, 2026-12-16, superseding the confirmation dialogs this file describes for setup deletion (D-67, v4.54). An action that Undo reverses runs at once, with no dialog. An action that cannot be undone and destroys work asks first. Setup deletion (8.2) is undoable, so Delete runs at once, and the dialog and its confirmation step are removed from the browser. The confirmation that remains: closing with unsaved edits, the library and machine managers' Delete (they write to disk at once), and the operation card's default-value confirmation (it writes user defaults, which Undo does not cover).
- **Owner confirmed (D-69):** the unused setup delete dialog, `DeleteSetupDialog.vue`, is removed from the code.

**Revision notes (v4.55, 2026-12-16):**
- **The browser root is the project, which can be empty (8.2, 8.5, D-68).** With no file open, the app starts with an empty Project: no setups and no model. The browser root shows the project's name (the file name, or "Project") and its setups hang below it. Setup adds a setup to the project. Import STEP fills the empty project from the STEP file: it keeps the setups, fills the stock box of each setup whose stock is empty, and adds S1 only when there are no setups. Save and Save As are refused until a model is imported. Post and Update model are greyed with a reason until then.
- **The last setup can be deleted (D-67, overrides the architect's call in v4.54).** Owner direction, 2026-12-16: Delete is enabled on every setup folder, including the last. The confirmation says the project will have no setups.

**Revision notes (v4.54, 2026-12-16):**
- **Delete a setup (8.2, D-67).** The setup folder's menu has Delete..., which asks first in a confirmation dialog. The dialog names the setup and its operations. OK deletes the setup and its operations as one undo step ("Delete setup"), and Undo puts them back at their old positions. The last setup cannot be deleted, so Delete is greyed when the project has one setup.
- **Minimum window size 1270 × 900 (8.5).** The main window cannot be made smaller, and a saved size below the minimum is raised to it when the window opens. The values are set in `tauri.conf.json` and in the window restore code.

**Revision notes (v4.53, 2026-12-16):**
- **Multiple setups in M1 (8.2, 8.5, 5.3, D-66).** The spec limited the project to one setup in S1. That was an oversight, and the owner corrected it on 2026-12-16: there is a case for multiple setups. The ribbon Setup command adds a setup folder to the browser, and that folder becomes the active setup. Operations added next go to the active setup. The folder's menu (⋯) has Edit..., which opens the Setup card: name, WCS slot (G54 to G59, unique in the project), origin, stock box, and the machine. The planner converts each point to its setup's WCS and selects the WCS at each setup change (5.3). Rotated setups stay refused (S3). Spindle speed above the machine's maximum stays a refusal (D-64).
- **F1 golden: `G54` is written in every program.** The first setup's WCS is selected in the program start, after the `G21` header and before the first `G0 Z`. The golden file gains one line, `G54`. Its motion is unchanged, and the golden test compares motion only.
- **Architect's calls (D-66), for the owner to check:** (a) the machine is one per project, not per setup, because the project file holds one machine block; (b) the active setup is session state and is not saved; (c) a setup's WCS is moved only, with X and Y at the machine's axes; a turned axis is refused in M1; (d) clearance and retract stay model-frame heights, as the stock-top checks are; (e) a new setup copies the first setup's stock box and starts at the model's zero, in the first free slot; (f) the model-update check reads the model frame for any origin, and refuses turned axes.
- **Not built in this change:** deleting a setup, moving an operation to another setup, and showing each setup's stock in the viewport. Setups stay in order and are not removed.

- **Choosing the machine copies its limits into the project (7.2, 8.5, D-65, OD-21 closed).** Owner answer, 2026-12-16: the machine's limits and capabilities are copied into the project when Setup > Machine is clicked and a machine is chosen. The Machine row in the browser under the setup opens the chooser. It lists the library's machine profiles, shows the chosen profile's spindle and feed maximums, clearance, dialect and strategies, and OK copies the whole profile into the project's machine snapshot (7.2, D-22). The copy is one undo step, "Set machine". OK copies even when the project already has that machine, so a changed library profile reaches the project. Nothing else changes: operations keep their values, and the limits apply at the next OK or Post (D-64). Architect's calls, not yet confirmed by the owner: the chooser is a Manage-style dialog reached from the browser row, not a new Setup ribbon command (the Setup button is S2); the profile is copied, not linked; a project's machine can be changed at any time, and no check refuses a machine because an operation's strategy or speed is not allowed by it (Post reports that instead).
- **Checked in the running app, 2026-12-16 (scratch copy with an 8000 rpm limit).** The Machine row opens the chooser, which lists the library profile `centroid-cnc12` as "in this project". OK copies it, and the project has no spindle limit afterwards: Undo is enabled, the project is dirty, and Post goes on to the save sheet, where it had refused OP02 (12000 rpm) before. The save sheet was cancelled.
- **Tested, 2026-12-16.** `cargo test --workspace` 241 passed (new: the undo of a machine choice in the core, and the copy in the Tauri command). `cargo clippy --workspace --all-targets` shows no warnings. `vue-tsc --noEmit` and `vite build` exit 0.
- **Still open:** the owner's library profile `centroid-cnc12` has no spindle or feed limit (both null). Until the Machine manager sets one, nothing is capped. Whether a refusal should be a warning only is still the owner's call (v4.51).

**Revision notes (v4.51, 2026-12-16):**
- **The machine's spindle limit caps explicit speeds (7.2, 8.4, D-64).** Owner direction, 2026-12-16: the machine profile sets a maximum spindle speed, and the operation must not run faster. The profile's `max_spindle_rpm` (7.2) is in the project's machine snapshot, so the project holds it, as it holds the rest of the profile (D-22). Built-in and preset speeds were already capped (D-61, D-62). Now an explicit spindle speed above the limit is refused by OK on the card and by Post (the planning check). The card shows the value in red, names the limit in a message, and shows the limit text. Loading does not refuse it: a file saved above a limit that was lowered later still opens. The check is kept apart from the range check, so the model-update check is unchanged. Architect's calls, not yet confirmed by the owner: the limit refuses rather than only warns (the owner asked for a warning; a warning that lets the program run above the machine's limit does not fit a limit); only the spindle speed is limited (feed has the same profile limit, `max_feed_mm_min`, and can follow the same rule); the value is compared with the limit as stored, so equal to the limit is allowed.
- **Machine choice is not built (open, OD-21).** The owner's library profile `centroid-cnc12` has no spindle limit yet (`max_spindle_rpm` is null), so nothing is capped until the Machine manager sets it. An open project keeps the snapshot it was created with, so a change to the library profile does not reach it. How a project chooses its machine (in Setup, which is S2) and whether a profile change updates open projects are open.
- **Checked in the running app, 2026-12-16 (scratch copy with an 8000 rpm limit).** OP01 at 10610 shows red with the message. Typing 9000 and pressing OK is refused, and the card stays open with the value. 8000 is accepted and committed (Undo enabled). Post refuses and names OP02 (stored 12000 rpm) with the limit. Not checked: feed limits, and the Setup machine choice.
- **Tested, 2026-12-16.** `cargo test --workspace` 239 passed (two new: the limit in settings and the card's maximum, and an edit above the limit that is refused with nothing changed). `cargo clippy --workspace --all-targets` shows no warnings. `vue-tsc --noEmit` and `vite build` exit 0.

**Revision notes (v4.50, 2026-12-16):**
- **The chosen preset is stored on the operation (4.3, 4.4, 4.5, 8.4, D-62).** Owner direction, 2026-12-16: "store the preset id". An operation holds `presetId`, the id of the tool's preset chosen on the card (4.5). OK stores it with the staged values, as one undo step. A reset of the spindle speed or a feed returns to the preset's value, and the preset overrides the project and user layers for those fields (4.4). The card's preset choice shows the stored preset, and the choice survives a save and reload. The values a preset gives come from the backend (`preset_values`), with the built-in rule's rounding and machine caps, so the staged values, the stored values and the resets agree.
  - Owner decision, 2026-12-16: a reset after the Default preset goes to the built-in values. So the Default preset is stored as its own choice, an empty `presetId` (`""`), and a reset of a linked field returns to the built-in cutting data, not to the project or user defaults. Absent `presetId` means no preset was chosen, and resets follow the layers (Section 4.4).
  - Architect's calls, not yet confirmed by the owner: (b) a tool change drops a preset choice the new tool does not have, and an edit that names a preset the tool does not have is refused; (c) a stored id that the tool no longer has is ignored when resets are resolved, and the card shows the Default preset.
  - Gap closed: the v4.49 note's "known gap" (the id was not stored) is closed by this note.
  - Not changed: `strategy::fill`, the path that takes a preset as parameters for a new operation, still puts the project defaults before the preset. Section 4.4 does not say that. No app path calls it with a preset yet, so the order is recorded here, not changed. Its test (`layers_resolve_project_then_preset_then_built_in`) keeps that order.
- **Tested, 2026-12-16.** `cargo test --workspace` 237 passed (five new: the linked rule and its caps, a refused preset with nothing changed, a tool change that drops a preset with undo, a reset back to the preset's speed, and `presetId` written only when a preset is chosen). `cargo clippy --workspace --all-targets` shows no warnings. `vue-tsc --noEmit` and `vite build` exit 0.
- **Checked in the running app, 2026-12-16 (scratch copy, not the repo file).** Choosing Aluminium stages 5305 rpm, 849 mm/min and 283 mm/min. A typed speed is reset to 5305. OK, Save, and a close and reopen keep the choice: the file holds `presetId: "alu-6061"` on OP01 and no key on the other operations, and the reopened card shows Aluminium with no changes. Choosing Default stores `presetId: ""` and stages 10610, 1061 and 354. After OK and a reopen, a typed spindle speed resets to 10610. Not checked in the app: a tool change in the card while a preset is chosen, and a stored id that the tool no longer has. The card's footer says "3 staged" after a reset that matches the stored values; OK sends nothing for them.

**Revision notes (v4.49, 2026-12-16):**
- **Card preset choice and Update model report in the UI (M1b exit; 4.3, 4.5, 4.6, 8.4, 8.5, D-56, D-62).** Owner direction, 2026-12-16: "I'm going with the recommendations in order." Two items are built.
  - **Preset choice (8.4, D-62).** The first row of Tool & Speeds is "Apply a preset…", listing "Default preset" first, then the tool's own presets, each as name, material, surface speed, and chip load. Choosing one stages the spindle speed (surface speed over the cutter diameter) and the Feed XY (chip load × flutes × spindle speed), and Feed Z follows at one third. The choice is one undoable step, committed with OK. The select resets after each choice. Architect's calls, not yet confirmed by the owner: the choice stages values, as a typed value does; it is not a stored link.
  - **Known gap (closed in v4.50):** Section 4.3 says the chosen preset is stored on the operation as its preset id, and that a reset returns the field to the preset's value. At v4.49 the code stored only the resolved values (D-19), so the id was not stored. v4.50 stores it.
  - **Update model in the UI (4.6, D-56).** `Update model…` sits in the title bar after Import STEP. It is disabled with no project and while the card is open. It opens a STEP file, runs the 4.6 checks, and shows a report: the frame shift, each operation as passing or failing with its failed checks, and a footer ("N of M operations fail. They stay in the project, marked invalid."). Nothing changes until Apply. Cancel and Escape close it. Architect's calls, not yet confirmed by the owner: the button sits in the title bar beside Import STEP, not on the ribbon, and the report is a modal dialog.
  - **Checked in the running app, 2026-12-16 (scratch copy only):** a dirty project refuses with "Save or discard the unsaved edits before updating the model." On a clean copy, `f1-fusion.step` gives a 0.000 mm frame shift with OP01 to OP04 passing. Apply gives "Model updated", Undo is enabled, and the copy is saved in place. `f4-c-shifted.step` gives a 3.000 mm frame shift with all four operations failing for the expected reasons (outline and island vertices too close to the model edge; drill points 3.000 mm from the circle centre). Cancel leaves the project unchanged. Not checked: Apply with failing operations (the invalid marks).
  - **Tests:** `cargo test --workspace` 232 passed (one new test in this step, for the tool's preset list). `cargo clippy --workspace --all-targets` shows no warnings. `vue-tsc --noEmit` and `vite build` exit 0.
  - **M1b exit status:** Post from the UI is built (v4.48). The preset choice and the Update model report are built (this note). Open: the preset-id gap above, the Apply-with-failures check, and the Windows build check (OD-7), which cannot run on this Mac.
- **Stale statements corrected:** Section 4.3 and Section 8.4 said the card's preset choice was not built. It is built (above), with the gap noted.

**Revision notes (v4.48, 2026-12-16):**
- **Post from the UI (M1b exit; 4.6, 8.5, D-59).** The Post command is enabled. It refuses with no project open or while the operation card is open, and otherwise runs the 4.6 checks through `post_project`, then saves the program to a path the user picks (default name: the project's name with `.nc`). A refusal names the failed checks, writes nothing, and the summary is read again, because the checks can refresh stored results. The file is written to a temporary file and renamed into place (`write_program`). Architect's calls, not yet confirmed by the owner: Post does not need a selection; the settings dialog is not built (see 8.2); Post is refused while the card is open, as the other project commands are.
- **Checked, 2026-12-16:** F1 opened from disk (clean), Post, and the file saved to `/tmp`. It has 97 motion segments, and all match `testdata/f1/F1-golden.nc` under the golden test's rules (the same parse, zero-length rapids dropped). A deliberately altered copy does not match. Not checked: a refused post in the app (the checks refusing an invalid operation), and Post while the card is open. The `cargo test` golden test (`f1_matches_golden`) passes.
- **Still open for M1b exit:** the Update model report in the UI (step 7). The Windows build check (OD-7) cannot run on this Mac.

**Revision notes (v4.47, 2026-12-16):**
- **UI state is held in Pinia stores (8.5, Section 1).** Owner direction, 2026-12-16: "do pinia". The UI state moves from plain reactive modules into Pinia, with the same fields and actions. `src/pinia.ts` creates the one Pinia instance and makes it active on import, so the module-level watchers in `toolpaths.ts` and `playback.ts` can use the stores before mount. `src/browser.ts` holds `useBrowserStore` (selection, visibility, operations view, panels, the open card, the card position). `src/managers.ts` holds `useManagersStore` (the open library manager). The stores stay in those two files, so no file was deleted. Architect's calls, not yet confirmed by the owner: the stores are not in a `stores/` folder yet; `picking.ts` and `playback.ts` keep their reactive state (they hold the card's staged picks and the playback cursor, not app UI state); `session.ts` (the project view from the backend) is not a Pinia store. The card position and the view still save through `set_card_position` and `set_operations_view` to `ui-state.json`. Tested in the running app, 2026-12-16: an operation is selected and the playback follows it, the view switches, the Tools manager opens and cancels, the card opens with the tree locked and unlocks on Cancel. The webview console shows no error.

**Revision notes (v4.46, 2026-12-16):**
- **Card save buttons: confirmation on each click, no keyboard shortcut (8.4, D-31 amended).** Owner direction, 2026-12-16: the confirmation box answers the risk of an accidental write, so no keypress is needed. Cmd+D is removed. Both the field save button and the tab button confirm before they write. The field confirmation names the field and its value. The confirmation is an inline bar in the card, not a native dialog: a native `window.confirm` did not hold the write back in the WebView, so the write happened before the answer. Tested 2026-12-16: the save button with Cancel wrote nothing; the save button with "Make default" wrote the field; the tab button with Cancel wrote nothing; "Make tab default" wrote the four Tool & Speeds fields and not the derived ones.

**Revision notes (v4.45, 2026-12-16):**
- **Card defaults: save buttons on fields and tabs (8.4, D-31 amended).** Owner direction, 2026-12-16. A card's changes belong to that card session. They are written to the `.tpc` project by OK and are not defaults; they do not persist between restarts or new projects. A value becomes a user default only when the user asks: a 16 px save button right of a field, Cmd+D on a focused field, or "Make this tab the default" at the bottom left of a tab's content. The single-field confirmation is removed. The tab button confirms. Architect's calls: the save icon, which the owner accepted; the confirmation on both buttons, which the owner confirmed in v4.46.
- **Machine profiles are a table in `library.db` (7.2, D-22).** Already the case since v4.42. Each profile is one row in the `profiles` table. No profile file is read or written.

**Revision notes (v4.44, 2026-12-16):**
- **No JSON import or export (9.1, 4.3, D-22 amended).** Owner decision, 2026-12-16: the earlier answer "no" meant no import of tools from JSON into the database, and no export of them. The first-start migration of the old JSON files is removed, so `tool-library.json`, `profiles/*.json` and `userDefaults.json` are not read, moved or deleted. They stay where they are, unused. A new user folder gets an empty library with the default profile. The old-format preset import in 4.3 (v4.41) is removed with it. Those notes stay as history.

**Revision notes (v4.43, 2026-12-16):**
- **Manager footers: Cancel, Accept, and OK (8.6.1, 8.6.2, D-41 amended).** Owner direction, 2026-12-16. Both managers end with three buttons. **Accept** (the default button) writes the current record and keeps the dialog open, so more tools or profiles can be entered. **OK** writes the current record when it has changes, then closes the dialog. **Cancel** drops the uncommitted draft and closes the dialog. Accept is disabled when nothing is pending. Architect's calls, not yet confirmed by the owner: Enter activates Accept and Escape activates Cancel; the close button and a click on the backdrop still ask Accept, Discard, or Cancel when there are unsaved edits.
- **Export and import:** no JSON export or import command is built (owner answer, 2026-12-16). The one-time import of the earlier JSON files on first start (9.1) remains; it is a migration, not a command.

**Revision notes (v4.42, 2026-12-16):**
- **App data is stored in SQLite (D-22 amended, D-31 amended; 4.3, 7.2, 8.6, 9.1).** Owner decision, 2026-12-16. The tool library, the machine profiles, and `userDefaults` are tables in one SQLite file, `library.db`, in the OS user folder. `settings.json` and `ui-state.json` stay JSON. The files `tool-library.json`, `profiles/<id>.json`, and `userDefaults.json` are replaced. The schema and the migration are in Section 9.1. No JSON export is built. The UI state store moves to Pinia (Section 8.5, the stack in Section 1), not yet built. The licences of the crates are MIT (`rusqlite`, `libsqlite3-sys`), and the bundled SQLite source is public domain. Checked on crates.io, 2026-12-16.
  - The tool manager and the profile manager keep their behaviour. Their saves are transactions, and the checks in 4.3 and 7.2 still run first.
  - Projects are unchanged. A `.tpc` container still holds only project data and the snapshots (4.5).

**Revision notes (v4.41, 2026-12-16):**
- **A new tool starts with a Default preset; presets from an earlier build are imported (8.6.1, 4.3, D-62).** Owner direction, 2026-12-16. Adding a tool gives it one Default preset, named "Default preset" with the material "General". Its surface speed and chip load are the built-in cutting data for the tool's kind (4.4, D-61): 200 m/min and 0.05 mm per tooth for a mill, 30 m/min and 0.05 mm for a drill. Changing the kind of a new tool moves the Default preset to the new kind's values, until its values are edited. The button that saves a new tool reads "Accept", and the preset is saved with it. Architect's calls, not yet confirmed by the owner: the name, the material "General", and that the values follow the kind, not the diameter.
- **Old-format presets are imported without asking.** An earlier build kept presets in a top-level list, each with a tool kind. On every read and save, each one moves to the first tool of that kind. One with no tool of that kind, or an id already in use, is dropped. The top-level key is then removed. Owner direction, 2026-12-16: old-format items may be imported or deleted without asking.

**Revision notes (v4.40, 2026-12-16):**
- **Material presets belong to their tool; the tool dialog has one user library (4.3, 8.6.1, D-62).** Owner direction, 2026-12-16, after the Fusion screenshots in `Scrapbook/`. A preset is held by the tool it belongs to (`presets` on the tool), not by a separate list. The tool dialog shows the one user library on the left, with no vendor, hub, or local sources. The selected tool's presets are a table at the bottom of the right panel. This supersedes the v4.39 Presets view and the preset `type` field, which are removed. Architect's calls, not yet confirmed by the owner:
  - A preset keeps its surface speed and chip load, and gains no tool kind. Its tool sets the kind.
  - Preset ids are unique across the library, so an operation can name a preset by id. A duplicate tool gets new preset ids.
  - A new preset starts at 200 m/min and 0.05 mm per tooth, the built-in mill placeholders (4.4, D-61).
  - Presets are edited in the draft and written with the tool on Save. Delete on a tool removes its presets, and the dialog names how many.

**Revision notes (v4.39, 2026-12-16):**
- **Tool library and machine profile managers built (M1b step 6; 8.6, 8.6.1, 8.6.2, 4.3, 7.2).** Both open as dialogs from the Ribbon's Manage section, and the tool library also from the browser tree's Tool Library link. Each has a list on the left and a tabbed editor on the right. Save runs the checks in `tpc-core` and writes atomically. A failed check writes nothing and names the field. A duplicate T number names both tools. Architect's calls, not yet confirmed by the owner:
  - **Presets are edited in the tool dialog** (a Presets view beside the tools), as 4.3 says the manager edits them (D-62). A preset is one material and one tool type, with a surface speed (m/min) and a chip load (mm per tooth). A preset needs a name and a material. The card's preset choice is built (v4.49); the preset id is not stored yet (v4.49 gap).
  - **Flutes** is on the Cutter tab. The linked speed and feed use it (4.3, D-61). The Speeds tab stays TBD, as the owner has not defined its fields.
  - **New tool** starts as a 6 mm flat endmill, 2 flutes, flute length 18, overall length 50, with a T number one above the highest in use. **Duplicate** copies the tool as `<name> (copy)` with the next free T number, and an id that is not in use.
  - **New profile** starts with dialect `centroid.rhai`, `g0_interpolation` per axis, units mm, and all three S1 strategies. The id is typed before the first save. A profile id that already exists is refused, so a save never overwrites a profile.
  - **Unsaved edits** raise an inline Accept, Discard, or Cancel bar when the selection, the view, or the dialog changes. **Delete** asks inline and names the open project's operations that use the tool (matched by T number). The default profile cannot be deleted: the dialog greys Delete, and the core refuses it.
  - **Optional profile fields** are unset when empty and are written as null. A travel range, the home point, the spindle nose, and the A-axis travel are required together when present, so a half-filled pair is refused and not saved.
  - **Stored but not read yet:** native units and retract style are kept in the profile and shown, but the emitter does not read them (7.2). **Arc format** is shown as IJK only, the one format the emitter writes. The R choice stays open (D-45, which conflicts with D-29).
  - **Tab groups** follow 8.6.2. Rotary is greyed in S1. Spindle nose and grid are used from S2, and the note says so.
  - A new optional profile field `name` is the list and header name. The id stays the file name.
  - Manager changes are not undoable (8.6.1). Dialog geometry is not persisted yet (8.5).
  - Checked in the app: the tool dialog opens and makes a new tool; a save writes `tool-library.json` and a duplicate T number is refused with both names; the unsaved bar appears on a row change and Discard works; Delete asks first; a preset without a material is refused; the profile dialog opens, duplicates and saves a copy, refuses a Z ceiling below clearance Z, and deletes the copy; Rotary and Strategies render. Not yet checked in the app: Holder segment editing, the mm/in switch, the usage line with a project open, and the Travel values as typed numbers.
- **Preset and profile checks are in `tpc-core`** (`ToolLibrary::check`, `check_tool`, `check_preset`, `check_profile`). The managers call them through `userdir` save functions, so the dialog and the core cannot disagree.

**Revision notes (v4.38, 2026-12-16):**
- **Playback bar and toolpath drawing built (M1b step 5; 8.2).** The viewport draws the selected operation's toolpath bright and every visible operation's toolpath dimmed. The Toolpath toggle in the viewport bar hides them. The playback bar moves a cursor along the selected path, with play and pause, block stepping, start and end, a scrubber, the speed multiplier, and the DRO (X, Y, Z, G0 or G1). A toolpath is derived from the project and not stored (4.6): the planner plans that one operation. An invalid operation has no toolpath, and the bar says why. Architect's calls, not yet confirmed by the owner:
  - Times are an estimate from each move's length and feed, not a machine simulation. A rapid uses the machine profile's `rapid_feed`, or 6000 mm/min when the profile has none (the planner does not emit a rapid rate).
  - The toolpath IPC is one binary buffer per operation: a u32 segment count, then nine f32 per segment in program order (from xyz, to xyz, feed in mm/min, rapid flag, block index). The block index is the planner point the segment came from, so block stepping needs no G-code text. The F1-only buffer is removed.
  - A drill cycle's return to the initial Z (G98) is drawn, so the path does not jump.
- **G-code line sync (8.2) is not built.** It needs a G-code view, which is not part of M1b step 5. The bar shows the block number instead. The owner to confirm whether it moves to the G-code view or is dropped.
- **Known limit:** a move that starts from an undefined X and Y (the first move of a program, before any X and Y are set) is not drawn, as the planner gives no start point.

**Revision notes (v4.37, 2026-12-16):**
- **Geometry is picked in the viewport (8.4, D-63).** Architect's call; the owner has directed picking first (2026-12-16). A click on a visible model edge picks the closed loop through it, as the outline or as an island (the card's mode). A click on a circle adds or removes a drill point at its centre. Edges hidden behind the part are not picked. The picks are drawn over the part and staged until OK (D-39). The backend builds each loop from the model edges, so arc bulges come from the model, not the screen.
- **Feed Z follows Feed XY at one third (8.4, D-61).** The v4.35 wording said Feed Z is not linked. It is not a separate link: when Feed XY is staged, Feed Z is set to one third of it, as Section 4.4 says. The chip load and spindle speed do not change with Feed Z.
- **Loop vertex examples corrected (4.5).** The examples wrote three numbers as `[x, y, z]`. The loop format is `[x, y, bulge]` (4.5, and `tpc-core` `Loop`). Straight edges use bulge 0.
- **Operation card gaps filled in code (8.4, 8.5, D-22).** Architect's calls, not yet confirmed by the owner: Contour, Pocket and Drill on the ribbon add an operation, with the first setup and the first tool of the kind (a library tool is copied into the project if needed); a tool picker on Tool & Speeds; a reset, Set as default and Restore factory on each field; the card position and the browser view are saved in `ui-state.json`. The material preset choice (D-62) is built (v4.49), except that the preset id is not stored yet.

**Revision notes (v4.36, 2026-12-15):**
- **Material presets in the tool library override the built-in cutting data, the user defaults, and the project defaults, for one operation (4.3, 4.4, 8.4, D-62).** Owner direction, 2026-12-15. The tool library holds material presets, such as aluminium, mild steel, and alloy steel. A preset gives the surface speed and the chip load per tooth for a tool kind and a material. The operation card has a Preset choice at the top of Tool & Speeds, as Fusion's Tool tab does. "Default preset" is the built-in cutting data (D-61). A chosen preset sets the spindle speed and the feeds through the same links, and it applies to that one operation only. It overrides the user defaults (`userDefaults`) and the project defaults for that operation. The machine profile caps (D-61) still apply last. Presets are not the `userDefaults` of D-31, which keeps its meaning; a preset overrides them for its operation. The v3.10 `presets/` folder stays replaced (D-22). Fusion's other feeds (ramp, lead-in and lead-out, transition, plunge, and plunge feed per revolution) are not in S1 and are not added by this note. The layering (a preset overrides the defaults, for one operation) is the owner's direction, 2026-12-15 (D-62).
**Revision notes (v4.35, 2026-12-15):**
- **Every field has a built-in value; speed and feed are linked; the machine profile sets some built-in values (4.3, 4.4, 7.2, 8.4, D-61).** Owner direction, 2026-12-15. Spindle speed, feed, Z feed, depths, heights, cycle, and coolant all open with a built-in value. Nothing is "required with no default" any more. Built-in cutting data is a placeholder (200 m/min and 0.05 mm per tooth for a mill; 30 m/min and 0.05 mm for a drill; Z feed one third of XY), until the tool library holds cutting-data presets. A tool has a `flutes` count (default 2), used by the linked values. The machine profile sets `clearance_z` (the built-in clearance) and caps the built-in spindle speed and feed with `max_spindle_rpm` and `max_feed_mm_min`. The dialog's "default" and "edited" tags are removed (8.4). The spec is a roadmap, not a binding contract, so these rules change it directly.
**Revision notes (v4.34, 2026-12-15):**
- **The browser tree is rooted at the Setup (8.2, Entry 32).** The root is the Setup, which holds the stock, machine, origin, and the operations. The Tool Library is a link at the foot of the tree, outside the setup. The four-branch wording is replaced. Stock, work holding, and stock offset stay greyed (S2 or undecided). The cycle time column is shown as a dash until an estimate exists (8.2).

**Revision notes (v4.33, 2026-12-15):**
- **The ribbon is one row, not tabs (D-60, replaces the tabs in D-40).** The owner's direction, recorded in History Entry 31, is the mockup's ribbon: one row of labelled, divided sections with 48 px icons, Setup, 2D, 3D, Drill, Actions, and Manage. Unbuilt or out-of-scope commands are greyed with a reason. Section 8.5, Section 8.9, Section 3, and the Post and Library references in Sections 8.2 and 8.6 now say so. The v4.32 and earlier notes that mention ribbon tabs are history.

**Revision notes (v4.32, 2026-12-15):**
- **D-58 and D-59 confirmed by the owner (4.6).** The planner refuses the whole program while any operation is invalid, and Post re-runs the checks for every operation before planning. Both rules are decided. The v4.30 and v4.31 notes say "owner confirmation pending", which was true when they were written.

**Revision notes (v4.31, 2026-12-15):**
- **Post checks every operation first (4.6, D-59).** Post re-runs the 4.6 checks for every operation against the embedded model before the planner runs. Any stored result that is out of date is replaced in one undoable step, labelled "Check model". If any operation then fails, Post stops and lists each failed check. Load still shows the stored state and does not re-run checks. The rule is the architect's choice, owner confirmation pending.

**Revision notes (v4.30, 2026-12-15):**
- **Invalid operations are never planned, and checked edits re-check (4.5, 4.6, D-58).** The planner refuses the whole program while any operation is invalid, and names the operations. Before, it planned them, so a G-code command could emit an operation that the model had invalidated. Parameter edits and operation inserts now run the 4.6 checks, like geometry edits (D-57). The edit is kept when a check fails, and the failure is stored. The rules are the architect's choices, owner confirmation pending.

**Revision notes (v4.29, 2026-12-15):**
- **D-56 and D-57 confirmed by the owner (4.5, 4.6).** The Update model rules (refused while a project with a file has unsaved edits, apply tied to the previewed file by SHA-256, close with unsaved edits needs an explicit discard) and the geometry-edit rule (an edit re-runs the 4.6 checks for that operation and stores the result) are decided. The v4.27 and v4.28 notes below say "owner confirmation pending", which was true when they were written. D-57 replaces the clearing rule in D-54.

**Revision notes (v4.28, 2026-12-15):**
- **A geometry edit is checked against the model (4.5, D-57).** Before, editing an operation's geometry cleared its `modelCheck`, so an edit that missed the model looked valid. Now the edit runs the 4.6 checks for that operation against the embedded model, in the same command, and stores the failed checks or clears the result. This changes the last sentence of the `modelCheck` entry in 4.5, which D-54 set. It is the architect's choice and the owner has not confirmed it. It needs the setup WCS to be the model frame, so a setup with another WCS refuses the edit.
- **Small code fixes, no spec change.** The session summary the UI reads shows an operation as invalid when its stored `modelCheck` says `valid: false`, even with no messages. Distance checks reject a NaN explicitly.

**Revision notes (v4.27, 2026-12-15):**
- **Update model rules from the code review (4.6, D-56).** Update model saves the container, so it is refused while a project that has a file has unsaved edits. The report and the apply are tied by a SHA-256 of the STEP bytes, so only the previewed file is applied. A project with unsaved edits can be closed with an explicit discard. These are the architect's choices and the owner has not yet confirmed them.

**Revision notes (v4.26, 2026-12-15):**
- **`Scrapbook/` is local, not in the repository (owner direction, 2026-12-15).** It holds the owner's development references, and it is used on the owner's Mac. It is git-ignored and removed from the index (commit `5736c5f`), and its files stay on disk. Every reference to it in this spec is a pointer to a local file. The UI mockup is the source for the M1b port, so it must stay on disk until M1b is done. Whether a backup is kept elsewhere is an owner decision, not yet made.
- **Motor Mount AP242 reference corrected (11.5).** The file is a Fusion export, not a SolidCraft export. The repository copy is `tpc/testdata/z_axis_motor_ap242.step`.

**Revision notes (v4.25, 2026-12-15):**
- **F5 fixture provided (11.1).** The owner's Fusion export of F1 is in `tpc/testdata/`: `F_testblock-AP214.step` (AP214) and `F_testblock-AP242.step` (AP242). Both read with the F1 volume and bounds, and every F1 operation passes the model-update checks against them.
- **Import defaults confirmed (5.1, D-55).** A STEP import starts with one setup, `S1` "Top", at the identity WCS and `G54`. Its stock box is the model's bounding box with no allowance.
- **Picked-geometry rules confirmed (4.5, D-55).** A drill cycle takes points, and a milling strategy takes loops.
- **No real projects confirmed (4.5, D-55).** The owner has no real projects in the old `project.tpc.json` form.

**Revision notes (v4.24, 2026-12-15):**
- **Invalid state is stored in the operation (4.5, 4.6, D-54).** Section 4.6 says invalid operations "stay in the file, with the failed check named", but the 4.5 schema had no field for it. An optional `modelCheck` key on each operation now holds the failed checks. Load shows the stored state and does not re-run the checks. The key is optional, so `schemaVersion` stays 1. Owner direction, 2026-12-15, on the architect's recommendation.

**Revision notes (v4.23, 2026-12-15):**
- **Depth check reading fixed (4.6 check 4, D-53).** The v4.22 wording said `depthBottom` must be at or below the new model's bottom. That fails the baseline F4 (a): F1's `depthBottom` −4 is above the stock bottom −20. The check now reads: `depthBottom` must not be below the new model's bottom, to within 0.01 mm. Owner decision, 2026-12-15.
- **F4 (b) fixes the wall direction (11.1, D-53).** The pocket wall moves 2 mm inward, so the pocket shrinks to X 13. An outward move to X 17 passes check 2, because the outline corners still lie on the longer pocket edges. That is the "not checked" limit in 4.6. Owner decision, 2026-12-15.
- **F4 (d) wording fixed (11.1).** The case invalidates the drill operations whose bottoms are cut away, OP03 and OP04 in F1, because both share `zBottom` −8. F1's design is not changed to force one operation. Architect's call, 2026-12-15; the owner may override.

**Revision notes (v4.22, 2026-12-14):**
- **UI integration milestone set (M1b, D-52).** The UI mockup (`Scrapbook/ui-mockup/`, local, not in the repository) is ported into `tpc/` as a second stage of M1, after the engine stage (M1a) passes its exit gates. This is my call; the owner may move it. Section 12 has the staging, the gate, the port order, and the exit.

**Revision notes (v4.21, 2026-12-14):**
- **`cadrum`/OCCT is kept as the STEP kernel (D-51, OD-19 closed).** Owner decision after the monstertruck test. D-50 is superseded. The monstertruck results stay in Section 11.5 as a record, and no migration is planned. The `CLAUDE.md` Build Sources exception for `cadrum` and its prebuilt OCCT is now permanent, by owner decision.

**Revision notes (v4.20, 2026-12-14):**
- **monstertruck replaces `cadrum`/OCCT as the STEP kernel under test (D-50, OD-19 reopened).** Owner direction. SolidCore and truck are dropped as candidates. Section 11.5 is rewritten as the monstertruck test plan, and its results are recorded there. monstertruck 0.4.3 passed every geometry check on the Fusion AP214 file, the SolidCraft AP242 file, the M0 control, and a FreeCAD-built feature part. Two items block closing OD-19: it ignores the STEP length unit (an inch file reads 25.4 times too small), and one transitive crate (`xxhash-rust`, BSL-1.0) is outside the `CLAUDE.md` licence list. `cadrum` stays in the tree until `tpc-geom` is migrated; the migration has not started.

**Revision notes (v4.18, 2026-12-13):**
- **Truck AP214 testing completed (D-48).** Truck 0.3.0 passed `m0_block_ap214.step`: one shell, nine faces, correct `−30/−20/0` to `30/20/30` bounds, 380 triangles, and mesh volume 48101.77 mm³ versus 48101.16 exact. A raw local Fusion AP214 export was rejected by ruststep before geometry conversion. A header-normalized copy also reached no usable parse, so truck is not a pass for the independent Fusion AP214 check. OD-19 remains open.

**Revision notes (v4.19, 2026-12-14):**
- **OD-19 closed (D-49).** The independent Autodesk/Fusion `Z-Axis Stepper Mount.step` AP214 fixture reads and tessellates through `cadrum`/OCCT: one solid, 271517.752121 mm³ volume, bounds `-100.0000001/-0.0000001/-60.0000001` to `100.0000001/12.0000001/60.0000001`, 2486 vertices, and 2496 triangles. Neither SolidCore nor truck is adopted as an OCCT replacement. `cadrum` remains the pinned STEP binding under D-14.

**Revision notes (v4.17, 2026-12-13):**
- **Design History is dropped (D-47).** It no longer appears in the project schema, UI layout, browser tree behavior, posting rules, or model-update plan. The operation list remains program order. Undo/Redo remains session-only (D-35).

**Revision notes (v4.16, 2026-12-13):**
- **OD-19 kernel evaluation plan added (Section 11.5).** It lists the input files, the checks, and the cost measurements for SolidCore and truck. No decision changes. D-14 stays until the plan is run.

**Revision notes (v4.15, 2026-12-13):**
- **S3 stock gap recorded (Section 5.5, OD-20).** One top-down heightfield per setup does not carry removed material from one setup into the next. The structure for S3 is open. Nothing changes in S1 or S2.

**Revision notes (v4.14, owner direction 2026-12-13):**
- **Tool `hOffset` and the S1 cycle set (D-46).** `G43` uses the tool's `hOffset`, default the tool number. S1 supports G81 and G83 only.
- **Housekeeping.** Stale text fixed: the Post dialog rationale, `TimelineBar.vue` renamed `PlaybackBar.vue`, the Machine ribbon reference, the tool example in 4.5, F6 operation names, and the S3 exit wording. OD-12 to OD-15 are added to the answered table. Decision rows and v3 revision notes are back in order. A code check is recorded in Section 12.
- **The R arc word is user-selectable again (D-45).** The machine profile field `arc_format` is `IJK` (default) or `R`. Under `R`, a sweep over 180° takes a negative R, and a full circle or a 180° arc is split in two. Under `IJK`, D-29 is unchanged. Amends Sections 4.2, 7.1, 7.2, 7.3, 8.6.2, and 11.3, and D-12 and D-29.

**Revision notes (v4.13, owner direction 2026-12-13):**
- **`CLAUDE.md` Build Sources rules override earlier decisions (D-44).** Where they conflict with a D-item, the rules win. Conflicts are resolved one at a time with the owner.
- **SolidCore (tangency-labs) is to be tested as a possible OCCT replacement (D-44, OD-19).** `cadrum` and OCCT (D-14) stay in place until the test decides. This relaxes the no-SolidCraft-dependency line of D-24 for geometry and STEP crates only. The UI, theme, and look crates stay excluded. The crates to test are not yet named or checked.

**Revision notes (v4.12, owner direction 2026-12-12):**
- **The operation card floats (D-43).** It is no longer docked on the right. It can be moved anywhere over the window, and its position is saved. OK commits and closes it. Cancel discards and closes it.
- **While the card is open (D-43):** the viewport accepts orbit (tilt), pan, zoom, and View Cube input. The browser tree is locked. Undo and Redo are disabled.
- Supersedes the right-docked placement in D-40 and in Sections 8.2, 8.4, and 8.9.

**Revision notes (v4.11, owner direction 2026-12-12):**
- **Machine Profile Manager (MPM, D-42):** designed in Section 8.6.2, with the same look and feel as the TLM. The tab groups are a proposal for the owner to confirm. A draft is in `Scrapbook/ui-machine-profile-v1.svg` (local, not in the repository).
- Section 7.2: `arc_format` is IJK only (D-29). The R option is removed. `native_units` is added, as Section 7.3 requires.

**Revision notes (v4.10, owner direction 2026-12-12):**
- **Tool library manager (TLM) editor is a tabbed right-hand panel (D-41).** The header always shows the tool. The tabs are Cutter and Holder, plus Speeds (fields to be defined by the owner) and further tabs the owner has not yet decided. The list stays on the left.

**Revision notes (v4.9, owner direction 2026-12-12):**
- **App menu (D-33):** the standard App menu items (About, Hide, Hide Others, Show All, Quit) are supplied by Tauri and are not hand-built. ToolpathCraft adds Preferences only.
- **Tool library manager (D-41):** designed in Section 8.6.1. It is a dialog with a list on the left and an editor on the right. A draft is in `Scrapbook/ui-tool-library-v1.svg` (local, not in the repository).

**Revision notes (v4.8, UI design, owner direction 2026-12-12):**
- **Section 8 rewritten to the draft layout (D-40).** The layout is in `Scrapbook/ui-main-window-v1.svg` (local, not in the repository). Regions: menu bar, document tab bar with model status, ribbon, browser tree (left), viewport (centre) with the playback bar, View Cube and operation card over the window. Design History was removed by D-47.
- The playback bar sits in the viewport column along the bottom edge.
- Post settings are a dialog opened from the Post ribbon tab, not a docked drawer. *(v4.14: the original reason, that the right edge held the operation card, no longer applies since the card floats, D-43. A dialog is kept as the design.)*
- Library managers open as dialogs. The title bar no longer holds App or Undo/Redo, which are in the menu bar.

**Revision notes (v4.7, owner direction 2026-12-12):**
- **Operation dialog commits on OK (D-39).** Edits in the operation card are staged. OK commits them as one Undo/Redo command, and Cancel discards them (Section 8.4).

**Revision notes (v4.6, owner direction 2026-12-12):**
- **Two Operations views (D-38):** the browser tree's Operations branch has two views, Sequence (the default, program order) and By tool (grouped under each tool). A small toggle in the branch header switches between them. Sequence is the program order. By tool is display only and never changes the program (Section 8.2).

**Revision notes (v4.5, owner direction 2026-12-12):**
- **Browser tree (D-37):** the operation tree is a browser panel docked to the left window edge (`BrowserTree.vue`). Its Operations branch lists operations in program order (Section 8.2). The earlier grouping by tool is dropped (architect's call).

**Revision notes (v4.4, owner direction 2026-12-12):**
- **Material-removal display is wanted (D-36).** A simulation run shows the stock being cut. This supersedes D-6, which limited the stock model to collision checks. The display is built on the S2 stock model (Section 5.5), so it lands in S2. It is not in S1.
- **Toolpaths on selection (D-36, S1):** selecting an operation shows its toolpath in the viewport (Section 8.2).
- OD-18 is closed by the owner's answer (Section 13.2).

**Revision notes (v4.3, owner direction 2026-12-12):**
- Undo/Redo is session-only (D-35). Design History was later dropped (D-47).
- **Undo/Redo (D-35):** a session-only command stack over every edit to the project (for example SetStepover, ChangeTool, DeleteOperation, ReorderOperation). Undo reverses the most recent command, whatever object it touched. It is not saved in the file (Section 8.7).
- The former rollback-marker behavior is removed by D-47.

**Revision notes (v4.2, owner direction 2026-12-12):**
- The edit-history timeline is named **Design History** (D-32). It runs along the bottom of the document window and is traversable: click an entry to move to that state, and undo and redo move along it. Section 8.7 replaces the v4.1 wording.
- macOS uses a minimal system menu bar: App, File, Edit, Window, Help (D-33). The other commands (View, Tools) are on the ribbon. Windows uses an in-window menu bar with the same five menus (Section 8.5).

**Revision notes (v4.1, owner direction 2026-12-12):**
- Arcs (D-29): the G-code emitter writes every arc as I/J/K, including full circles (one G2/G3 with the end point equal to the start point). It does not split arcs for the G-code emitter. The R form is not used: a negative R selects the larger arc, but R cannot describe a full circle (CNC12 mill manual 12.3). D-5 is superseded for the emitter. Splitting is still needed inside the offset library (Section 5.2).
- Library managers (D-30): tool library, machine profile, and workholding library each have a manager UI and user-folder storage (Sections 4.3, 7.2, 8.6, 5.5).
- Dialog defaults (D-31): the user-preset layer is renamed `userDefaults`. It is written from the operation dialog and reset to factory defaults in S1, not S2.
- Window and dialog geometry persist, and general preferences have a UI (Section 8.5). Both move from wish to S1.
- Main window (D-33): a menu bar and a ribbon. Revised in v4.2 for macOS (system menu bar) and Windows (in-window menu bar).
- Design History (D-32): edits are shown in a timeline with undo and redo (Section 8.7). Named in v4.2.

**Revision notes (v4.0, standalone direction; owner direction 2026-12-12):**
- ToolpathCraft is a standalone CAM application. The SolidCraft companion plan is withdrawn: no SolidCraft bridge, no live sync, no persistent SolidCraft face names, and no SolidCraft pin (D-24, OD-3, OD-8, OD-9 withdrawn).
- Geometry comes from STEP files opened from any CAD application. Geometry references are explicit picks in the viewport (D-8 superseded by D-24).
- The project is a single `.tpc` container file: the STEP model, the operations, and tool snapshots (D-25). It replaces `project.tpc.json` beside the part (D-16 superseded).
- A model-update command re-imports a changed STEP and invalidates the operations whose picks no longer match (Section 4.6, D-26).
- Output is complete: G0 rapids and M6 tool changes are emitted in full, and no motion or tool-change code is withheld (D-27).
- An MCP server is part of the app, local, for automating setups (Section 9.4, D-28).
- Scope: milling only, for the owner's CNC mill. Lathe, router, and plasma are not in this version. Lathe stays deferred (OD-10).
- The UI layout (Section 8) is to be revised in the UI design task. Section 8 is unchanged in this revision.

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
- Added Section 15, a parked tool-setup sync idea (OD-11), with a review of the three reference providers in `Scrapbook/` (local, not in the repository). Not scheduled. Nothing in S1–S4 depends on it.

**Revision notes (v3.4):**
- Rhai is the post engine for all controller flavours, from S1 (D-13). It is no longer tied to S4 or to 4th-axis work.
- The Rust core emits neutral motion blocks. A Rhai script per flavour formats them.
- Renamed the Centroid dialect script to `centroid.rhai` (Section 7.3).

**Revision notes (v3.5, M0 results):**
- OCCT binding chosen: `cadrum` 0.9.3, with prebuilt OCCT 8.0.2 (Section 5.1, D-14). The earlier 0.7.x / 8.0.0-beta1 note is superseded.
- SolidCraft exports AP242, not AP214. The reader accepts it (Section 5.1).
- Tool-change syntax is `T<number> M6`, verified against the Centroid manual. The earlier `M6 T<number>` was wrong (Section 7.1).
- Golden F1 written by hand and checked against the manual (`tpc/testdata/f1/`). Section 11.2.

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

**Revision notes (v3.10, libraries and user folder):**
- Libraries and user settings live in the OS user folder, not in the project (D-22): macOS `~/Library/Application Support/ToolpathCraft/`, Windows `%APPDATA%\ToolpathCraft\`. D-16 still holds for operations and the project file.
- Projects keep a snapshot of each library tool and of the machine profile they use (Section 4.5). The program is generated from the snapshot.
- "Scope" in the wishlist entries meant which content a library holds and whom it serves. It is now an open item (OD-16 and OD-17). *(v4.14: the number OD-17 now refers to the MCP server shape, Section 13.1.)*


**Revision notes (v3.11, rapids and M6; M1 golden):**
- Z-only rapids are one move under `per_axis` (D-23). The Centroid G0 convention is that Z moves separately: Z up first, then XY, Z down last (GandMcodes G00 and the G28 note; CNC12 mill manual 10.7.1). A move with no XY change has nothing to clear.
- The planner no longer emits a retract move before each XY rapid. Under `per_axis` the emitter lifts. Under `linear` the planner lifts to retract first, so a diagonal G0 never runs low over the part.
- No M9 before M6 (D-17). The planner had emitted one, and it is removed.
- F1 golden regenerated by hand (11.2). The live golden comparison passes.
---

<a id="1-strategic-pivot--rationale"></a>
## 1. Strategic Pivot & Rationale

### 1.1 Why ToolpathCraft replaces the Fusion add-in
* **Architecture:** The Fusion design was a push pipeline: a Fusion add-in exported geometry and posted operations, and Fusion performed toolpath generation and verification. ToolpathCraft is a standalone application that generates, verifies, and posts its own toolpaths.
* **No Fusion dependency (D-11):** ToolpathCraft has no runtime, API, file-format, or post-processor dependency on Fusion.
* **Own contracts (D-2):** tool library, project, and operation schemas are ToolpathCraft-native. No Fusion field names are used.
* **Inputs:** geometry enters through a STEP file (AP214, AP242) from any CAD application (D-24).
* **No CAD companion (v4.0, D-24):** ToolpathCraft has no runtime, API, or file-format dependency on any CAD application, and no live link to one. *Amended in v4.13 (D-44): SolidCore geometry and STEP crates from tangency-labs may be linked as libraries once evaluated (OD-19). The SolidCraft UI, theme, and look crates stay excluded.*

### 1.2 Why Tauri v2 + Vue 3 + Three.js (instead of `egui` / `wgpu`)
* **macOS GPU reliability:** SolidCraft's native UI uses `egui` + `wgpu`, which brings AppKit/Metal main-thread initialization, Retina DPI scaling, and fast-moving API changes on macOS.
* **WKWebView + Three.js:** Tauri v2 provides the window and Metal-backed WebGL2 rendering through `WKWebView`. All CAD/CAM geometry, toolpaths, collision checks, and post-processing stay in platform-agnostic Rust.

---

<a id="2-scope--delivery-stages"></a>
## 2. Scope & Delivery Stages

### 2.1 Stage map

| Stage | Scope | Exit gate |
|---|---|---|
| **S1** | 3-axis milling. Operations: contour, pocket (contour-parallel offsets), drill. Native tool library. Rhai post engine with the Centroid CNC12 dialect script (OD-2). G-code emitter with arcs. Viewport with toolpaths, shown when an operation is selected (D-36). STEP import (AP214, AP242). `.tpc` project container (D-25). Model update with invalidation (Section 4.6, D-26). Full-circle and up-to-360° arcs in one command (D-29). Tool and machine managers (D-30). Preferences, user defaults with restore (D-31). Window and dialog persistence. Menu bar (macOS system menu; Windows in-window) and ribbon shell (D-33). Undo and redo over every edit (D-35). | Golden test F1 passes (Section 11.2). Model-update fixtures F4 pass (Section 11.1). |
| **S2** | Stock model (voxel heightfield, OD-4). Collision and holder checks. Cycle-time estimate. Full ingest validation. Retract and flute checks. Workholding library and manager, with the fixture-bounds check (D-30). Material-removal display in the simulation run (D-36). Adaptive and trochoidal clearing (D-20). | F1 passes. Collision fixture passes. |
| **S3** | 3+1 milling for setups rotated about machine X. Transition retracts. A-index emission. | F2 passes, and the 3+1 cases of F3 pass, as unit and fixture tests. Machine dry run passes (Section 11.4). |
| **S4** | 4th-axis cylindrical wrapping (milling). | Per-feature fixture tests. |

Lathe turning and threading are not staged. They are deferred until OD-10 is reopened.

### 2.2 Non-goals (all stages)
* Toolpath strategies beyond those listed for each stage (adaptive clearing, trochoidal, and others) until a later revision adds them.
* Multi-axis motion beyond 3+1. Rotation about any axis other than machine X.
* Lathe turning and threading (OD-10).
* Automatic feature recognition in S1 (OD-6).
* Probing and direct controller communication.
* Importing other CAM tool libraries.
* Any live connection to a CAD application or its API (D-24). The STEP file is the only geometry input.

---

<a id="3-repository--cargo-workspace"></a>
## 3. Repository & Cargo Workspace

```text
tpc/
├── Cargo.toml                  # Virtual Rust workspace root
├── crates/
│   ├── tpc-core/          # ClPoint IR, Setups, native tool library, operation and project schemas, WCS,
│   │                           #   `.tpc` container read and write (D-25), command stack for Undo/Redo (D-35)
│   ├── tpc-geom/          # OCCT STEP ingest and display meshing (D-51), picked-geometry checks (Section 4.6),
│   │                           #   2D offsets (cavalier_contours), pocket generation
│   ├── tpc-bridge/        # PartSource trait: STEP file source (S1)
│   ├── tpc-sim/           # Stock heightfield, collision and holder checks (S2, parry3d)
│   └── tpc-post/          # Neutral motion-block emitter (Rust), Rhai post engine, dialect scripts (S1)
├── src-tauri/                  # Tauri v2 host, file dialogs, binary IPC mesh/toolpath streaming
└── src/                        # Vue 3 + TypeScript + Pinia + Three.js frontend
    ├── styles/
    │   └── theme-dark.css      # Dark theme tokens (#2e3440 / #242933, 1px hairline borders). Palette to be revisited in the UI design task
    ├── components/
    │   ├── TitleBar.vue        # Document tabs and model status (App menu and Undo/Redo are in the menu bar, Section 8.5)
    │   ├── Ribbon.vue          # One row of labelled sections (D-60); Milling mode only (Turning deferred, OD-10)
    │   ├── BrowserTree.vue     # Left browser tree, docked to the left window edge (Setups, Stock, Operations, Tool Library; Section 8.2)
    │   ├── OperationPanel.vue  # Floating operation card, movable; generated from strategy declarations (Sections 8.4, D-43)
    │   ├── Viewport3D.vue      # Three.js canvas: B-rep faces/edges, stock, toolpaths, View Cube
    │   ├── PlaybackBar.vue     # Playback and DRO bar in the viewport column: play, speed, stepping, scrubber, G-code line sync (Section 8.2)
    │   ├── MenuBar.vue         # In-window menu bar on Windows only; macOS uses the system menu bar (Section 8.5)
    │   ├── Managers/           # Tool library, machine, and workholding managers (Section 8.6)
    │   ├── PreferencesDialog.vue  # General preferences (Section 8.5)
    ├── pinia.ts               # The one Pinia instance (v4.47)
    ├── browser.ts             # useBrowserStore: UI state (selection, view, card; Section 8.5, v4.47)
    ├── managers.ts            # useManagersStore: the open library manager (Section 8.6, v4.47)
    └── camStore.ts            # Project state synchronized via Rust IPC: not built (the project view is in session.ts)
```

---

<a id="4-core-contracts-tpc-core"></a>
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
    pub kind: CycleKind,           // G81 | G83 (S1). G82, G84, G85 are later (D-46)
    pub xy: [f64; 2],
    pub r_plane: f64,
    pub z_bottom: f64,
    pub peck: Option<f64>,         // G83
    pub dwell: Option<f64>,        // G82, G84 (later, D-46)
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
* **Emitted form (D-29, D-45):** the machine profile's `arc_format` selects the form. `IJK` is the default: every arc is written as I/J/K from the start point. `R` is user-selectable for controllers that use it (D-45).
  * **IJK:** one command per arc, including a full circle. R cannot describe a full circle on the CNC12 (mill manual 12.3, GandMcodes Method 1), and a negative R would be needed for any sweep over 180°, which is why IJK is the default.
  * **R (D-45):** a sweep under 180° uses a positive R. A sweep over 180° uses a negative R. A full circle, and any arc within 0.1° of 180° (where R is ill-conditioned), is split at its midpoint into two arcs before emission. The split is made by the emitter and is not seen by the offset library. The sign rule is as the CNC12 manual describes it (12.3). It is unverified for other controllers, and each dialect script must confirm it.
* **Sweep:** an arc may sweep up to 360° in one command under IJK. A full circle is one `Arc` point whose end equals the previous point, with `center` and `radius` set. Under IJK the emitter does not split arcs. Under R it splits as above (D-5 applies again, for R only).
* **Offset library limit (not a G-code rule):** `cavalier_contours` stores arc segments as bulges limited to 180° (Section 5.2, Section 14.4). Arcs and full circles are split before offsets are computed. The split is internal to offsetting and is not seen by the emitter.
* Ingest checks, for the start point (previous `pos`), the end point, and the center: each is within 0.001 mm of `radius` from `center`. A full circle is the only arc whose start and end coincide. Any other arc with coincident start and end is a reject (zero sweep).

### 4.3 Native tool library (SQLite `library.db`, schemaVersion 1)
Owned by ToolpathCraft. No Fusion field names (D-2).

**Location (D-22, amended 2026-12-16):** the library is a SQLite database, `library.db`, in the OS user folder, not in a project. Tools, machine profiles, and `userDefaults` are tables in it (Section 9.1):
* macOS: `~/Library/Application Support/ToolpathCraft/library.db`
* Windows: `%APPDATA%\ToolpathCraft\library.db` (not yet verified; to be confirmed at the Windows build check after M1, D-76)

The folder name is set explicitly. Tauri's default app data folder is named after the bundle identifier (`app.tpc.desktop`), so the code must set the path itself. This was checked in the Tauri 2.13 source, not tested on a machine.
A project does not reference the library by path. It keeps a snapshot of each tool it uses (Section 4.5).

**Material presets (D-62):** each tool holds its presets (`presets` on the tool). A preset is for one material, with a surface speed (m/min) and a chip load (mm per tooth). A preset belongs to its tool, so it has no tool kind of its own. Preset ids are unique across the library. The library manager (M1b step 6) edits them at the bottom of the tool editor. The preset choice is made on the operation card (Section 8.4). The chosen preset is stored on the operation as its preset id, and the resolved values are stored with it, as every value is (D-19). A reset (Section 8.4) returns a field to the chosen preset's value, or to the built-in value when the operation has no preset.

**Flutes (D-61):** `flutes` is the number of teeth, an integer, default 2 when absent. The linked speed and feed values in the operation dialog use it (Section 8.4).

The JSON below shows the logical shape of one library. It is not the stored form: the library is stored in SQLite (Section 9.1). No JSON export is built.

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
      "hOffset": 3,
      "holder": {
        "gaugeLength": 38.1,
        "segments": [ { "height": 17.46, "lowerDiameter": 47.0, "upperDiameter": 47.0 } ]
      }
    }
  ]
}
```

Rules:
* `id` is unique. `number` is the control's tool number (the T word), unique within the library, and at least 1. It is not a pocket. The pocket is controller state (D-15). `hOffset` (optional, integer from 1 to 200) is the H number for `G43`. It defaults to `number` and must match the H offset set in the control's Tool Library (D-46).
* Tool types: `flat_endmill`, `ball_endmill`, `drill`, and `face_mill` (D-94). Others are added with their stage.
* Lengths are entered in mm. Inch input is converted on entry.

**Tool library manager (S1, D-30).** A UI in the main window (Section 8.6) lists, adds, edits, duplicates, and deletes tools.
* Changes are written to the library database in the user folder on save, in one transaction (Section 9.1).
* A save that leaves two tools with one `number` is refused, and the manager names both tools.
* Deleting a library tool does not change any project. Each project keeps its own snapshot (Section 4.5).

### 4.4 Operations and strategy parameters
Each operation has identity fields and one `strategy` block. The strategy block holds a resolved value for every parameter the operation uses (D-19). The example is pocket-specific; the other strategies follow the same shape.

```json
{
  "id": "OP01",
  "name": "Pocket 1",
  "setupId": "S1",
  "toolId": "t-6mm-flat",
  "geometry": { "outline": { "vertices": [[-20, -10, 0], [20, -10, 0], [20, 10, 0], [-20, 10, 0]] }, "islands": [] },
  "strategy": {
    "id": "pocket.contour_parallel",
    "schemaVersion": 1,
    "parameters": {
      "depthTopFrom": "stockTop",
      "depthTopOffset": 0,
      "depthBottomOffset": 0,
      "stepdown": 2,
      "stepover": 2.4,
      "radialStockToLeave": 0,
      "axialStockToLeave": 0,
      "feedXY": 1200,
      "feedZ": 400,
      "spindleRpm": 12000,
      "coolant": "flood",
      "heights": { "clearance": 25, "retract": 15, "feed": 12 }
    }
  }
}
```

The `geometry` block stores the picked points as coordinates in the model frame (Section 4.6). The example is abbreviated.

**Identity fields**

| Field | Rule |
|---|---|
| `id`, `name` | `id` is unique in the project. `name` is free text. |
| `setupId` | Required. Must match a setup. |
| `toolId` | Required. Must match a tool in the library. |
| `geometry` | Required: the loops (`outline`, `islands`) or drill points (`points`) picked in the viewport (D-8, D-24). Stored as model-frame coordinates. A contour also stores `pick` (`edge` or `floor`; absent plans as `edge`) and `islandTops`, the top Z of each island, parallel to `islands` (D-88; absent or empty plans every island at full height). |
| `strategy.id` | Required. Must be a strategy allowed for the active stage (Section 7.2). |
| `strategy.schemaVersion` | Required. The version of that strategy's declaration. |
| `strategy.parameters` | Every parameter the strategy declares, with a resolved value. |

**Strategies (S1)**

| Strategy id | Parameters, by group |
|---|---|
| `contour` | Geometry: `depthTopFrom`, `depthTopOffset`, `depthBottomOffset` (the bottom is the picked floor, D-81). The pick sets the side: `pick` `edge` (default; outside profile) or `floor` (clears inside, keeps islands; D-88). Passes: `stepdown`, `roughing` (`none` default, `stockEdge`; D-87), `stepover` (shown when `roughing` is `stockEdge`), `radialStockToLeave`, `axialStockToLeave`, `cutDirection` (`climb` default, `conventional`; D-71). Linking: `leadIn` (`none` \| `arc` \| `line`), `leadInLength` (mm; used when `leadIn` is not `none`). Plus Tool & Speeds and Heights. M1 accepts `leadIn` = `none` only; the planner rejects other values. |
| `pocket.contour_parallel` | Geometry: `depthTopFrom`, `depthTopOffset`, `depthBottomOffset` (the bottom is the picked floor, D-81). Passes: `stepdown`, `stepover`, `radialStockToLeave`, `axialStockToLeave`, `cutDirection` (`climb` default, `conventional`; D-71). Plus Tool & Speeds and Heights. |
| `drill.cycle` | Cycle: `cycle` (`G81` \| `G83`), `peck` (G83 only), `dwell` (default 0), `zBottomOffset`. The bottom is the picked hole's model bottom plus `zBottomOffset` (D-81). Plus Tool & Speeds and Heights. |

**Common groups (S1)**

| Group | Parameters | Rule |
|---|---|---|
| Tool & Speeds | `feedXY`, `feedZ` (mm/min), `spindleRpm`, `coolant` (values as defined by the dialect, Section 7.3) | Built-in values, linked (D-61): spindle speed from the surface speed (200 m/min mill, 30 m/min drill) over the tool diameter, rounded to a whole rpm and capped by `max_spindle_rpm`. Feed XY is 0.05 mm per tooth × flutes × spindle speed, capped by `max_feed_mm_min`. Feed Z is one third of Feed XY. Coolant is `flood`. |
| Heights | `heights.clearance`, `heights.retract`, `heights.feed` | `clearance` is stock top + the profile's `clearance_z` when set, else stock top + 25 mm (from v4.63; it was `clearance_z` as a model-frame height, which fell below retract once the stock top was above 20 mm). `retract` is stock top + 5 mm and must stay at or above stock top (D-3). `feed` is stock top + 2 mm. |
| Geometry (contour, pocket) | `depthTopFrom`, `depthTopOffset`, `depthBottomOffset`, `axialStockToLeave` | The top is the start point set by `depthTopFrom` (`stockTop` default, or `modelTop`), plus `depthTopOffset`. The bottom is the picked floor face's model Z (stored with the geometry as `bottom`) plus `depthBottomOffset`, signed Z, positive up. The floor is the model face, not the stock. The offsets default to zero. `axialStockToLeave` is the finishing allowance above the floor, default zero (D-81). |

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

* **Types:** `length` (mm), `feed` (mm/min), `speed` (rpm), `integer`, `number`, `enum` (allowed values listed), `boolean`, `text`, `geometry` (picked loops or points, Section 4.6).
* **Named rules (S1):** `stockTop`, `stockBottom`, `toolDiameter`, `stockTop + 5`, `0.4 * toolDiameter` (default `stepover`), and the linked speed and feed rules of D-61. The rules are evaluated in `tpc-core` and have no free-form code.
* **Visibility:** `visibleWhen` hides a field when its condition is false (for example, `peck` only when `cycle` is `G83`). Hidden fields keep their values.
* **Ranges** are initial values for review (for example, `stepover` above 0 and at most the tool diameter). They are initial values (D-19), open to revision on review.

#### Defaults layers
A value resolves from four layers, lowest first:

1. **Built-in:** the declarations in `tpc-core`. The machine profile (Section 7.2) sets some of them: `clearance_z` is the clearance default, and `max_spindle_rpm` and `max_feed_mm_min` cap the spindle speed and feeds (D-61).
2. **User defaults:** the `userDefaults` store in the library database in the user folder (D-22, D-31; Section 9.1), keyed by strategy id. Values only. Not part of any project. Written from the operation dialog and restored to factory defaults in S1.
3. **Project defaults:** the optional `defaults` block in the container's `project.json` (Section 4.5). Values only.
4. **Operation:** `strategy.parameters`. This is the value the program uses.

A material preset chosen for an operation (D-62) overrides layers 1 to 3 for that operation: the built-in cutting data (spindle speed, chip load, and the feeds that follow them), the user defaults, and the project defaults. It applies to that one operation only. An explicit value in layer 4 is still never changed by a preset.
When an operation is created, or a field is reset, its value is resolved from layers 1 to 3 at that moment and written to layer 4. The file therefore holds every value the program uses, and the program can be regenerated from the file alone. Changing a preset or the project defaults later does not change existing operations. The dialog shows no tag. A field offers a reset when its value differs from the built-in value (Section 8.4).

#### Unknown keys, versions and validation
* **Unknown keys** are kept in place and written back unchanged on save. This applies to the project, setups, operations, the strategy block, parameters, tool library entries, and the `userDefaults` store. The app never drops a key on save.
* **A declared key with a bad value** (wrong type, outside range, or not an allowed value) is a reject on load (Section 6.1). The dialog refuses the edit and shows the allowed range.
* **A key the strategy does not declare** is preserved, ignored by the generator, and listed as a warning (Section 6.2).
* **Versions:** a lower `schemaVersion` is migrated on load and written only when the user saves. A higher one is a reject: the file is not loaded or saved.

### 4.5 Project file (`project.json` inside `<name>.tpc`, schemaVersion 1)

```json
{
  "schemaVersion": 1,
  "units": "mm",
  "source": { "kind": "step", "entry": "model/part.step", "originalName": "bracket.step", "sha256": "9f2c…" },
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
      "hOffset": 3,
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
      "geometry": { "outline": { "vertices": [[-20, -10, 0], [20, -10, 0], [20, 10, 0], [-20, 10, 0]] }, "islands": [] },
      "strategy": {
        "id": "pocket.contour_parallel",
        "schemaVersion": 1,
        "parameters": {
          "depthTopFrom": "stockTop",
          "depthTopOffset": 0,
          "depthBottomOffset": 0,
          "stepdown": 2,
          "stepover": 2.4,
          "radialStockToLeave": 0,
          "axialStockToLeave": 0,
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
* **Container (D-25):** the project is one file, `<name>.tpc`. It is a zip archive with these entries:
  * `project.json`: this schema.
  * `model/part.step`: the imported STEP file, embedded as a copy. It is the geometry source of truth for the project. `source.sha256` is the hash of the STEP file last imported.
  * Any other entries are written by the app only if a later revision adds them. Unknown entries are kept on save.
* **Save:** the container is written to a temporary file beside the target and then renamed over it. A failed save leaves the previous file intact.
* **Location and paths:** the container is the only store for CAM data. It has no paths outside itself. The STEP model is inside the container. `load_project` reads only the container.
* **Opening a STEP (S1):** opening a `.step` file creates an unsaved project. The first save writes `<name>.tpc` beside the STEP file, by default. `.tpc` files open directly.
* **Snapshots (D-22):** `tools` holds a copy of each library tool the operations use, as the full library entry (Section 4.3), in first-use order. `machine` holds the profile id and a copy of the machine profile. The example abbreviates the holder and the profile. The program is generated from these copies alone. Changing the library or the user folder does not change an existing project. Refreshing a copy is an explicit user action (`Project::snapshot_tools`, `Project::snapshot_machine`).
* Each tool's `id` is the `toolId` that operations use.
* **Migration:** the `project.tpc.json` form is retired. The S1 test fixtures are converted to the container (Section 11.1). The app does not read the old form. Confirmed by the owner, 2026-12-15: the owner has no real projects in the old form (D-55).
* **`defaults`** (optional): values by strategy id. This is the project layer of the defaults in Section 4.4. Absent means no project defaults.
* **`operations`:** list order is program order. There is no separate history or rollback marker (D-47).
* **`presetId`** (optional, v4.50, 4.3, D-62) on an operation: the id of the tool's preset chosen on the card. `""` is the Default preset (the built-in cutting data). Absent when no preset was chosen. The linked values are stored as every value is (D-19). The id makes a reset return to the preset's values (Section 4.4). Unknown to older builds, which keep it on save. `schemaVersion` stays 1.
* **`modelCheck`** (optional, D-54) on an operation: set by a model update (Section 4.6) when the operation fails a check. It is an object with `valid: false` and `failedChecks`, a list of the failed check messages, for example `{ "valid": false, "failedChecks": ["outline vertex 0 is 0.011 mm from the nearest edge"] }`. Absent means the operation passed the last check, or has not been checked against the current model. The file holds failed checks only. Flags (4.6 check 4) go to the report and are not stored. Load shows the stored state and does not re-run the checks. An update sets or clears `modelCheck` on every operation in the same command. Editing or replacing an operation's geometry (v4.28, D-57) runs the Section 4.6 checks for that operation against the embedded model in the same command as the edit: `modelCheck` is set when a check fails and cleared when all pass. A setup whose WCS is not the model frame refuses the edit. Setting a parameter (v4.30, D-58) and inserting an operation run the same checks, so an edit to `depthTop`, `depthBottom`, `zBottom` or `heights.retract` updates the stored result. Each edit is one undo step.
* The key is optional and unknown to older builds, which keep it on save (Section 4.4). `schemaVersion` stays 1.
* **Picked geometry (v4.25, D-55).** A drill cycle (`drill.cycle`) takes points only, and at least one. A milling strategy (`contour`, `pocket.contour_parallel`) takes an outline loop and optional island loops, and each loop needs at least three vertices. Picked geometry is not checked against the model when it is picked. Update model does that (Section 4.6).
* **Unknown keys and versions:** Section 4.4.
* The example's stock top is 10 mm, so the retract of 15 mm is at or above it (D-3).

---

### 4.6 Model update and invalidation (S1, D-26)
The owner re-exports a part from a CAD application and imports the new STEP file into the open project.

**Command:** `Update model…` takes a STEP file and runs the checks below. It shows a report first. Nothing changes until the user applies it. On apply, the new STEP replaces `model/part.step`, and the container is saved (Section 4.5). Applying a model update is one Undo/Redo command (Section 8.7).
**Rules (v4.27, D-56):** (1) Update model is refused while the project has a file and unsaved edits, because the apply saves the container and would also write those edits. The user saves or discards first. A project with no file yet is not refused, because it is not saved by the update. (2) The report carries the SHA-256 of the STEP bytes it checked. Apply takes that value and refuses a file that no longer matches, so the user only applies what they previewed. (3) Closing a project with unsaved edits is refused unless the user chooses to discard them. Opening or importing is refused in the same case.

**Checks, per operation:**
1. **Frame.** The report names any change in the bounding-box position larger than 0.01 mm. The loop and point checks use the stored coordinates unchanged, so a moved frame normally fails them.
2. **Loops.** Each vertex of `outline` and each `islands` loop must lie within 0.01 mm, in the XY plane, of an edge of the new model projected onto XY. The height of the edge does not matter, because the planner cuts a loop's XY at the operation's depths (D-74). A vertex that is within no edge's XY projection fails.
3. **Drill points.** Each `points` entry must lie within 0.01 mm, in X and Y, of the centre of a circular edge of the new model.
4. **Depths.** The operation's bottom (the picked floor Z, or the picked hole's bottom for a drill, plus its bottom offset) must not be below the new model's bottom, to within the tolerance. If the new model's top is below the operation's top, the report flags the change, and the operation is not invalidated. Its stored start point and offsets stay as they are (the S1 defaults rule in Section 4.4 applies to new operations only).
5. **Picked floor (D-81).** A picked floor Z, or a drill's picked hole bottom, must still be a level of the new model, to within 0.01 mm. If not, the operation fails. The floor's loops are checked by item 2.
6. **Retract (D-3).** `heights.retract` must still be at or above the new stock top. If not, the operation fails.
7. **Overhang (D-88).** A contour picked by an edge loop (`pick` = `edge`, or no `pick`) is cut outside its outline from the stock top down to the loop's Z. Any model point above that Z that lies outside the outline, by more than 0.01 mm, is an overhang and the operation fails with the point named. A floor pick is not checked this way, and a loop with fewer than three vertices is left to item 2.

**Results:**
* **Valid:** the operation is kept. Its toolpath is regenerated from the stored values (Section 4.4).
* **Invalid:** the operation stays in the file, with the failed check named. Its failed checks are saved in the operation as `modelCheck` (Section 4.5, D-54). It produces no toolpath and no G-code. The planner refuses the whole program while any operation is invalid, and names the operations (D-58), so no operation is silently left out. Post re-runs the checks for every operation before the planner runs (D-59), so a stale stored result cannot let a program through. The user re-picks its geometry, fixes its parameters, or edits or deletes it.
* Toolpaths are not stored. They are derived from the file and regenerated after each update.
* A check failure is not a reject on load. The container opens, and the failed operations are shown as invalid.

**Tolerance:** 0.01 mm, fixed for S1. A setting comes later only if a real model needs one.

**Not checked:** whether a passing operation still describes the intended feature. A loop can pass by landing on a different edge that happens to be in the same place. A wall moved outward can also pass: a corner still lies on the longer edge (the F4 (b) limit, v4.23). The report lists each valid and invalid operation so the user can review them.

---

<a id="5-geometry-toolpaths--motion-tpc-geom-tpc-sim"></a>
## 5. Geometry, Toolpaths & Motion (`tpc-geom`, `tpc-sim`)

### 5.1 Ingest and display [S1]
* STEP is read through an OCCT binding today. **`truck-stepio` is not used**: its ruststep parser rejected the Fusion AP214 export (D-48). monstertruck, a fork of it, parses that file (Section 11.5).
* **Kernel decision (v4.21, D-51, OD-19):** `cadrum`/OCCT is kept. `monstertruck` 0.4.3 was tested as a replacement and is not adopted; results are in Section 11.5.
* **Truck AP214 result (v4.18, D-48):** `truck-stepio` 0.3.0 passed the known-volume AP214 M0 export in `tpc/testdata/m0_block_ap214.step`. It read one shell and nine faces, tessellated 380 triangles, returned the exact M0 bounds, and gave 48101.77 mm³ versus 48101.16 exact. A local raw Fusion AP214 export was rejected by ruststep 0.4.0 at `DATA;` during parsing; header normalization did not make it importable. This does not establish Fusion AP214 support.
* Binding: `cadrum` 0.9.3 (chosen in M0, D-14). `cargo build` downloads a prebuilt OCCT 8.0.2 for the target (macOS arm64 verified; Windows and Linux listed by the crate). Pin the crate version and record the OCCT version. `opencascade-rs` was not evaluated.
* STEP input (v4.0): the targets are AP214 and AP242, from any CAD application. The reader accepts an AP242 file exported by SolidCraft, and the M0 fixture reads with the expected volume and bounds. AP214 is not yet tested. S1 adds an AP214 fixture exported from Fusion (Section 11.1). AP203 is not a target.
* Geometry is selected by explicit picks in the viewport, stored as coordinates (D-8, D-24). A contour or pocket is picked by its floor face: the face's boundary is the outline, its inner boundaries are islands, and its Z is the floor (D-81). A drill is picked by its hole face: the hole's centre is the point, and its model bottom is the bottom (D-81). Automatic feature recognition is out of scope for S1 (OD-6). Face names from a CAD file are not used.
* Display meshes come from OCCT `BRepMesh_IncrementalMesh`. Display only; not used for collision.
* **Import defaults (v4.25, D-55).** A STEP import starts an unsaved project with one setup, `S1` "Top", with its work zero at the Top Centre of the stock (`G54`): X and Y are the middle of the stock and Z is its top (D-83). Its stock box is the model's bounding box with no allowance, in the relative mode with zero offsets (D-80). A model with no extent on an axis is refused.

### 5.2 2D offsets and pocketing [S1]
* `cavalier_contours` provides offsets of closed polylines with arc segments. It does not provide pocketing strategies.
* Pinned to **0.7.0** (docs checked). Arc segments are stored as bulge `tan(θ/4)`, which the library limits to [−1, 1], i.e. at most 180° per segment (Section 14.4). Split longer arcs and full circles before calling `parallel_offset()`. This split is internal to offsetting (D-29, Section 4.2). A positive offset distance moves a counter-clockwise polyline inward.
* **Contour (D-88):** `pick` = `edge`: one offset loop outside the bottom loop, at tool radius + `radialStockToLeave`, cut from the stock top to the loop's Z. An overhang above the loop is refused. `pick` = `floor`: the pocket's levels inside the outline, with each island avoided only at the levels below its top (`islandTops`).
* **Pocket (contour-parallel):** repeated inward offsets by `stepover` until the offset set is empty. Islands are treated as holes in the offset set.
* Pocket validity: no self-intersecting loop (a reject, Section 6.1). A loop narrower than the tool diameter is valid. Its centre path lies inside the allowed region by construction (D-21).
* Sharp inside corners of the pocket outline are not reached by a round tool. They leave a residual that S1 reports (Section 6.2). S1 does not clear it.
* **Rest machining (wish, unscheduled):** a later pass that clears material left by the pocket levels, such as the corner residual (D-21). It needs a residual map from the offset set. It is a strategy with its own parameter declarations (Section 4.4). It is a candidate for after S1, alongside the strategies in OD-13 (D-20).
* **Cut direction (D-71):** each pocket and contour operation has `cutDirection`, `climb` (default) or `conventional`. The planner orients each loop from its uncut side: the pocket wall and crescents have material outside, islands and the contour have it inside. Climb puts the material on the left of travel. Conventional reverses every loop. The start vertex is the largest x, then the lowest y.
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
Transition retract → A index (only if `a_deg` changes) → WCS selection (G54–G59) → first move of the next operation. Two setups may select the same WCS (D-84): the program then writes the same word again, and the operator sets that slot's offset to the setup's origin before the setup runs. The program does not write the offset. A later post comment will advise the operator to set it (not M1b, D-84).

#### Work offsets in M1 (D-66)
* Each setup's WCS is moved by its origin, and its X and Y axes are the machine's. The planner converts each point from the model frame to its setup's WCS: `p_wcs = p − origin`. An undefined axis stays undefined. A turned X or Y axis is refused in M1.
* Clearance and retract are model-frame heights, as the stock-top checks are. The machine height of a model height is `model − origin.z`.
* The first setup's WCS is selected in the program start, after the `G21` header and before the first `G0 Z`. A later setup change retracts to clearance in the old frame, selects its WCS (`wcs_slot`, G54 is 1 and G59 is 6), and then makes the first move, in the new frame. Every axis is written after a selection, because the controller's modal position is in the old frame.
* The preview draws points in the model frame, so each setup's toolpath sits on the model where it is cut.

### 5.4 Lathe (XZ) [deferred, OD-10]
Not in scope for S1–S4. When lathe is reopened, its rules are specified then. Rules already decided for that work: nose-radius compensation by pre-offsetting paths, not G41/G42 (D-4). Insert relief angles are clearance inputs, not offset inputs. Threading (G76) takes a `ThreadSpec` and is checked against the lathe dialect.

### 5.5 Stock model and collision [S2]
* **Stock model:** a top-down voxel heightfield per setup, updated after each operation (OD-4). Grid resolution is a profile setting, default 0.1 mm.
* **Material-removal display (S2, D-36):** a simulation run cuts the stock as the playback advances. The removal follows the same tool sweeps as the collision check, and the display and the check read the same heightfield.
* **Cross-setup stock (S3, gap, OD-20):** the heightfield above is top-down in one setup's frame. In S3 (3+1), material removed in one setup must still be absent in the next setup, which has a different orientation, and one heightfield per setup does not carry it. Options, not decided: (a) a tri-dexel grid in the stock frame, which is exact for A indexes of 0, 90, 180, and 270 degrees because they line up with the machine axes, and approximate at any other angle; (b) a voxel grid; (c) resampling the heightfield into each setup's frame, which loses undercut and side-wall detail. S4 wrapping may suit a polar or cylindrical grid. S1 and S2 are not affected. The choice is made when S3 starts, and no tri-dexel code is built before then.
* **Accuracy:** exact for the S1 tool types (flat, ball, drill) cutting from the top, to the grid resolution. A tool that undercuts (T-slot, dovetail) is outside S1 and would need a different model.
* **Performance:** frame-rate and update-cost targets are not yet measured. They are set at S2 exit.
* **Tool and holder sweeps:** the tool and holder are swept along each linear segment. Each sweep is a convex hull of the tool at its two ends. Arcs are sampled at a chord tolerance from the profile. Sweeps are built in ToolpathCraft; `parry3d` supplies the distance and intersection queries.
* **Checks:**
  * Tool and holder sweep against the stock heightfield, reporting the operation and segment.
  * Holder against the final part tessellation.
  * Rapid-plane clearance against the stock top and the fixture bounds.
* These checks verify ToolpathCraft's own output.
* **Workholding library and manager (S2, v4.0, D-30):** named fixture definitions for frequently used jigs. The fixture-bounds check above and setup planning use them. The file `workholding-library.json` follows Section 4.3 (schemaVersion, unknown keys preserved). Location: the user folder (D-22). Projects snapshot the fixtures they use, as they do tools (Section 4.5). The manager UI (Section 8.6) lists, adds, edits, duplicates, and deletes fixtures. **Scope:** which fixture types the library holds (vises, clamp kits, plates, parallels), and which fields it records for each (bounds, height, clamp zones). Open as OD-16, to be decided at the start of S2.

---

<a id="6-ingest-validation-rejects--warnings"></a>
### 5.6 Facing [S1, D-94]

* **Region and depth.** The whole top of the setup's stock box. The top is the stock top (or the model top) plus the top offset. The bottom is the picked top face's Z plus the bottom offset; with no pick it is the top minus `skimDepth` (default 0.5 mm). Levels are `stepdown` apart from the top to the bottom plus the axial stock to leave, as for a pocket (D-81).
* **Passes.** Lines along the long side (default), the short side, or an angle from +X. They step across by `stepover` (default 0.6 x tool diameter, at most the diameter), adjusted to `width / ceil(width / stepover)` so they are evenly spaced. The first line is placed so the tool engages one stepover of material, and the last reaches the far edge. Coverage: every stock point is within a tool radius of a line.
* **Ends.** Each line runs from a tool radius plus `edgeMargin` (default 1 mm) outside the stock to the same on the other side, so every plunge, turn and lift is in air. A slanted line is cut to the stock's bounding box grown by that distance, which keeps it clear at both ends.
* **Pattern and direction.** One way (default): every pass cuts the same way, so every pass is climb (material on the left of travel under M3, D-71) or every pass is conventional; after each pass the tool lifts straight up to retract height, crosses at retract (v5.02, D-98; it was clearance, D-94), and rapids down to the feed height outside the stock before the plunge feed (owner direction, 2026-12-20; the lift is its own move, so it shows as a lift on a per-axis machine too). Zig-zag: passes alternate, with the turn a feed move at cut depth along the outside of the stock, so every second pass is the other cut direction. A zig-zag link that would pass within a tool radius of the stock (a slanted pass near a corner) lifts instead.
* **Tools.** A flat endmill or a face mill. The linked speeds and feed use the tool's diameter and teeth, as for any mill (spec 8.4), capped by the machine.
* **Not in this version.** Facing a picked face's outline only, a finishing pass with its own feed, and an insert-specific preset for face mills.

### 5.7 Adaptive pocket [S1, D-95]

* **Region and depth.** The pocket's: the picked floor face's outline (or, for an open outline, the stock edge), its islands with their tops (D-88), the radial and axial stock to leave, and the depth levels of D-81. Every level clears the whole region; an island stands only at the levels below its top. The default stepdown is 1 x tool diameter, because the engagement is small (keep it within the flute length).
* **Rings.** The tool-centre region is the outline inset by the tool radius plus the radial stock to leave, less each standing island grown by the same. It is rasterised at about a sixth of the optimal load (at most 2.5 million cells). A fast-marching distance field runs from the entry point through the region, kept half the optimal load back from the walls, and ring k is its contour at the entry radius plus k x the optimal load (default 0.12 x tool diameter, at most the diameter). Contours are smoothed and simplified to a quarter of a cell. A ring that meets a wall ends there, so several arcs can share a level. Rings run with the material on the left under climb (clockwise round the entry), and reversed for conventional.
* **Wall and island loops.** After the rings, the exact tool-centre loops (the pocket machinery's first level, clipped where an island meets the wall) finish the level at the radial stock to leave. Each starts at the loop vertex nearest ground the rings have cleared, reached by a short feed move from a plunge point on the rings. For an open outline the region is the stock grown by a tool radius less one and a half optimal loads, so the rings reach every stock edge and no outer wall loop is cut.
* **Entry.** The roomiest cell of each connected region (the largest distance to a wall) is where the helix goes: a path circle of `helixDiameter` (default 0.5 x tool diameter) descending at `rampAngle` (default 3 degrees) in half-turn arcs, then one flat turn at the bottom, then a feed to the first ring. It cuts a hole of the path diameter plus the tool diameter. A region too narrow for the helix gets a plunge at its roomiest point instead (flat endmills plunge poorly: pre-drill a narrow pocket). Every later ring or arc starts with a plunge on the previous ring, which the tool has already cut at that level, then a feed to its start. The helix starts at the top of the level (the floor of the level above).
* **Links.** Between chains the tool lifts to retract height, crosses and drops to the feed height (D-98; facing lifts to clearance, D-94), whatever the machine's G0 mode. The approach after a tool change crosses at clearance. A "stay at depth inside cleared ground" link is a later option.
* **Parameters.** Stepdown, optimal load, radial and axial stock to leave and cut direction (Passes); helix diameter and ramp angle (Entry). All are three-tier (builtin formula, user default, per-operation override with reset).
* **Machining notes.** At 12 percent engagement the real chip is thinner than the programmed chip load; raise the feed by hand if the cut rubs. Slots narrower than about 1.3 x the diameter need trochoidal milling, a separate later strategy.
* **Not in this version.** Trochoidal slots; chip-thinning feed boost; corner slowing; a finishing pass with its own feed; stock-aware entry on partly cut stock (S2 stock model).


### 5.8 Trochoidal slot [S1, D-96]

* **Region and depth.** The geometry is the pocket's: a picked slot floor face gives the outline and floor, with depth levels as D-81. The default stepdown is 1 x tool diameter (keep it within the flute length). A slot narrower than about 1.3 x the diameter needs this strategy; a region wider than 3 diameters across the loops is refused with "use Adaptive".
* **Loops.** The tool-centre region is rasterised as for adaptive. Stations come from isolines of the distance field from one end of the slot, one `advance` apart (default 0.1 x the diameter, at most the diameter). Each station gets a circular loop (32 points per turn) of radius equal to the clear distance to the wall at that station less a small gap, so the loop stays inside the walls. Flat slot ends are trimmed (a station is kept only when its clear radius is at least 0.85 x the window maximum over +/- 0.4 x the diameter) so the pinched ends do not cause a heavy cut; the station line is then carried on at both ends, re-centred across the slot, while a full-size loop (0.85 of the reach) still fits, so a smaller tool's loops reach the end too. Climb is clockwise loops, conventional counter-clockwise.
* **Entry and wall pass.** A helix (the adaptive Entry parameters, `helixDiameter` and `rampAngle`) goes down at the first roomy station, then one forward chain of loops; a backward chain runs too only when the helix station is more than one advance from the start. After the loops, the exact wall loops finish the level at the radial stock to leave.
* **Links.** Between chains the tool lifts to retract height, crosses and drops, as for adaptive (D-98).
* **Parameters.** Stepdown, advance per loop, radial and axial stock to leave, cut direction (Passes); helix diameter and ramp angle (Entry). All three-tier.
* **Machining notes.** The load is set by the advance, not the slot width: a small advance means light cuts at a high feed, and the chip is thinner than programmed. Peak load is at the loop sides next to the walls. At 3000 rpm (the machine maximum) keep the feed rate in view of chip load.
* **Not in this version.** Branched slots, open-outline slots, chip-thinning boost, arc-fitted loops, a "stay at depth" link.


### 5.9 Bore [S1, D-97]

* **Geometry.** Each hole's cylindrical wall is clicked, as for a drill (D-81), and clicked again to remove it. A wall gives the centre, the radius and the bottom (the holes of one operation share a bottom, as drills do): the lowest Z of the wall, which is the floor of a blind hole and the model bottom of a through hole. The depth rules are the pocket's (top from the stock or model top plus an offset, bottom from the pick plus an offset, axial stock to leave). A tool as big as the bore, less the radial stock to leave, is refused with "use a drill".
* **Path.** For each hole in pick order, and for each level from the top down: lift to retract height (the approach after a tool change is at clearance), rapid over the helix start (below the first level, rapid down to 1 mm above the level, since the column is cleared air), feed to the level's top, then a helix at the centre down to the level's Z in half-turn arcs with one flat turn (the Adaptive helix, D-95). Then a spiral of constant radial pitch `stepover` out to the wall circle, then the wall circle as two half-turn arcs at the tool-centre radius (bore radius less tool radius less radial stock to leave). The whole disc is cleared. Holes are cut one at a time, each in full.
* **Helix.** The helix path radius is `helixDiameter / 2`, held within 0.9 x the tool radius so that the hole it cuts covers the centre and no core is left standing, and within the wall circle's radius. The ramp angle (default 3 degrees) sets the turns.
* **Direction.** Climb turns the spiral and the wall circle clockwise (material on the left); conventional turns them counter-clockwise.
* **Parameters.** Stepdown (default 0.5 x tool diameter: the helix ramp is a slot), stepover (0.4 x diameter), radial and axial stock to leave, cut direction (Passes); helix diameter and ramp angle (Entry). All three-tier.
* **Machining notes.** The helix is the heavy part: the cutter slots on the ramp, so keep the stepdown within what the tool and machine take at a full-width cut. Chip load on the spiral is set by the stepover. At 3000 rpm (the machine maximum) check the feed.
* **Measured.** A 40 mm bore, 6.35 mm tool, 2.54 mm stepover, in a cutting simulation: the whole disc is cleared; median load along the spiral equals the stepover within 20 percent and the peak is under twice it.
* **Not in this version.** Several bores in one operation; a short retract between levels; a held slug on a through bore; arc-fitted spirals.

## 6. Ingest Validation, Rejects & Warnings

### 6.1 Rejects (the project or a toolpath does not load or emit)
* A setup WCS matrix that is not a rotation (Section 5.3).
* An operation references an unknown `setupId` or `toolId`.
* Two tools in the library share a `number`.
* An operation `strategy.id` that is unknown, or not allowed for the active stage (Section 7.2).
* A strategy parameter that is missing (no default and no value), or has a value outside its type, range, or allowed values. This applies to user defaults and project defaults too (Section 4.4).
* A `schemaVersion` above the version the app supports, in the project, an operation's strategy, or `userDefaults` (Section 4.4).
* A cycle outside the supported set: G81 and G83 in S1 (D-46). Threading is deferred (OD-10).
* An arc whose plane is not XY, XZ, or YZ. An arc whose start, end, or center radius differs by more than 0.001 mm. A non-circle arc whose start and end coincide (Section 4.2).
* **Retract below stock top** for any operation (D-3).
* A pocket loop that self-intersects.
* Rotation about an axis other than machine X. A commanded angle outside travel. `z_transition` above `z_max_mm`.
* A stock box with zero or negative extent.
* A rotated setup in a project with `a_axis.enabled = false`.
* A `.tpc` container without a readable `project.json` or `model/part.step`, or whose STEP entry does not read as a solid (D-25).

### 6.2 Warnings (the project loads and emits)
* Engaged length (`stockTop − min cut Z`) exceeds `flute_length − flute_margin_mm`. Default margin 1.0 mm.
* An operation marked invalid by a model update (Section 4.6) is listed when the project loads. The user is warned, not blocked, so editing can continue.
* A key the operation's strategy does not declare. It is kept and ignored by the generator (Section 4.4).
* **Pocket corner residual:** sharp inside corners of a pocket outline leave material that the tool radius cannot reach. The warning gives the residual area per level (F1: about 7.7 mm² per level). S1 does not clear it. Clearing it is a later rest-machining strategy (D-21).

---

<a id="7-post-processing--g-code-tpc-post"></a>
## 7. Post-Processing & G-code (`tpc-post`)

### 7.1 Emitter [S1]
* The Rhai script for the active dialect (OD-2) provides the header, footer, and modal reset blocks. The Rust emitter core produces neutral motion blocks, and the script formats them as G-code (D-13). Other flavours, for example LinuxCNC and Mach4, are added as further scripts when they are scoped.
* **Complete output (v4.0, D-27):** the emitter writes every G0 rapid and every `T<n> M6` tool change that an operation requires. It does not drop, substitute, or suppress a motion or tool-change code. The only changes to a motion are the ones this section defines (`per_axis` splitting, the clearance hop, D-18 and D-23).
* **Rapids:** ToolpathCraft emits G0 for its own rapid motions. The Fusion-era "rapid restoration" rule is removed (D-1).
* **Rapid path geometry:** depends on the controller. The machine profile declares `g0_interpolation`:
  * `linear`: G0 is emitted as a single move. Use only where the controller's own G0 path is known to be safe.
  * `per_axis`: a G0 that changes XY is emitted as Z to clearance, then XY at clearance, then Z to target. A G0 with no XY change is one Z move (D-23).
  * **CNC12 (D-18):** the profile uses `per_axis`. The CNC12 G-code notes (GandMcodes, the G28 note, which refers to G0) say the control moves Z separately: Z up first, Z down last. The emitter does not rely on that order.
* **Arcs:** G2/G3 with G17, G18, or G19 selected by plane. Return to G17 after a non-XY arc. With `arc_format` `IJK` (default), I/J/K are relative to the start point, for every arc including full circles (D-29, Section 4.2). With `R`, the R word is written and large arcs and full circles follow the rules in Section 4.2 (D-45).
* **Feeds:** G94 (mm/min) in S1–S3. G93 for rotary wrapping (S4).
* **Canned cycles:** G98 or G99 per `retract`, then the cycle word with R, Z, Q, P, and F. G80 after each cycle group.
* **Tool change:** `T<number> M6`, then `G43 H<h>`, where `h` is the tool's `hOffset` (default: the tool number, D-46), when `toolId` changes and before the first operation. The T word comes before M6 (Centroid manual, GandMcodes §M06; verified). M6 also moves Z home and stops the spindle and coolant (GandMcodes §M06), so the emitter re-issues the spindle and coolant words after it. No separate M9 is emitted before M6 (D-17).
* **Spindle and coolant:** `S` with `M3`/`M4` on tool change or RPM change. `M7`/`M8`/`M9` on coolant change.

### 7.2 Machine profile (user library, snapshotted per Section 4.5)

| Field | Purpose | Default |
|---|---|---|
| `dialect` | Name of the Rhai dialect script (OD-2) | — |
| `rapid_feed` | Machine max rapid, for cycle-time estimates | — |
| `g0_interpolation` | `linear` \| `per_axis` (Section 7.1) | `per_axis` (conservative) |
| `clearance_z` | Z used for `per_axis` rapids and rapid-plane checks. Also the built-in clearance height (Section 4.4, D-61) | — |
| `max_spindle_rpm` | Spindle speed limit. Caps the built-in and preset spindle speeds (D-61, D-62), and refuses an explicit speed above it on the card and at Post (D-64). Copied into the project when a machine is chosen (D-65) | — |
| `max_feed_mm_min` | Feed limit in mm/min. Caps the built-in feeds (D-61) | — |
| `z_max_mm` | Machine Z travel top, for transition checks | — |
| `travel_mm` | Linear travel per axis, `{x, y, z}: [min, max]` in machine coordinates (v4.1). Used for travel checks | — |
| `home_mm` | Machine position for the tool-change and retract moves (v4.1). Used by `G53_G0_Z0` | — |
| `spindle_nose` | Spindle nose and gauge geometry: nose diameter, length to gauge (v4.1). Used by the S2 holder and head checks (Section 5.5) | — |
| `retract_style` | `G53_G0_Z0` \| `clearance_plane` | `G53_G0_Z0` |
| `arc_format` | `IJK` \| `R`. User-selectable (D-45). Rules in Section 4.2 | `IJK` |
| `native_units` | The control's native units, `mm` or `in` (Section 7.3) | — |
| `a_axis.enabled` | Allows 3+1 (S3) | `false` |
| `a_axis.sign` | `+1` or `-1`, controller A convention | — |
| `a_axis.travel_deg` | `[min, max]` A travel | — |
| `rotary_center_mm` | Machine XYZ of the rotary axis at A0 (S3) | — |
| `retract_margin_mm` | Margin above the stock for transition retracts | `5.0` |
| `flute_margin_mm` | Margin for the flute-engagement warning | `1.0` |
| `angle_tolerance_deg` | Tolerance for top-down and A = 0 tests | `0.1` |
| `grid_mm` | Stock heightfield resolution (S2) | `0.1` |
| `allowed_strategies` | Strategy ids accepted, per stage | S1: `contour`, `pocket.contour_parallel`, `drill.cycle` |

**Machine manager (S1, D-30).** A UI in the main window (Section 8.6) lists, adds, edits, duplicates, and deletes machine profiles. Each profile is one row in the library database, keyed by its id (Section 9.1). It holds the controller dialect, the geometry and kinematics fields above, and the rotary axis fields (S3).
* Profile ids are checked before they are stored (Section 9.1).
* A project keeps a copy of the profile it uses (Section 4.5). Changing a profile does not change an existing project.
* The fields `travel_mm`, `home_mm`, and `spindle_nose` are v4.1 entries for the owner's machine. Their values are not yet measured or checked against the machine.

### 7.3 Centroid CNC12 dialect (`centroid.rhai`, S1)
Checked against the local Centroid documentation in `~/Developer/CentroidDocumentation_MD` (Section 14.3).

* **Planes:** G17 = XY (mill default), G18 = ZX, G19 = YZ. G18 is used only for non-XY arcs.
* **Arcs:** G2/G3 with incremental I, J, K from the start point by default. Full circles are one command with I/J/K (D-29, Section 4.2). The CNC12 profile defaults to `IJK`. `R` can be selected (D-45).
* **Absolute mode:** G90 in the header.
* **Units:** G21 in the header. G20/G21 select how the job file is read and do not change the control's native units. The profile must record the native units.
* **Inverse time (S4):** G93 with `F = 1.0 / block_time_min` on every simultaneous rotary block. G94 restores mm/min on 3-axis blocks.
* **Tool and cycles (S1):** M6, G43/H, M3/M4/M5, M7/M8/M9, G80–G85, G98/G99 are all in the mill manual's G-code table. Tool change (`T<n> M6`) and the G81/G83 word syntax (R, Q, G98, G80) are verified against the manual's examples.

---

<a id="8-data-flow--frontend"></a>
## 8. Data Flow & Frontend

### 8.1 Pipeline

```
[Any CAD application] ──export STEP (AP214 / AP242)──► part.step     (file import, S1)
[ToolpathCraft UI] ──► <name>.tpc: project.json (tool and machine snapshots, operations) + model/part.step   [libraries: user folder, D-22]
[Update model…] ──► new STEP ──► checks (Section 4.6) ──► valid operations kept, invalid ones marked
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
* **Browser tree (left, D-37; `BrowserTree.vue`):** a tree docked to the left window edge. The root is the project (D-68): its name is the file name, or "Project" when no file is open. Its folders are the setups, one per setup in order (D-66). A project with no setups says so under its root. Each folder lists its operations in program order (D-47). The Tool Library is a link at the foot of the tree, outside the setups. Each row shows its number, name, tool number, and estimated cycle time, and has a visibility toggle. The Tool Library branch opens the tool library manager (Section 8.6). A-angle badges appear only in 3+1 mode (S3).
  * **Setup folders (D-66):** each folder shows its name and WCS slot. The active setup is marked, and new operations go to it. Clicking a folder makes it active. The folder's menu (⋯) has Edit..., which opens the Setup card. The ribbon Setup command adds the setup, makes it active, and opens its card (v4.76). While the folder has focus, the viewport draws an X, Y, Z triad at the setup's origin (v4.76).
  * **Setup card (D-66):** name; WCS slot (G54 to G59; setups may share one, D-84); origin in the model frame, in mm; stock in the model frame, in mm, in one of two modes (D-80): **Relative size box** (the offsets for each side in X and Y, the top and the bottom, and round up to nearest; the box is the model's bounding box plus them, and it follows the model when the model is updated) or **Fixed size box** (for each of width, depth and height: its size, its model position, Center, Min or Max, and an offset from that position; the box keeps its size and follows its position when the model is updated). Relative needs a model. The project's machine, whose row opens the machine chooser (7.2, D-65). Work holding (S2) is greyed. Delete on the folder's menu deletes the setup at once, with no dialog, and Undo restores it (D-69). OK applies the card as one undo step, "Edit setup". A refused value keeps the card open and gives the reason (a blank name, a slot outside G54 to G59, a zero stock extent). Escape is Cancel.
  * **Docking (S1, v4.5):** the panel docks to the left edge. Its width is set by dragging and saved in `ui-state.json` (Section 8.5). The operation card is a floating panel (D-43, Section 8.4). Undocking the tree is not in S1.
  * **Two views (D-38, S1):** a small toggle in the Operations branch header switches between two views.
    * **Sequence (default):** operations in program order. Drag-to-reorder is available here, and each reorder is an undoable command (Section 8.7).
    * **By tool:** operations grouped under each tool (tool number and name as the group heading). Display only: the program order does not change. Reordering is disabled here, and the branch header shows "View only". Each group lists operations in program order.
    * The view choice is saved in `ui-state.json` (Section 8.5), not in the project. Selection (D-36) works the same in both views.
  * **Selection (S1, D-36):** selecting an operation in the tree shows its toolpath in the viewport. The visibility toggles add other toolpaths.
* **Playback & DRO bar (S1):** in the viewport column along the bottom of the viewport width. Play/pause, speed multiplier, single-block stepping, live X/Y/Z readout. An A readout appears only in 3+1 mode (S3). The layout is set in Section 8.9.
* **Playback linkage:** each G-code line maps to a segment with a line index and operation ID. Scrubbing highlights the G-code line, and selecting a line moves the scrubber.
* **Cycle time:** labelled "estimate." Computed by ToolpathCraft from move lengths and feeds, plus rapids at `rapid_feed`, plus tool-change time (D-10).
* **Post settings (S1, D-40):** dialect, retract style, arc format, `g0_interpolation`, and export of the `.nc` file. They open as a dialog from the Post command in the Actions section of the ribbon (Section 8.5), not as a docked panel. Dialect, retract style, arc format (`IJK` or `R`, D-45), and `g0_interpolation` are the active machine profile's values (Section 7.2). **Built (v4.48):** the Post command runs the checks, then saves the `.nc` file to a path the user chooses. The settings dialog is not built: its values are the machine profile's, which the Machine manager edits (7.2). Architect's call, the owner may ask for the dialog.

### 8.3 Binary streaming
* Tessellated meshes go to Vue as Float32Array vertex and normal buffers. Toolpath vertices use the same binary response format.
* Transfers use binary `tauri::ipc::Response`. Each transfer still copies into a JavaScript ArrayBuffer, so it is not zero-copy.

---

### 8.4 Operation dialog [S1; D-19, D-39]
* **Floating (D-43):** the card floats over the window and can be moved anywhere. It opens on request (for example, double-clicking an operation, or its Edit command) and closes on OK or Cancel. Implemented as `OperationPanel.vue`. Its position is saved (Section 8.5).
* **While the card is open (D-43):**
  * The viewport accepts orbit (tilt), pan, zoom, and View Cube input. A drag orbits and does not pick. A click on geometry picks for the Geometry tab. Picking is needed for D-8, so it is included; it is not in the owner's list. How picking works is set by D-63: a click on an edge picks its closed loop as the outline or an island, and a click on a circle toggles a drill point at its centre. From v4.71 (D-81), a contour or pocket floor is picked as a face, and a drill hole is picked as a hole face.
  * The browser tree is locked: no selection, reordering, or view change. The operation shown in the card cannot change.
  * Undo and Redo are disabled. Staged edits are based on the current state, so an undo would conflict with them.
  * Commands that would change the project are disabled. Others, such as preferences and the managers, stay available. Architect's call.
  * A lock notice names the operation being edited, so the reason for the lock is visible.
* Generated from the strategy's parameter declarations (Section 4.4). No form is written by hand for each strategy.
* One tab per parameter group (Tool & Speeds, Geometry, Heights, Passes, Linking, Cycle).
* **Preset (D-62):** the first choice on Tool & Speeds, as Fusion's Preset. "Default preset" is the built-in cutting data. Each material preset in the tool library follows. Choosing one sets the spindle speed and the feeds from its surface speed and chip load, through the links below. The choice applies to this operation only and overrides the user and project defaults for it (D-62). The chosen preset's id is stored on the operation (v4.50, 4.5).
* Every field opens with its built-in value (Section 4.4), after any machine profile limit and project default. There is no "default" or "edited" tag (D-61). A reset button appears on a field whose value differs from its built-in value; it resolves that field again from the layers.
* **Linked speed and feed (S1, D-61; the owner's dialog cues).** Spindle speed, surface speed, chip load per tooth, and Feed XY are linked. Surface speed and chip load are shown, not stored, and are worked out from the spindle speed, the feed, the cutter diameter, and its flutes. A change to the spindle speed or the surface speed keeps the chip load, so the feed follows. A change to the feed or the chip load keeps the spindle speed. Feed Z is not a separate link: when Feed XY is staged, Feed Z is set to one third of it (Section 4.4, v4.37). Each change is staged with the others and committed as one undo step.
* **Commit on OK (D-39):** edits in the operation card are staged. Nothing is written to the project until OK. OK checks every staged value against type, range, and allowed values. If any check fails, OK does nothing and the failing field is named. If all pass, the staged changes are committed as one Undo/Redo command (Section 8.7), and the card closes. Cancel discards the staged changes and closes the card.
* **Session-only card edits (v4.45, D-39, D-31):** the card's values are staged until OK and are written to the `.tpc` project only by OK. They are not defaults, and they do not survive a restart or a new project. A value becomes a default only when the user makes it one with the save button on a field, or with "Make this tab the default" on a tab. Both ask for confirmation first.
* **Make this change the default (v4.45, D-31):** each field has a 16 px save button to the right of its box. A click opens a confirmation bar inside the card, naming the field and its value; the bar is not a native dialog, because a native `window.confirm` did not hold the write back in the WebView (v4.46). The bar's button then writes the field's current value, staged or stored, to `userDefaults` for the operation's strategy. It is written at once; the staged value stays on the card until OK or Cancel. A field reset on the card removes its user default. There is no keyboard shortcut.
* **Make this tab the default (v4.45, D-31):** a button at the bottom left of each tab's content writes every field the tab shows, in one transaction. A confirmation bar inside the card names the values first, because one click changes several defaults. Only the bar's button writes; Cancel or Escape writes nothing. The Geometry tab has no button, since its picks are not parameters. A value the declaration refuses writes nothing.
* **Staged from v4.62:** Restore factory is staged on the card, as other edits are, and OK writes it. It is not a project edit and is not undoable (Section 8.7). The v4.62 revision note has the detail.
* **Set as default (S1, D-31):** superseded in v4.45 by the field and tab save buttons above. Both ask for confirmation first.
* **Restore factory default (S1, D-31; staged from v4.62):** resets a field, or a whole strategy, to the built-in value by removing it from `userDefaults`. From v4.62 the card stages the removal, and OK writes it after the operation's edit; Cancel drops it. The operation itself is not changed.
* The dialog reads project defaults as well (Section 4.4).

### 8.5 Menus, ribbon, and preferences [S1, v4.8]
* **Main window shell (D-33):**
  * **macOS:** the system menu bar carries App, File, Edit, Window, and Help only. The App menu holds the standard items that Tauri supplies (About, Hide, Hide Others, Show All, Quit) and Preferences. ToolpathCraft does not hand-build the standard items. Every other command (View, Tools, and so on) is on the tool ribbon (Section 3).
  * **Windows:** an in-window menu bar carries the same five menus, with Preferences and Exit under File. The ribbon is the same as on macOS. Mapping the App menu to Windows is an architect's call; the owner may override.
  * The tool ribbon is the same on both platforms (Section 3).
* **Ribbon (S1, D-60; replaces the tabs of D-40):** one row of labelled sections, divided by rules, with 48 px icons. The sections are Setup, 2D, 3D, Drill, Actions, and Manage. Setup: new setup (a folder in the browser that becomes the active setup, D-66), and Stock (S2). 2D: Contour, Pocket, Facing, and Engrave (Engrave is a later stage; Facing is built, D-94). 3D: 3D operations (not in S1), Adaptive (built, D-95), and Slot (trochoidal, built, D-96). The Drill section holds Drill, Bore (built, D-97), and Tap. Drill: Drill and Tap (Tap is not in S1). Actions: Edit, Delete, Simulate, and Post, which needs a selection for Edit, Delete, and Simulate. Manage: Tools, Machine, and Workholding (S2). A command that is not built or is outside S1 is greyed, and its tooltip gives the reason. Undo and Redo are in the title bar (Section 8.9). The viewport controls (fit, display settings, and standard views) are on the viewport bar and the View Cube (Section 8.9). Post output goes through the Post settings dialog (Section 8.2). The contents are the mockup's (History Entry 31); the owner may override.
* **Preferences (S1):** general preferences are edited in one dialog. Stored in `settings.json` in the user folder (D-22). The list of preferences is set in the UI design task.
* **Window minimum (v4.54):** the main window's minimum size is 1270 × 900 logical pixels. The window cannot be resized below it, and a saved size below it is raised when the window opens. A screen smaller than 1270 × 900 cannot show the whole window. The owner set the size on 2026-12-16.
* **Window and dialog geometry (S1):** the main window, each dialog, each docked panel, and the floating operation card persist their size and position between sessions, and the browser tree's view choice (D-38) persists, in `ui-state.json` in the user folder (D-22). They are not in the project. The four-layer defaults (Section 4.4) do not apply to UI state. A window position is restored only when its top-left corner is on a connected monitor (Section 9.1).

### 8.6 Library managers [S1; workholding S2] (D-30)
* The tool library (Section 4.3), machine profiles (Section 7.2), and the workholding library (Section 5.5, S2) each have a manager. All three share one layout: a list on the left, an editor on the right, and Duplicate and Delete actions. Each manager ends with the footer buttons Cancel, Accept, and OK (v4.43). Each manager opens as a dialog, from the Manage section of the ribbon or from the browser tree (Section 8.2).
* A save is atomic (Section 9.1). A failed check names the field and the allowed range.
* Managers edit user-folder data only. A project is unaffected until its snapshot is refreshed (Section 4.5).

#### 8.6.1 Tool library manager (S1, D-41)
Opens as a dialog (Section 8.6). Layout: a list on the left, the editor on the right. The draft is `Scrapbook/ui-tool-library-v1.svg` (local, not in the repository).

* **List (left):** the one user library, with no vendor, hub, or local sources. Columns for T number, name, type, and diameter, sorted by T number. A filter box above the list matches name and type. Buttons below the list: New, Duplicate, Delete.
* **Editor (right):** a tabbed panel docked to the right of the list. A header above the tabs always shows the selected tool's name, T number, and type, with the entry-units switch. The tabs:
  * **Cutter:** diameter, corner radius (flat endmill only), flute length, overall length, and shank diameter. All lengths are in mm.
  * **Holder:** gauge length, and a table of holder segments (height, lower diameter, upper diameter) with add and remove row actions.
  * **Speeds (TBD by owner):** spindle speed and feed entries for the tool. The fields are not yet defined.
  * **Further tabs (TBD by owner):** the owner has not yet decided them. The panel is built so a tab can be added without changing the list or the header.
* **New tool (8.6.1):** starts with one Default preset (v4.41). Accept writes the tool and keeps the dialog open for the next one (v4.43).
* **Material presets (bottom of the editor, D-62; owner direction 2026-12-16):** the presets of the selected tool, as a table below the tabs: name, material, surface speed (m/min), and chip load (mm per tooth). Add, Duplicate, and Delete act on that table. A preset belongs to its tool and is saved with it. Preset ids are unique across the library.
  * **Entry units:** a mm/in switch sets the unit for typed values. Inch entries are converted to mm on entry (Section 4.3). Stored and displayed values are always mm.
* **Fields by tab:** a tab's fields are stored in its tool's library entry (Section 4.3). A field is stored only once its tab is defined. Unknown keys are kept (Section 4.4).
* **Usage (below the tabs):** "Used in this project" lists the operations of the open project that use the tool. The library does not know other projects. Each project keeps its own snapshot (Section 4.5), so editing a tool here does not change any project until that project refreshes its snapshot.
* **Checks on Save:** a duplicate T number is refused, and the dialog names both tools. A diameter, flute length, or overall length of zero or less is refused. A flute length longer than the overall length is refused. Holder segment heights must be above zero and ascend. Each failed check names the field and its allowed range (Section 8.6).
* **Selection and unsaved edits:** if the selected tool has unsaved edits and the user selects another tool or closes the dialog, the dialog asks: Accept, Discard, or Cancel. Architect's call.
* **Duplicate:** copies the selected tool, gives the copy the next free T number, and names it "<name> (copy)". Architect's call.
* **Delete:** asks for confirmation, naming the tool and the open project's operations that use it. Those operations keep their snapshot (Section 4.5), so the project does not change.
* **Not project edits:** changes here are not project edits and are not in Undo/Redo (Section 8.7). Save is atomic (Section 9.1).
* **Dialog:** geometry is persisted (Section 8.5).

#### 8.6.2 Machine Profile Manager (S1, D-42)
Opens as a dialog from the Library ribbon tab (Section 8.5) or the Post settings dialog (Section 8.2). Same look and feel as the TLM (Section 8.6.1): a list on the left, and a tabbed panel on the right. The header always shows the profile name, its id, and its dialect. The draft is `Scrapbook/ui-machine-profile-v1.svg` (local, not in the repository).

* **List (left):** profile name and id, sorted by name. A filter box above the list. Buttons below: New, Duplicate, Delete. Profile ids are checked before they are stored (Section 9.1).
* **Tabs (right, proposal for the owner to confirm):**
  * **Controller:** dialect (from the installed dialect scripts; S1 is `centroid.rhai`), native units (`mm` or `in`, Section 7.3), `g0_interpolation` (`per_axis` or `linear`), retract style, and arc format (`IJK` default or `R`, D-45).
  * **Travel:** travel per axis (min and max), `z_max_mm`, `clearance_z`, and `home_mm`. These are the machine geometry used by the travel and transition checks.
  * **Spindle:** spindle nose geometry (`spindle_nose`) and `rapid_feed`. Nose geometry is used from S2 (Section 5.5).
  * **Rotary:** A-axis enabled, sign, travel in degrees, and `rotary_center_mm`. Greyed out in S1, used from S3.
  * **Margins:** `retract_margin_mm`, `flute_margin_mm`, `angle_tolerance_deg`, and `grid_mm` (used from S2).
  * **Strategies:** the strategy ids allowed on this machine (`allowed_strategies`, Section 7.2). In S1 the choices are `contour`, `pocket.contour_parallel`, and `drill.cycle`.
* **Checks on Save:** `z_max_mm` must be at least `clearance_z`. Each travel range must have min below max. A-axis sign must be +1 or -1. Margins and `grid_mm` must be above zero, and `retract_margin_mm` may be zero. An unknown dialect or strategy id is refused, and the dialog names it. Each failed check names the field and its allowed range (Section 8.6).
* **Projects:** a project keeps a copy of the profile it uses (Section 4.5). Saving a profile here does not change any project until that project refreshes its copy. The Used-in-this-project line lists the open project only.
* **Not project edits:** profile changes are not project edits and are not in Undo/Redo (Section 8.7). Save is atomic (Section 9.1).

### 8.7 Undo and Redo [S1; D-35]
* **Scope:** every edit to the project is a command. Commands include setting a parameter (for example, stepover), changing a tool, adding, deleting, reordering, or inserting an operation, editing an operation's geometry, renaming, changing a setup, and applying a model update (Section 4.6). Undo reverses the most recent command, whichever object it touched. Undoing an edit to Operation 1 that was made after Operation 5 was added works the same way.
* **Reversal:** each command stores what it needs to reverse itself. The stack lives in `tpc-core` (Command pattern). Undo then redo gives the same project bytes.
* **Redo:** a new command after an undo clears the redo stack.
* **Not commands:** selecting, scrolling, and changing preferences or user defaults. They are not undoable and do not clear the redo stack.
* **Session only:** the stack is held in memory and is not written to `.tpc`. It survives a save. It is cleared when the project is closed.
* **Access:** Edit menu items Undo and Redo, with the platform shortcuts (Section 8.5). The menu item names the command, for example "Undo Set Stepover". There is no timeline strip for it.

### 8.8 Design History [removed; D-47]
Design History, rollback markers, dirty-entry state, and a bottom history strip are not part of ToolpathCraft. The operations list is the ordered program. Undo/Redo is the session-only mechanism for reversing project edits (Section 8.7).

### 8.9 Window layout and viewport [S1; D-40]
The layout is the draft in `Scrapbook/ui-main-window-v1.svg` (local, not in the repository). Its regions, top to bottom and left to right:
* **Menu bar:** the macOS system menu bar, or the in-window menu bar on Windows (Section 8.5).
* **Document tab bar:** the document tab (file name) and the model status. The status reads "Model current". After a model update it names the number of invalid operations (Section 4.6).
* **Ribbon:** one row of labelled sections (Section 8.5, D-60).
* **Left:** the browser tree (Section 8.2).
* **Centre:** the viewport, with the playback bar along its bottom edge (Section 8.2).
* **Viewport top-right:** the View Cube (Section 8.9). The operation card floats over the window (Section 8.4).

**Viewport (S1):** a Three.js canvas. It shows the stock box outline for each setup, the selected operation's toolpath (D-36), any other toolpaths turned on with the visibility toggles, and an axis indicator. An overlay names the selected operation. From S2, the stock is shown with the material removed during a run (D-36).

**View Cube (S1):** in the viewport's top-right corner. Clicking the cube or one of its faces sets a standard view. Proposal: the owner may change the position and views. It is not in the card.

---

<a id="9-platform--input"></a>
## 9. Platform & Input

### 9.1 Platform
* **Targets:** macOS and Windows. The order is set by OD-7.
* **Project files:** a project is one `.tpc` container with the STEP model inside (Section 4.5, D-25). Nothing is referenced by path from inside it.
* **User data (D-22, amended 2026-12-16):** the tool library, machine profiles, and `userDefaults` live in the library database, `library.db`, in the OS user folder named in Section 4.3. UI settings stay in JSON files in that folder. The workholding library (S2) goes in the same database. A `.tpc` container holds only project data.
* **Library database schema** (`tpc-core::userdir`, SQLite, bundled through `rusqlite`): the schema version is `PRAGMA user_version`. A newer version is refused. Tables:
  * `tools`: one row per tool, typed columns for the fields in 4.3, and an `extra` JSON column for unknown keys. `number` is unique.
  * `holder_segments`: the holder segments of a tool, in order.
  * `presets`: one row per preset, on its tool. `id` is unique across the library (4.3, D-62).
  * `profiles`: one row per profile. `id` is the key, `name` is shown in the list, and the profile is stored as JSON with its unknown keys (7.2).
  * `user_defaults`: strategy id, key, and value as JSON (D-31).
* **Writes:** a save of the tool library, or of a profile, or a change to `userDefaults`, runs in one transaction. The checks in 4.3 and 7.2 run first, so a failed check writes nothing. Foreign keys are on. Rust opens the database. The frontend reaches it only through commands.
* **No JSON import (v4.44):** if `library.db` does not exist, it is created empty, with the default profile. The old JSON files are not read, imported, moved or deleted, and no old-format preset list is imported.
* **User folder layout** (`tpc-core::userdir`): `library.db`, `settings.json`, `ui-state.json`. The workholding library (S2, D-30) goes in the database once S2 starts. The old JSON files are not part of the layout (v4.44). `TPC_USER_DIR` overrides the folder. Missing defaults are seeded (the CNC12 profile and an empty library). Existing data is never overwritten. The `presets/` folder of v3.10 is replaced by the `user_defaults` table.
* **Startup:** a bad settings file, or a library that fails its checks, stops the app with a message. A bad UI state file is logged and ignored. A window position is restored only when its top-left corner is on a connected monitor.
* **Build:** the chosen OCCT binding (`cadrum`, D-51) must build on both targets before M1 closes.

### 9.2 `PartSource` trait (`tpc-bridge`)
* **`StepFile` (S1, the only source).** Reads a STEP file on import and on model update (Section 4.6). The STEP file is copied into the container, so the project does not depend on the original file's location after import.
* There is no CAD-application bridge, live sync, or staleness check (D-24). The SolidCraft bridge, its `bridge-version.toml`, and the SolidCraft pin (OD-8) are withdrawn.

### 9.3 Launch
* The Fusion push handoff (`--import`, single-instance forwarding, `push.complete`) is removed.
* S1 opens `.step` and `.tpc` files through the file dialog, drag-and-drop, or the OS file association. `tauri-plugin-single-instance` is not required for the MVP.

### 9.4 MCP server (v4.0, D-28: part of the app, scheduled after M1)
* **Scope (v4.0):** the owner wants an MCP connection for automating setups. The MCP server runs inside the app, local only, and is scheduled after M1 exits (Section 12). Its operations are listed when it is scheduled (OD-17 decided as in-app; the operation list is still open).
* **Setup automation:** an AI assistant can open a `.step` file, create setups and operations, and run the model-update checks (Section 4.6). It can generate and post a program.
* **Auto setup of operations:** propose operations (strategy, tool, depths, feeds) from the geometry, using the defaults layers in Section 4.4. Proposals only. The user accepts them into the project. Architect's decision, 2026-12-12; the owner may override.
* **Optimise operations:** adjust parameters within their declared ranges (Section 4.4) toward a stated goal, such as cycle time or tool load. Changes are shown as edits and are not applied silently. Cycle-time goals need the cycle-time estimate, which is in M2 (Section 12).
* **Posting from MCP:** a post from the MCP server writes the same `.nc` or `.gcode` file as the UI, with the same rules (Section 7).
* **Built (M1.5, v4.81, D-86):** the server is `tpc-app --mcp` (`src-tauri/src/mcp.rs`), a JSON-RPC 2.0 server on stdio. Its tools are `state`, `open_project`, `import_step`, `save_project_as`, `add_setup`, `add_operation`, `set_geometry`, `set_parameter`, `preview_model_update` and `post`. Auto setup and Optimise are not built. The tool and preset tools are `list_tools`, `machine_limits` and `set_operation_tool` (v4.84). A tool writes only an absolute path with no `..` and no symlink, with the extension for its file (`.nc`, `.gcode` or `.tap` for a program, `.tpc` for a project), and an existing file is replaced only when the call sets `overwrite` (v4.83). The reads are not limited. A new operation takes the default tool until `set_operation_tool` is called.

---

<a id="10-out-of-scope"></a>
## 10. Out of Scope

* Automatic feature recognition (S1). Explicit geometry selection is used instead (OD-6).
* Undercutting tools and their material removal (T-slot and dovetail cutters, Section 5.5). Cycle verification beyond the S2 stock display.
* Multi-axis beyond 3+1. Rotation about any axis other than machine X.
* Lathe turning and threading (OD-10).
* 3D toolpath strategies beyond those listed in Section 2.
* Probing, and direct communication with the machine controller.
* Importing other CAM tool libraries.
* Tool holder vendor catalogues.

---

<a id="11-testing--acceptance"></a>
## 11. Testing & Acceptance

### 11.1 Fixtures
* **F1 — 3-axis (S1):** one contour, one pocket with an island, one drill group (G81 and G83), two tools (one tool change), single setup.
* **F2 — 3+1 (S3):** two setups, one at A0 and one at A90, two tools across them.
* **F3 — Rejections:** a 3D operation; an unsupported cycle; an unknown `toolId`; a duplicate tool `number`; a setup rotated about Y; an arc with mismatched radius; a zero-sweep arc (start equal to end, not a full circle); retract below stock top; `z_transition` above `z_max_mm`; a non-orthonormal WCS; a commanded angle outside travel; an unknown strategy id; an out-of-range parameter; a `schemaVersion` above the supported one.
* **F4 — Model update (S1, v4.0):** F1's container with a changed STEP. Four cases, each checked against Section 4.6:
  * (a) the same STEP re-imported: all operations valid;
  * (b) one pocket wall moved 2 mm inward, so the pocket shrinks to X 13 (v4.23): that operation invalid, the others valid;
  * (c) the body moved in the model frame: all operations invalid, with the frame shift reported;
  * (d) the model made shallower, with its bottom raised to Z −6 (v4.23): the operations whose depth lies below the new bottom are invalid. In F1 these are OP03 and OP04 (hole bottom Z −8). OP01 and OP02 stay valid.
* **F5 — AP214 (S1, v4.0):** a STEP file exported from Fusion as AP214. It reads with the expected volume and bounds, and F1's pocket loops match its edges. The fixture is the owner's Fusion export of F1: `tpc/testdata/F_testblock-AP214.step` (AP214) and `F_testblock-AP242.step` (AP242) (v4.25). Both read with the F1 volume and bounds, and every F1 operation passes the model-update checks against them.
* **F6 — Design History (removed; D-47):** no fixture or acceptance test. The operations list remains program order; Undo/Redo covers project edits (D-35).
* **F7 — Material-removal display (S2, D-36):** F1's sequence run. The stock volume removed after each operation matches the expected volume for that operation to the grid resolution. Playback of one operation removes material only within its tool sweeps.

### 11.2 Golden test (F1)
* **Reference:** a hand-written `.nc` for F1 at `tpc/testdata/f1/F1-golden.nc`, with the fixture definition in `F1.md`. Checked against the Centroid CNC12 mill manual. Arc radii and sweeps were checked mechanically (12 arcs, no failures).
* **Review status: owner-reviewed (non-expert).** The owner is a hobbyist, not a CNC expert. This is not expert validation. Before the golden becomes the acceptance gate, a second review by someone experienced with the Centroid CNC12 is needed.
* **Regenerated (2026-12-11):** the golden is hand-written from `F1.md` and the rules in 7.1. It has the crescent loops (D-21), no M9 before M6 (D-17), and one rapid per move, expanded per axis (D-18). It is not copied from planner output. The live comparison passes (`f1_matches_golden`, 2026-12-11). Two planner defects found by the comparison are fixed:
  * the planner emitted a retract move (`G0 Z5`) before each clearance move, so every XY rapid had a redundant up-and-down pair. With `per_axis`, the emitter now does the lift. With `linear`, the planner still lifts to retract first, so a diagonal G0 never runs low over the part;
  * the planner emitted `M9` before `T2 M6`. D-17 rules this out. M6 stops coolant, and coolant is re-issued after it.
* **Comparison (D-75):** parse the reference and the output into motion segments (position, feed, modal G-code state). Reduce each to its cut shape: every G1 / G2 / G3 move that changes XY is a directed piece at its Z level with its feed; each arc is broken at fixed 15° angles measured from the X axis; consecutive collinear lines that run the same way, at the same Z and feed, are joined. Drill cycles (G81 / G83) are compared by their parameters. Two shapes match when every piece of one matches a piece of the other within 0.001 mm, and the cycles match.
* **Allowed differences:** header and footer text; G80 placement after cycles; tool-change block placement and tool numbers; arc format (I/J/K versus R, if the reference uses one and the output uses the other); rapids and plunges; the start point of a loop and the order of pieces (the start is a tie-breaker only, D-71); how an arc or a straight edge is split into commands.
* **Posted-file check:** `f1_compare_posted_file` (ignored) runs the same rule on any file, set with `F1_COMPARE_FILE`. It is how a UI-built F1 is checked against the golden.

### 11.3 Unit tests
* **Arcs:** start, end, and center radius within and outside 0.001 mm; a full circle is one command with I/J/K and start equal to end; a sweep over 180° is one command with no split; a non-circle arc with start equal to end is rejected; I/J/K sign and relative conversion. With `arc_format` `R`: a sweep under 180° gets a positive R, a sweep over 180° a negative R, and a full circle or a 180° arc is split in two (D-45).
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
* **User folder:** seeding creates defaults and does not overwrite a user's edits. Profile ids are checked before they are stored. Unknown keys in settings and UI state survive a save. A newer `schemaVersion` is refused.
* **Snapshots:** a project loads from its own copies alone. Refresh copies only the tools the operations use, in first-use order. A missing library tool is an error.
* **Parameters:** type, range, and allowed-value checks. A missing parameter with no default is rejected.
* **Defaults layers:** built-in, then user defaults, then project, then operation. Reset re-resolves a field. A later change to user defaults does not alter a saved operation.
* **User defaults (D-31):** set a field, set a strategy, restore a field, restore a strategy. Restore removes the user value and the built-in value is used again. A saved operation is unchanged by any of these.
* **Round trip:** unknown keys at project, setup, operation, strategy, parameter, tool, and `userDefaults` level survive load and save unchanged.
* **Versions:** a higher `schemaVersion` is rejected. A lower one is migrated on load.
* **Visibility:** `peck` is hidden for `G81` and is not validated for it.
* **Container (D-25):** save then load gives the same `project.json` and STEP bytes. A failed save leaves the previous file intact. A container missing `project.json` or `model/part.step` is rejected.
* **Model update (D-26):** each check in Section 4.6 has a pass and a fail case. The 0.01 mm tolerance is tested at 0.009 mm and 0.011 mm. A drill point is checked against a circular edge centre in X and Y only.
* **Complete output (D-27):** every operation's G0 rapids and `T<n> M6` changes appear in the emitted program. None is removed by the post.
* **Full circles (D-29, D-45):** under `IJK`, a full circle emits one G2 or G3 with I/J/K and no split. Under `R`, it emits two arcs. A 270° arc emits one command. A non-circle arc with start equal to end is rejected.
* **Undo and redo (D-35):** undo reverses the last command on any object, including an edit to Operation 1 made after Operation 5 was added. Undo then redo gives the same project bytes. A new command after an undo clears the redo stack. Undoing a model update restores the previous model.
* **Toolpath display on selection (D-36, S1):** selecting an operation shows its toolpath.
* **Browser tree (D-37, S1):** the Sequence view matches program order after an insert, delete, or reorder. Each Tool Library row opens the manager.
* **Two views (D-38, S1):** the By tool view groups every operation under its tool, and each group keeps program order. Reordering in By tool is refused. Switching views does not change the program. The view choice survives a restart.
* **Material-removal display (D-36, S2):** the display and the collision check read the same heightfield. The removed volume per operation matches F7.
* **Managers (D-30):** a tool with a duplicate `number` is refused on save. A profile id is checked before it is stored. A workholding entry with a zero extent is rejected (S2).
* **User defaults (D-31):** set and restore apply to one field and to a whole strategy. A saved operation keeps its values after either.
* **Window and dialog persistence:** a saved size and position is restored. A position off every connected monitor is not restored.

### 11.4 Machine dry run (S3)
Every 3+1 program is dry-run on the machine (air cut, spindle off, or stock removed) before any cutting. The dry run verifies retract heights, A-index direction, and clearance of the spindle head, table, and chuck. The last of these is not covered by the stock-based transition rule (Section 5.3).

### 11.5 OD-19 kernel evaluation: monstertruck (D-50, D-51)
**Status: closed. Not adopted (D-51); kept as a record.** Purpose: decide whether `monstertruck` 0.4.3 can replace the OCCT binding (`cadrum` 0.9.3). It runs in a scratch crate outside the repo (`monstertruck-io`, `-meshing`, `-topology`, `-modeling`, `-assembly`, all `=0.4.3`). Reference values come from OCCT through FreeCAD, which is independent of monstertruck. SolidCore and truck are no longer candidates; their earlier results stay in D-48.

**Input files**
* **I1 — Fusion AP214:** `tpc/testdata/z_axis_stepper_mount_ap214.step` (Autodesk Translation Framework, ST-Developer). Reference: FreeCAD/OCCT, 1 solid, 37 faces, 271517.752121 mm³, bounds `-100/0/-60` to `100/12/60`, 46 circle edges.
* **I2 — feature part:** built in FreeCAD and exported as AP214: 100 × 60 × 20 block, a pocket with a round island, a through hole, a blind hole, and four filleted corners. Reference: 95860.451169 mm³, 14 circle edges. Variants for F4 (Section 11.1): `i2_b_wall_moved`, `i2_c_body_moved`, `i2_d_shallower`. Not independent of OCCT as a writer.
* **I3 — inch file:** a 2 × 1 × 0.5 in block with a 0.25 in hole, declared with `CONVERSION_BASED_UNIT('INCH')`. FreeCAD would not write inches, so the file is the FreeCAD mm export with coordinates scaled by 1/25.4 and the unit rewritten. FreeCAD/OCCT reads it as 50.8 × 25.4 × 12.7 mm, 15984.8649 mm³.
* **AP242:** `tpc/testdata/z_axis_motor_ap242.step` (Fusion export, copied from the local `Scrapbook/Z-Axis Motor_AP242.step`), 65 faces, 137780.942798 mm³ (OCCT). Cone and cylinder faces.
* **M0 control:** `tpc/testdata/m0_block_ap214.step`, 48101.16 mm³ exact.

**Checks, with results (monstertruck 0.4.3)**

| # | Check | Result |
|---|---|---|
| 1 | Read, body count, closed solid | **Pass** on all five files: 1 solid, 1 shell each. `ShellLoadReport` listed = kept for every face, wire, edge-use, edge and vertex. I1 is the file truck's ruststep rejected. |
| 2 | Volume and bounds | **Pass.** Mesh volume at the finest tolerance run (0.002 to 0.007 mm): I1 271532.60 (+0.0055%), I2 95859.83 (−0.0006%), AP242 137787.51 (+0.0048%), M0 48101.18 (+0.00004%). The mesh error falls as the tolerance tightens (I1: 0.12% at 0.23 mm, 0.019% at 0.023 mm). Bounds are exact: I1 `-100/0/-60` to `100/12/60` (OCCT gave ±1e-7 fuzz). Mesh volume is not an exact volume; monstertruck's exact-volume API was not tested. |
| 3 | Every face meshes | **Pass.** `robust_triangulation` returned a mesh for every face: 9/9, 37/37, 20/20, 65/65. Time: 5 ms (I1), 84 ms (AP242 at 0.004 mm tolerance). |
| 4 | Circles: centre and radius | **Pass.** Fitted from sampled edge curves, since monstertruck stores a circle as `Curve3D::Conic`. Against OCCT: I1 46 of 46, I2 14 of 14, AP242 67 of 67, none missing, none extra. Worst centre error 4.2e-4 mm and worst radius error 1e-4 mm, both within the 4-decimal rounding of the reference dump. Full circles with one vertex are found. |
| 5 | Edges and loops (Section 4.6 check 2) | **Pass.** Built from the library's `SearchNearestParameter`, clamped to the edge range. A point 0.009 mm off an edge is accepted and one 0.011 mm off is rejected, on a line edge and on a circle edge. |
| 6 | Model update, F4 (a) to (d) | **Pass.** (a) all checks pass. (c) frame shift 3.000 mm reported, outline, island and drill points all fail. (d) frame shift 6.000 mm, outline and island fail, top-below-`depthTop` flag raised. (b) the island fails; the outline corners still pass, because they land on the longer wall edge. That is the "not checked" limit of Section 4.6, not a kernel fault. |
| 7 | Units | **Fail.** The reader has no unit handling. The inch file reads as 2 × 1 × 0.5 with mesh volume 0.9755, not 50.8 × 25.4 × 12.7 mm and 15984.86 mm³. OCCT reads it correctly. `tpc-geom` has to read `LENGTH_UNIT` / `CONVERSION_BASED_UNIT` itself and scale, or reject non-mm files. Not yet built. |

**Cost measurements (scratch crate, macOS arm64, one machine)**

| Item | monstertruck | Current `cadrum`/OCCT |
|---|---|---|
| Clean release build | 35 s | not re-measured here |
| `target` size, release / debug | 314 MB / 538 MB | `tpc/target` 1.3 GB (whole workspace, includes the prebuilt `occt-8_0_2_rev0-aarch64_apple_darwin` download) |
| Debug build / one-line rebuild | 18 s / 0.45 s | not measured |
| Crates in the tree | 115 | not counted |
| C or C++ compiled | None on macOS arm64 (`cc` is not in the tree for this target) | Prebuilt OCCT binary downloaded by `cadrum` |
| Windows, Linux | `cargo check` passes for `x86_64-pc-windows-msvc` and `x86_64-unknown-linux-gnu`. Link and run **not tested** | Windows not verified (D-76, after M1) |

**Licence audit against `CLAUDE.md` Build Sources**
* Every crate is from crates.io. No Git, path, or prebuilt-binary dependencies. All `monstertruck-*` crates are Apache-2.0.
* All 115 crates carry an allowed licence, or an allowed option of a dual licence. **Exceptions to rule on:** `xxhash-rust` 0.8.21 (pulled by `monstertruck-core`) is **BSL-1.0**, which is not on the allowed list. `aho-corasick` and `memchr` are `Unlicense OR MIT`, so MIT applies. `r-efi` is `MIT OR Apache-2.0 OR LGPL-2.1-or-later`, so MIT or Apache applies.
* The `cadrum` prebuilt OCCT download is itself outside the "pulled from source" rule (D-44). Replacing it is the reason this test exists.

**Risks that stay open**
* **Maintenance:** monstertruck is a fork of truck by a small group, version 0.4.x, with `edition = "2024"`. API churn and bus-factor are not measured here. Pin `=0.4.3`.
* **Coverage:** the test files use planes, cylinders, and cones. Tori, spheres, B-spline faces, and large assemblies were not tested; a Fusion file with freeform surfaces is the next check. Multi-solid and assembly files were not tested.
* **Writing STEP:** `m0_test_part()` and the round-trip tests in `tpc-geom` use `cadrum` to build and write solids. monstertruck can write STEP (`step::save`) and build solids (`monstertruck-modeling`), but those tests are not ported.
* **Display meshes:** `tessellate_display` and `pack_mesh_for_ipc` use OCCT meshes. monstertruck gives per-face `PolygonMesh`; vertex normals and the packing code need a port.
* **Failure mode:** a malformed number (`1e-16` instead of `1.E-16`) fails the whole file at `DATA;` with no line detail. The same message appeared for the Fusion file under truck. Fixture files written by hand must use STEP real syntax.

**Outcome:** the owner kept `cadrum`/OCCT (D-51). The open items above (units, freeform surfaces, Windows link and run) apply only if monstertruck is reconsidered.

---

<a id="12-implementation-milestones"></a>
## 12. Implementation Milestones

**M0 — Feasibility spike**
* **Done:** OCCT binding pinned (`cadrum` 0.9.3). Builds on macOS. Loads and tessellates a STEP file. 8 geometry tests pass, including exact volume and a SolidCraft AP242 fixture.
* **Done:** SolidCraft `file.export_step` with `face_names` exports and reads back. The cylinder face names `F2:side` and `F3:side` are unchanged after H 20 → 24 mm, and the geometry follows. Planar face names were not checked.
* **Done (owner confirmed):** the Tauri v2 + Vue scaffold builds and `tauri dev` launches. It sends one mesh over binary IPC and draws it, and the on-screen PASS panel is confirmed.
* **Done (owner reviewed):** the hand-written golden `.nc` for F1 (`tpc/testdata/f1/`).
* OD-2, OD-8, and OD-9 are resolved (Section 14).

**M1 — Stage 1**
* Tool library, project file, contour, pocket (offsets), drill, G-code emitter with the Rhai post engine and the Centroid dialect script, viewport with toolpaths.
* **v4.0 additions:** the `.tpc` container (Section 4.5, D-25), STEP import of AP214 and AP242 (Section 5.1), and `Update model…` with invalidation (Section 4.6, D-26). They are part of M1, not a new milestone. They are not yet built: the code still reads `project.tpc.json` (`tpc-core/src/project.rs`), keeps the reserved `face_name` field that v4.0 removes, and has no model-update command.
* Operation dialogs generated from parameter declarations (Section 8.4), with built-in defaults and per-operation edits. User defaults and project defaults are read and written (Section 4.4, D-19, D-31).
* **v4.1 additions (not yet built):** the arc change (Section 4.2), the tool library manager (4.3), the machine manager (7.2), `userDefaults` set and restore (8.4), the preferences UI, window and dialog persistence, the menu bar and ribbon shell, undo and redo (8.7), toolpath display on selection (8.2, D-36), and the left browser tree (8.2, D-37).
* **Status (v3.10, M1 rework to 4.4):** not committed. Done: the user folder, profile and tool-library snapshots, settings and UI state (D-22). Done: strategy declarations and four-layer defaults (`strategy.rs`), load-time fill and validation, unknown keys kept at every level, the typed view the planner reads, and `new_operation`. F1 is split into one G81 and one G83 operation (OP03, OP04). No migrations exist yet: a lower `schemaVersion` is refused, not migrated. Presets are read by `load_preset` but the app does not call it yet. Not done: the operation dialog (8.4), and writing presets (S2). The golden is regenerated (11.2). The golden test passes after the two planner defects in 11.2 were fixed. Startup errors show only in the terminal, not in a dialog.
* **Code check (v4.14, 2026-12-13, by grep, not by running tests):** `tpc/crates/` holds `tpc-core`, `tpc-geom`, and `tpc-post` only. `tpc-bridge` and `tpc-sim` do not exist yet, which matches the staging. The code still reads `project.tpc.json`, still has `face_name` (`project.rs`, `plan.rs`), and has no `arc_format` setting (D-45). The v4.2 to v4.14 UI items (Sections 8.2 to 8.9) are not built. `src/` holds only `App.vue` and the mesh and toolpath codecs.
* Exit: F1 golden test passes (Section 11.2). F4 model-update fixtures pass (Section 11.1). F5 AP214 fixture reads (Section 11.1). The UI exit is the M1b exit below.
* The Windows build check is not part of M1 or the M1b exit (D-76, OD-7). It is done after M1.
* **M1 staging (v4.22, D-52).** M1 runs in two stages. The UI mockup is ported in M1b, not before.
  * **M1a — engine.** Everything in the M1 list above except the real UI: the `.tpc` container, STEP import, `Update model…` checks, strategy declarations and defaults, the contour, pocket and drill planners, the Rhai post engine with the Centroid dialect, and the undo/redo command stack in `tpc-core` (D-35). The Tauri commands for these exist and are callable from the frontend. **Gate to start M1b:** the F1 golden test passes (Section 11.2), the F4 and F5 fixtures pass (Section 11.1), and the command stack passes its unit tests. Reason: porting the mockup onto invented toolpaths and a JS-only state would be thrown away. With the gate passed, the port binds to real data.
  * **M1b — UI port (the "meld").** The mockup is a design reference and is frozen at the gate: no new mockup features, and design changes go to the spec. Port rules:
    * Each mockup component is converted to TypeScript in `tpc/src/`. Mock state (`state.js`, `paths.js`, `localStorage`) is not ported. The frontend becomes a thin view over `tpc-core` through Tauri commands, and the same command layer is the one the MCP server will use (D-28, Section 9.4).
    * The mockup's JavaScript undo stack is replaced by the `tpc-core` command stack. Operation cards are generated from the parameter declarations (Section 8.4), not from the mockup's field table.
    * Order: (1) shell, layout, ribbon, icons and CSS; (2) viewport, View Cube and viewport bar on the real mesh IPC; (3) browser tree and `BrowserItem` on real operations; (4) operation card; (5) playback bar on the real toolpath IPC (`toolpathCodec.ts`); (6) tool library and machine profile managers; (7) undo/redo and Update model report.
    * The icons, CSS, `ViewCube.vue`, `ViewportBar.vue` and `BrowserItem.vue` are expected to carry over with little change. Playback timing in `playback.js` is reused with real block feeds.
    * After the M1b exit, the local `Scrapbook/ui-mockup/` (not in the repository) is archived or removed. The owner confirms which. **Owner, 2026-12-19: the Scrapbook folder has been moved out of the project folder; nothing is left in the project.**
  * **M1b exited (owner, 2026-12-19, v4.80).** The exit conditions below are met on the record: F1 with the golden feeds passes D-75 (v4.78), Undo/Redo and Update model work in the UI, and the stepper mount question is closed by D-85 (v4.79).
  * **M1b exit:** the UI drives F1 end to end: open a STEP, add contour, pocket and drill operations, edit them through cards, see the toolpaths, post, and the output matches the golden `.nc`. Undo/Redo and the Update model report work in the UI. The Windows build check is not part of this exit (D-76).

**M1.5 — MCP server (v4.0, Section 9.4)**
* Local MCP server in the app: open a STEP, create setups and operations, run model-update checks, generate and post a program.
* Scheduled after M1 exit and before M2. This ordering is my call (D-28). The owner may move it.
* Exit: an MCP client opens a STEP, adds a pocket, posts a program, and the output matches the same project opened in the UI.
* **Status (v4.81, 2026-12-19): started.** The server and its ten tools are built and tested (`cargo test --workspace`, clippy clean). The exit test is met on the test path: the MCP-built program equals the program posted by the UI path for the saved project. The transport is D-86, pending owner confirmation.

**M2 — Stage 2**
* Stock heightfield, collision and holder checks, cycle-time estimate, full ingest validation, material-removal display in the simulation run (D-36).
* Exit: F1 passes. Collision fixture passes.

**M3 — Stage 3**
* 3+1: mode detection, WCS and travel checks, transition retract, A-index emission, dry-run procedure.
* Exit: F2 passes, and the 3+1 cases of F3 pass, as unit and fixture tests. F2 passes the machine dry run.

**M4 — Stage 4**
* 4th-axis cylindrical wrapping (milling).
* Exit: per-feature fixtures.
* Lathe is not in M4 (OD-10).

---

<a id="13-open-decisions"></a>
## 13. Open Decisions

### 13.1 Open

| ID | Question | Status and default |
|---|---|---|
| **OD-10** | Lathe turning and threading scope | Open. Default: deferred. Milling is the current focus. Lathe rules, Centroid lathe codes (G95/G96/G97), and G76 are unverified against lathe documentation. |
| **G18 arc sense** | Direction of G2/G3 in the ZX plane | Open. The Centroid manual notes that G2 in G18 runs counter-clockwise in XZ. Test before any non-XY arc is emitted (Section 14.3). |
| **OD-16** | Workholding library scope: which fixture types it holds, and which fields it records for each | Open. To be decided at the start of S2 (Section 5.5, D-30). Location is fixed by D-22. |
| **OD-17** | MCP server shape: separate server or part of the app, and which operations it exposes | Part of the app (D-28). The operation list is open and is decided when M1.5 starts (Section 9.4). |
| **OD-21** | How a project chooses its machine (Setup, S2), and whether a change to a library machine profile reaches open projects | Closed (v4.52, D-65). Choosing a machine (Setup > Machine) copies its library profile into the project. A change to the library profile reaches the project when the machine is chosen again. |
| **OD-20** | Stock structure for S3: how removed material carries between setups with different orientations | Open. To be decided at the start of S3 (Section 5.5). S1 and S2 use one top-down heightfield per setup. |
| **OD-11** | Tool-setup sync with controller tool tables | Parked. Not scheduled. Evaluate after the S1 golden test. Samples in `Scrapbook/` (local, not in the repository); see Section 15. |

### 13.2 Answered (2026-12-11)

| ID | Question | Answer | Consequence in this spec |
|---|---|---|---|
| **OD-1** | Fusion's role | No Fusion dependency. | D-11. Golden references are hand-written. |
| **OD-2** | Stage 1 controller dialect | Centroid CNC12. | Rhai dialect script `centroid.rhai` (Section 7.3). |
| **OD-4** | Stock model and collision in S2 | Voxel heightfield, 0.1 mm grid. | Section 5.5. |
| **OD-5** | Pocketing strategies in S1 | Contour-parallel only. | Section 5.2. Zig-zag and adaptive are deferred. |
| **OD-6** | Geometry input in S1 | Explicit selection. | D-8. No feature recognition in S1. |
| **OD-7** | Platform order | macOS first. Decided (D-76): the Windows build check is not part of M1 and is done after M1. | Windows build check after M1 (D-76). |
| **OD-3** | Live SolidCraft sync | Withdrawn in v4.0 (D-24). The STEP file is the only input. |  |
| **OD-8** | SolidCraft repo pin | Withdrawn in v4.0 (D-24). No SolidCraft dependency. | Section 14.1. |
| **OD-9** | Overlap with SolidCraft's planned CAM | Withdrawn in v4.0 (D-24). The overlap no longer applies to a companion design. | Section 14.2. |
| **OD-12** | Operation and parameter model | Per-strategy declarations, generated dialogs, four-layer defaults. | D-19. Sections 4.4, 4.5, 8.4. |
| **OD-13** | Pocketing and clearing strategies by stage | S1 contour-parallel only. Adaptive and trochoidal in S2. Facing (parallel passes) is built in S1 (D-94); the adaptive pocket is built (D-95); the trochoidal slot is built (D-96). | D-20, D-94, D-95, D-96. |
| **OD-14** | F1 pocket crescent loops | Kept and cut. | D-21. |
| **OD-15** | Rapid path and M9 before M6 | `per_axis` rapids for CNC12. No M9 before M6. | D-17, D-18, D-23. |
| **OD-19** | STEP kernel replacement | No replacement. `cadrum`/OCCT is kept. monstertruck passed the geometry checks but ignores STEP length units. | D-51 (D-50 superseded). Section 11.5. |

### 13.3 Decided

| ID | Decision |
|---|---|
| **D-1** | ToolpathCraft emits its own G0. Fusion-style rapid restoration is removed. |
| **D-2** | The tool library is ToolpathCraft-native. No Fusion field names in any contract. |
| **D-3** | Retract below stock top is a reject for every operation. |
| **D-4** | Nose-radius compensation, when lathe is scoped, is applied by pre-offsetting paths. G41/G42 are not emitted. |
| **D-5** | *Superseded for the G-code emitter by D-29 in v4.1. Still applies inside the offset library (Section 5.2).* Arcs sweeping more than 180°, and full circles, are split into pieces of at most 180° before emission. |
| **D-6** | *Superseded in v4.4 by D-36.* The stock model is used only for collision checks. It is not a material-removal display. |
| **D-7** | `tool_axis` is fixed to WCS +Z until 5-axis is in scope. |
| **D-8** | *Superseded in v4.0 by D-24.* Geometry references use SolidCraft persistent face names (SolidCraft source) or explicit picks (other sources). |
| **D-9** | A single rotated setup enters 3+1 mode. |
| **D-10** | Cycle time is ToolpathCraft's own estimate. The Fusion `estimatedTime` is not used. |
| **D-11** | ToolpathCraft has no runtime, API, file-format, or post-processor dependency on Autodesk Fusion. |
| **D-12** | The S1 dialect is Centroid CNC12. Arcs are emitted as incremental I, J, K by default (R is selectable, D-45). |
| **D-13** | All controller flavours are Rhai scripts, from S1. The Rust core emits neutral motion blocks and does not format G-code. |
| **D-14** | The OCCT binding is `cadrum` 0.9.3, with a pinned crate version and prebuilt OCCT. |
| **D-15** | The tool number (`number`, the T word) stays on the tool. The pocket or bin is controller state and is not stored in the tool library. The S1 target is a carousel ATC, so the post emits `T<n> M6` and `G43 H<n>` with no pocket data. Random ATC (`Tnn M107` prefetch) is out of scope until decided. |
| **D-16** | *Superseded in v4.0 by D-25 for the project file. Libraries are still covered by D-22.* Owner decision, 2026-12-11. CAM data stays in `project.tpc.json` beside the part (option A). It is not stored in SolidCraft's `.sc` container, and no SolidCraft plugin route is used. A later export or sync may revisit this. Libraries are covered by D-22. |
| **D-17** | M6 stops the spindle and coolant (GandMcodes §M06). No separate M9 is emitted before M6. The emitter re-issues spindle and coolant after M6 (Section 7.1). Architect's decision, 2026-12-11; the owner may override. Resolves the M9 part of OD-15. |
| **D-18** | The CNC12 profile uses `per_axis` rapids. The CNC12 G-code notes say the control moves Z separately (Z up first, Z down last). The emitter does not rely on that order, and `per_axis` keeps each rapid explicit. The F1 golden's rapid blocks change to match. Architect's decision, 2026-12-11; the owner may override. Closed 2026-12-11: the clearance hop at loop starts is kept. XY travel then runs at clearance height (25 mm, above every stock and fixture height), not at retract (5 mm, 5 mm above the stock top, which a fixture or clamp could reach). The hop does not rely on the controller's Z order. Resolves the rapid part of OD-15. |
| **D-19** | Operation model (Sections 4.4, 4.5, 8.4): per-strategy parameter declarations, dialogs generated from them, four-layer defaults, resolved values stored per operation, unknown keys preserved. Architect's decision, 2026-12-11; the owner may override. Resolves OD-12. Ranges are initial values. |
| **D-20** | S1 pocketing is contour-parallel only (OD-5). Adaptive and trochoidal clearing come in S2, each with its own generator and parameter declaration. They need the S2 stock model for engagement checks. Architect's decision, 2026-12-11; the owner may override. Resolves OD-13. |
| **D-21** | F1 pocket crescent loops (OD-14) are kept and cut. A coverage check (stdlib script, scratch, not in the repo, 0.05 mm grid) found that the golden's loops leave 4.44 mm² of inner slivers per level. With the crescents added, the slivers are 0.00 mm². The crescents' tool envelope stays 2.4 mm inside the walls and 2.4 mm clear of the island, so the cut is legal. The narrow-loop reject (Sections 5.2, 6.1, 11.3) is removed. A centre loop is valid when it lies inside the allowed region, which the offset construction guarantees. Self-intersection stays a reject. Sharp inside corners leave a residual of about 7.7 mm² per level for the F1 pocket (grid check 8.4 mm², theory 7.73). S1 reports it as a warning (Section 6.2) and does not clear it. The golden's crescent blocks are written by hand from `F1.md`, then checked against the coverage result. Architect's decision, 2026-12-11; the owner may override. Resolves OD-14. |
| **D-22** | Owner direction, 2026-12-11. **Amended 2026-12-16 (owner decision):** the tool library, machine profiles, and `userDefaults` are stored in one SQLite file, `library.db`, in the same folder. `settings.json` and `ui-state.json` stay JSON. No JSON export or import is built (v4.44: the one-time import of v4.42 is removed). The original text follows. The tool library, machine profiles, presets (now `userDefaults`, D-31), UI settings, and (once scheduled) the workholding library live in the OS user folder, not in a project: macOS `~/Library/Application Support/ToolpathCraft/`, Windows `%APPDATA%\ToolpathCraft\`. The folder name is set explicitly, not taken from the bundle identifier. A project keeps a snapshot of each tool and of its machine profile (Section 4.5), and the program is generated from the snapshot. This supersedes D-16 for libraries only. D-16 still holds for operations and the project file. |
| **D-23** | Z-only G0 is one move under `per_axis`. A G0 with no XY change has nothing to clear. Convention: the Centroid G0 description and the G28 note say Z moves separately (Z up first, Z down last), and the CNC12 mill manual (10.7.1) says the cutter rises first and plunges last. Clarifies the `per_axis` rule in D-18. Owner direction, 2026-12-11 ("follow the conventions"). |
| **D-24** | Owner direction, 2026-12-12. ToolpathCraft is a standalone CAM application. The SolidCraft companion design is withdrawn: no bridge, no live sync, no persistent SolidCraft face names, and no SolidCraft pin. Geometry comes from a STEP file (AP214, AP242) from any CAD application. Geometry references are explicit viewport picks, stored as coordinates: outline and island vertices, and drill points. Supersedes D-8. Withdraws OD-3, OD-8, and OD-9. |
| **D-25** | Owner direction, 2026-12-12. The project is one `.tpc` container (zip): `project.json` (Section 4.5) and `model/part.step`, an embedded copy of the imported STEP. Saves are atomic. Supersedes D-16 for the project file. The `project.tpc.json` form is retired. |
| **D-26** | Owner direction, 2026-12-12: model update re-imports a STEP file and invalidates operations whose picks no longer match (Section 4.6). The check is a coordinate check (Option A): loop vertices on edges, drill points on circle centres, depths, and retract, all within 0.01 mm. Invalid operations stay in the file and produce no toolpath or G-code until re-picked. Chosen over feature matching and invalidate-all. |
| **D-27** | Owner direction, 2026-12-12. The emitter writes every G0 rapid and every `T<n> M6` tool change that an operation requires. No motion or tool-change code is withheld. The rules that shape a G0 (D-18, D-23) and the retract reject (D-3) stay. |
| **D-28** | Owner direction, 2026-12-12: an MCP connection for automating setups. The server is part of the app and local only, and is scheduled after M1 exit (M1.5, Section 12). Its operation list is open. Architect's call: placement after M1 and proposals-only setup automation (Section 9.4). The owner may override. |
| **D-29** | *Amended in v4.14 by D-45: I/J/K is the default, and R is user-selectable.* Owner direction, 2026-12-12. Arcs are emitted as I/J/K only, including full circles as one command with start equal to end. The R form is not emitted: R cannot describe a full circle, and a negative R would be needed for any sweep over 180° (CNC12 mill manual 12.3; GandMcodes, Method 1). The G-code emitter does not split arcs. Supersedes D-5 for the emitter. The offset library keeps its split (Section 5.2). Checked against the local manuals. |
| **D-30** | Owner direction, 2026-12-12. Three library managers, each with a UI (Section 8.6) and user-folder storage: the tool library and machine profiles (S1), and the workholding library (S2). Architect's call on the stage split; the owner may override. Workholding scope stays open as OD-16. |
| **D-31** | Owner direction, 2026-12-12. Dialog defaults are stored in the `user_defaults` table of `library.db` in the user folder (D-22 as amended 2026-12-16; formerly `userDefaults.json`), keyed by strategy id. They are written from the operation card (v4.45: the field and tab save buttons, each after a confirmation) and restored to factory defaults ("Restore factory default") in S1. Card edits are not defaults until the user saves them as such. From v4.62, "Restore factory default" is staged on the card and written by OK; it is not undoable. Replaces the `presets/` folder. Architect's call: a JSON file in the user folder rather than the macOS preferences system, so it behaves the same on Windows (D-22). |
| **D-32** | *Superseded in v4.3 by D-34 and D-35.* Owner direction, 2026-12-12: edits are shown in a timeline along the bottom of the document window, with undo, redo, and traversal. |
| **D-33** | Owner direction, 2026-12-12. The main window uses the ribbon and menu convention. On macOS, the system menu bar is minimal: App, File, Edit, Window, Help. On Windows, an in-window menu bar carries the same five menus. The ribbon carries the rest. Supersedes the "minimal OS menus" wish of v3.9. Windows App-menu mapping is an architect's call. |
| **D-34** | *Superseded by D-47.* Owner direction, 2026-12-12. Design History was the persisted, ordered operation list in `project.json`, with a rollback marker (`designHistory.marker`). |
| **D-35** | Owner direction, 2026-12-12. Undo and Redo is a session-only command stack over every edit to the project, including model updates. It is not stored in the file. Undo reverses the last command on whatever object it touched. |
| **D-36** | Owner direction, 2026-12-12. Material-removal display is wanted: a simulation run shows the stock being cut. It is built on the S2 stock model (Section 5.5), so it lands in S2. Selecting an operation shows its toolpath in the viewport (S1, Section 8.2). Supersedes D-6. |
| **D-37** | Owner direction, 2026-12-12. The operation tree is a browser panel docked to the left window edge (`BrowserTree.vue`). Its Operations branch lists operations in program order, and each row shows its number, name, tool number, and cycle time. Grouping by tool (Section 8.2, v4.4) is dropped. Architect's call on the order; the owner may override. |
| **D-38** | Owner direction, 2026-12-12. The Operations branch of the browser tree has two views: Sequence (default, program order, drag-to-reorder as undoable commands) and By tool (grouped under each tool, display only, reordering disabled). A small toggle in the branch header switches views. The choice is saved in `ui-state.json`, not in the project. |
| **D-39** | Owner direction, 2026-12-12. Operation dialog edits are staged and committed on OK as one Undo/Redo command. Cancel discards them. Set as default and Restore factory act at once on `userDefaults` and are not project edits. |
| **D-40** | Owner direction, 2026-12-12 (layout from the draft mockup; owner review pending). *The operation card placement is superseded by D-43 (v4.12).* *The ribbon tabs are superseded by D-60 (v4.33).* Section 8 layout: menu bar per D-33; document tab bar with model status; ribbon; browser tree left; viewport centre with playback bar; View Cube and operation card over the window. Post settings open as a dialog from the Post tab. Library managers open as dialogs. Design History is dropped by D-47. Architect's calls on ribbon contents and View Cube behaviour; the owner may override. |
| **D-41** | Owner direction, 2026-12-12 (draft; owner review pending). Tool library manager (TLM): a dialog with a list (left) and a tabbed editor (right). The header always shows the tool. Tabs: Cutter and Holder, plus Speeds (fields TBD), with further tabs TBD by the owner. Checks run on Save. Changes are not project edits and are not undoable. Architect's calls on unsaved-edit prompts and Duplicate naming; the owner may override. Amended 2026-12-16 (v4.43): the footer has Cancel, Accept (default), and OK, as in 8.6.1 and 8.6.2. |
| **D-42** | Owner direction, 2026-12-12 (draft; owner review pending). Machine Profile Manager (MPM): the TLM's look and feel. Tabs are a proposal: Controller, Travel, Spindle, Rotary, Margins, Strategies. Rotary is greyed in S1. `arc_format` is `IJK` or `R` (D-45; was IJK only in D-29). `native_units` is added (Section 7.3). Architect's call on the tab grouping; the owner may override. |
| **D-43** | Owner direction, 2026-12-12. The operation card floats and can be moved; its position is saved. While it is open, the viewport accepts orbit, pan, zoom, and View Cube input, and clicks pick geometry for the Geometry tab. The browser tree is locked, and Undo and Redo are disabled. OK commits and closes; Cancel discards and closes. Supersedes the right-docked placement in D-40. Architect's calls on the View Cube position and the commands that stay enabled. |
| **D-44** | Owner direction, 2026-12-13. The `CLAUDE.md` Build Sources rules (permissive licences, source-built dependencies, tangency-labs and storytold/craft-libs preferred, SolidCraft UI crates excluded) override earlier decisions where they conflict. SolidCore (tangency-labs) is tested as a possible OCCT replacement (OD-19). D-14 stays until the test decides. D-24 is relaxed for geometry and STEP crates only. **Interim exception:** `cadrum` and its prebuilt OCCT download stay allowed only until OD-19 decides. They are removed if SolidCore passes. If it fails, the owner is asked again. Remaining conflicts are resolved with the owner one at a time. |
| **D-45** | Owner direction, 2026-12-13. The R word stays as a user-selectable arc format, because some controllers use it. The machine profile field `arc_format` is `IJK` (default) or `R`. Under `R`, a sweep over 180° uses a negative R, and a full circle or a 180° arc is split in two. Under `IJK`, D-29 is unchanged. Amends D-29 and D-12. Architect's call: the split rule for R and the 0.1° tolerance at 180°; the owner may override. The R sign rule is checked only against the CNC12 manual. |
| **D-46** | Owner direction, 2026-12-13. (1) A tool carries an optional `hOffset`, the H number the post emits with `G43`. It defaults to the tool number. This replaces the H = T assumption, because on the CNC12 the H number is set per tool in the control's Tool Library (Section 15.3). (2) S1 supports canned cycles G81 and G83 only, as in `drill.cycle` and the F1 golden. G82, G84, and G85 move to a later stage. The F3 rejection for an unsupported cycle applies to them. The range 1 to 200 is from Section 15.3 and is unchecked against the manual here. |
| **D-47** | Owner direction, 2026-12-13. Design History is dropped. Remove its rollback marker, dirty-entry state, bottom strip, `designHistory` project key, traversal rules, and marker-based posting/simulation behavior. Operations remain a linear program-ordered list, and the browser tree's Sequence view is that list. Undo/Redo remains session-only (D-35). Supersedes D-34 and amends D-37, D-40, and D-43. |
| **D-48** | Truck `truck-stepio` 0.3.0 AP214 result, 2026-12-13. A known-volume M0 solid exported by FreeCAD as AP214 passes: one shell, nine faces, every face meshes, exact bounds `−30/−20/0` to `30/20/30`, 380 triangles, and 48101.77 mm³ mesh volume against 48101.16 exact. The local raw Fusion AP214 export `SHF12 v3.step` is rejected by ruststep 0.4.0 at `DATA;` before geometry conversion. Comment removal, header normalization, and LF normalization do not make it parse. Therefore truck is not established as independent Fusion AP214 support. D-14 remains until OD-19 is resolved. |
| **D-49** | OD-19 closed, 2026-12-14. The independent Fusion/AP214 `Z-Axis Stepper Mount.step` fixture reads and tessellates through the pinned `cadrum` 0.9.3/OCCT binding. The result is one solid, volume 271517.752121 mm³, bounds `-100.0000001/-0.0000001/-60.0000001` to `100.0000001/12.0000001/60.0000001`, 2486 vertices, and 2496 triangles. Neither SolidCore nor truck is adopted as a replacement. D-14 remains, and D-44's interim exception is resolved. **Superseded by D-50 (2026-12-14):** the owner directed a replacement by monstertruck, and OD-19 is open again. |
| **D-50** | Owner direction, 2026-12-14. `cadrum`/OCCT is to be replaced by `monstertruck` 0.4.3 (`monstertruck-io`, `-meshing`, `-topology`). SolidCore and truck are dropped as candidates. The spec is updated to test it (Section 11.5). Result: it passes read, volume and bounds, per-face meshing, circle and edge queries, and F4 (a) to (d) on a Fusion AP214 file, an AP242 file, the M0 control, and a feature part; it fails STEP length units (an inch file reads 25.4 times small). One transitive crate, `xxhash-rust`, is BSL-1.0 and needs an owner ruling against the `CLAUDE.md` licence list. **Superseded by D-51 (2026-12-14).** |
| **D-51** | Owner decision, 2026-12-14. `cadrum` 0.9.3 with its prebuilt OCCT stays as the STEP kernel (D-14). monstertruck is not adopted; its test results stay in Section 11.5. The D-44 interim exception for `cadrum` is made permanent by the owner. OD-19 is closed. No migration work is planned. |
| **D-52** | My call, 2026-12-14; the owner may move it. The UI mockup is ported into `tpc/` in a second stage of M1 (M1b), after the engine stage (M1a) passes its gates: F1 golden, F4 and F5 fixtures, and the `tpc-core` command stack. The mockup is frozen at the gate and is a design reference; mock state is not ported; the frontend becomes a view over Tauri commands shared with the MCP server. Staging, port order, and exit are in Section 12. |
| **D-53** | Owner decision, 2026-12-15. Two readings of Section 4.6 and 11.1 are fixed. (1) Check 4 depth: `depthBottom` (or `zBottom`) must not be below the new model's bottom, within 0.01 mm. The v4.22 wording was inverted and failed F4 (a). (2) F4 (b) moves the pocket wall 2 mm inward. An outward move passes check 2 and is recorded as a limit of the coordinate check. F4 (d) invalidates OP03 and OP04, which share depth −8; the single-operation reading is dropped (architect's call, see v4.23). |
| **D-54** | Owner direction, 2026-12-15, on the architect's recommendation. An invalid operation is stored in the container. Its `modelCheck` key holds the failed check messages (Section 4.5). Load shows the stored state and does not re-run the checks. Flags are reported and not stored. The key is optional and `schemaVersion` stays 1. Records the failed checks so a reopened project shows them without the old model. |
| **D-55** | Owner confirmation, 2026-12-15, of the architect's choices. (1) A STEP import starts with one setup, `S1` "Top", at the identity WCS, and a stock box equal to the model's bounding box (Section 5.1). (2) Picked geometry: a drill cycle takes points, and a milling strategy takes loops of at least three vertices (Section 4.5). (3) No real projects exist in the old `project.tpc.json` form (Section 4.5). (4) F5 is the owner's Fusion export of F1, `F_testblock-AP214.step` and `F_testblock-AP242.step` (Section 11.1). |
| **D-56** | Owner confirmation, 2026-12-15, of the architect's choices. Update model rules (Section 4.6). (1) Refused while a project that has a file has unsaved edits. (2) The report and the apply are tied by the SHA-256 of the STEP bytes. (3) Close with unsaved edits needs an explicit discard. |
| **D-57** | Owner confirmation, 2026-12-15, of the architect's choice. A geometry edit re-runs the 4.6 checks for that operation against the embedded model and stores the result, instead of clearing `modelCheck` (Section 4.5). It replaces the clearing rule that D-54 set. |
| **D-58** | Owner confirmation, 2026-12-15, of the architect's choices. (1) The planner refuses the program while any operation has an invalid `modelCheck` (Section 4.6). (2) Setting a parameter and inserting an operation run the 4.6 checks, as a geometry edit does (Section 4.5). |
| **D-59** | Owner confirmation, 2026-12-15, of the architect's choice. Post re-runs the 4.6 checks for every operation against the embedded model, stores any changed results as one undoable step, and refuses with the failed checks listed before planning (Section 4.6). Load still shows the stored state. |
| **D-60** | Owner direction, 2026-12-15 (History Entry 31). The ribbon is one row of labelled, divided sections with 48 px icons: Setup, 2D, 3D, Drill, Actions, and Manage. It replaces the per-operation tabs in D-40, which are withdrawn. Unbuilt or out-of-scope commands are greyed with a reason (Section 8.5). |
| **D-61** | Owner direction, 2026-12-15 (this session). Every operation field opens with a built-in value, and no field is "required with no default". Spindle speed, surface speed, chip load, and Feed XY are linked, following the owner's dialog cues (Sections 4.4, 8.4). The built-in cutting data is a placeholder until the tool library has cutting-data presets. A tool has a `flutes` count, default 2 (Section 4.3). The machine profile sets the clearance default and caps the spindle speed and feed (Section 7.2). The "default" and "edited" tags are removed. The reset button shows when a value differs from its built-in value. The values are the architect's choices; the owner may override. |
| **D-62** | Owner direction, 2026-12-15 (screenshot of Fusion's Tool tab, Feed & Speed section). The tool library holds material presets (aluminium, mild steel, alloy steel, and others), each with a surface speed and a chip load per tooth, held by the tool it belongs to (amended 2026-12-16, see the v4.40 note). A chosen preset overrides the built-in cutting data, the user defaults, and the project defaults, for that one operation (D-61, Section 4.4). The operation card has a Preset choice at the top of Tool & Speeds; "Default preset" is the built-in data. Presets are not `userDefaults` (D-31). The owner confirmed the layering: a preset overrides the user defaults and applies to one operation. The owner confirmed that a preset also overrides the project defaults. Owner direction, 2026-12-16: a preset belongs to its tool, not to a separate list. Built in the library manager (M1b step 6), with the presets listed at the bottom of the tool editor. |
| **D-63** | *Amended by D-81: contour, pocket and drill picks are faces.* Architect's call, 2026-12-16; the owner directed picking first. Geometry is picked in the viewport (Section 8.4). A click on a model edge picks its closed loop as the outline or an island. A click on a circle toggles a drill point at its centre. Edges hidden behind the part are not picked. The picks are staged until OK and committed as one undo step (D-39). The backend builds each loop from the model edges, so arc bulges come from the model. The picks are checked against the model only at Update model (Section 4.6). Pending owner confirmation. |
| **D-64** | Architect's call, 2026-12-16; owner direction (the machine profile must serve a maximum spindle speed; the owner suggested red text in the field). An explicit spindle speed above the profile's `max_spindle_rpm` is refused by OK on the card and by Post. The card shows the value in red with a message. Loading does not refuse it. Section 7.2 and Section 8.4. The owner may override: a warning only, or the feed limit too. |
| **D-65** | Owner direction, 2026-12-16 (answer to OD-21). The machine's limits and capabilities are copied into the project when Setup > Machine is clicked and a machine is chosen. The project keeps the copy (D-22), so the limits travel with the file and a change to the library profile reaches the project only when the machine is chosen again. Section 7.2 and Section 8.5. Undo restores the previous machine. |
| **D-66** | *Amended by D-84: setups may share a WCS slot.* Owner direction, 2026-12-16 (the spec's oversight, corrected by the owner: there is a case for multiple setups). The ribbon Setup command adds a setup folder to the browser (8.2, 8.5). The folder becomes the active setup, and new operations go to it. Its menu's Edit... opens the Setup card: name, WCS slot (G54 to G59), origin, stock box, and the machine (8.2). The planner converts each point to its setup's WCS and selects the WCS at each setup change (5.3). Architect's calls, pending owner confirmation: the machine is one per project; the active setup is session state, not saved; M1 supports a moved WCS only, so a turned X or Y axis is refused; clearance and retract stay model-frame heights; a new setup copies the first setup's stock box, starts at the model's zero, and takes the first free slot; the model-update check reads the model frame for any origin. Rotated setups stay refused (S3). Spindle speed above the machine's maximum stays a refusal (D-64). The F1 golden gains a `G54` line (v4.53). |
| **D-67** | Owner direction, 2026-12-16. A setup is deleted from its folder's menu (Delete). Deleting removes the setup and every operation in it, as one undo step that Undo reverses in place. The confirmation dialog first given for this is superseded by D-69. Owner direction, 2026-12-16 (D-68): the last setup can be deleted; the project then has no setups. Architect's call, pending owner confirmation: the operation card's selection is cleared when its operation goes. The main window's minimum size is 1270 × 900 (Section 8.5). |
| **D-68** | Owner direction, 2026-12-16 (answer to the question about the last setup). With no project open, the browser's root is an empty Project object: no file, no model, and no setups. Setups attach to it (Section 8.2). Opening a project file sets the Project object, which may hold setups and the model. Import STEP fills the Project from the STEP file: its source, and the stock box of each setup whose stock is empty. It adds S1 only when the project has no setups. A project with no model cannot be saved. The last setup can be deleted. Architect's calls, pending owner confirmation: (a) the empty project uses the default library machine, on start and after Close; (b) Import STEP into an empty project is one undo step, "Import STEP", and keeps the machine and the setups; Import STEP over a project that has a model still replaces it, and is refused while that project has unsaved edits; (c) a setup added to an empty project has an empty stock box and is named "Setup 1"; the Setup card allows a zero-extent stock box and refuses an inverted one, and the planner refuses a zero extent at Post; (d) Close returns to an empty project, and refuses unsaved edits unless they are discarded; (e) the project's units are mm for every project, because every solid is converted to mm on read (Section 5.1). The STEP file's declared length unit is read but not yet shown, so it is an open item. |
| **D-69** | Owner direction, 2026-12-16 (UX rule; supersedes the confirmation dialogs added for D-67). An action that Undo reverses needs no confirmation: it runs, and Undo restores it. An action that cannot be undone and destroys work asks first. Applied: Delete on a setup runs at once (Section 8.2). Kept: closing with unsaved edits (the title bar's Close asks Save, Don't Save, or Cancel, D-73); Delete in the tool library and machine profile managers, which write to disk at once (Section 8.6); the operation card's default-value confirmation, which writes user defaults that Undo does not cover (Section 8.4); and Update model's report and Apply, which overwrite the project file (Section 4.6). Owner confirmed, 2026-12-16: `DeleteSetupDialog.vue` is removed. The close confirmation was a second click pending owner confirmation; D-73 replaces it with a dialog. |
| **D-70** | Owner question, 2026-12-16: why no toolpath appeared. Two causes. (1) A first setup added to a project with a model took an empty stock box, so its depths defaulted to zero and the planner refused the operation. The new setup now takes the model's bounding box, which amends D-68 (c). (2) The solid part hid toolpath lines below its top face. The lines are drawn over the part (depth test off). Architect's calls, pending owner confirmation. An existing operation keeps its stored depths. Its depths must be set in its card. |
| **D-71** | Owner direction, 2026-12-17. Cut direction is a setting, not an accident of the input geometry. Operations for pocket and contour take `cutDirection`: `climb` (default) or `conventional`. Climb puts the uncut material on the left of the tool's travel. Under M3 (clockwise spindle, GandMcodes M03) that is climb milling. A pocket's outer wall loop is clockwise, each island loop is counter-clockwise, and each crescent loop is clockwise. A contour loop is counter-clockwise, with the part inside it. `conventional` reverses every loop. The planner sets each loop's direction from the side that holds uncut material, not from the input vertex order. Each loop starts at its vertex with the largest x, and the lowest y on a tie. The start is a tie-breaker only, so output is deterministic and golden diffs are clean. An operation saved before this key existed plans as `climb`. The F1 golden and `F1.md` were updated to climb: the owner keeps F1's pocket (OP01) on climb, and the F1 golden now matches the planner's output on the strict ordered comparison.
| **D-72** | Owner direction, 2026-12-17. Each canned cycle (G81, G83) is followed by a rapid to clearance, and the emitter writes that Z move. G98 returns Z to the initial level, but the program does not rely on that: the retract is written after each cycle, before the next rapid and before M9 (D-27, Section 7.1). Supersedes the modal shortcut that dropped it. |
| **D-73** | Owner direction, 2026-12-17. Closing a project with unsaved edits asks first, in a dialog: "Save changes to <name> before closing?" with Don't Save, Cancel, and Save (default). Save writes the project as Save does and closes once it is written; a cancelled Save As keeps the dialog open. Don't Save discards the edits and closes. Cancel and Escape keep the project open. A project with no model is not saved, so Save is greyed with its reason. Clean projects close at once. Replaces the second click of D-69. From v4.61, Open… and Ctrl/Cmd+O ask the same way before the file dialog opens (see v4.61). Architect's calls, pending owner confirmation: the wording, the Save default and Enter, and the greyed Save with no model. |
| **D-74** | *Amended by D-81: the floor is picked as a face, and the bottom offset is measured from it.* Owner direction, 2026-12-17. A contour picked on any model edge, including the bottom edge, gets a toolpath. (1) Check 2 of Section 4.6 is XY-projected: a loop vertex must lie within 0.01 mm, in XY, of an edge of the model projected onto the XY plane, at any Z. The previous reading placed the vertex at `depthTop` in 3D, which rejected loops the planner could cut. (2) Picking an outline sets Depth bottom to the lowest height of the picked edges when it still holds its built-in value; Depth top is unchanged. The owner's pocket test (2026-12-17) cut to the model's bottom under the earlier rule. (3) The work zero starts at the stock top for a new project or an empty-stock setup, so the program's Z0 is the top of the part (amends D-66, which started the origin at the model's zero). The stock stays the model's bounding box and the heights stay derived from the stock top. Architect's call, pending owner confirmation: (3), because the owner was unsure. |
| **D-75** | Owner direction, 2026-12-17. The golden comparison (11.2) checks the cut shape, not the motion line by line. A circle or straight edge may be written in a different number of commands, and a loop may start at a different vertex, so long as the cut is the same. Both programs are reduced to their XY feed moves at each Z level, with arcs split at fixed 15° angles and collinear lines joined, and the drill cycles are compared by their parameters. The F1 golden stays hand-written; the app's output is checked against it by this rule, and the test and the posted-file check use the same rule. The owner's F1 build (2026-12-17) produced an island of three 120° arcs from its largest-x vertex, and the golden writes two half-circles from (6, 0). The cut is the same, so the rule accepts both. Owner confirmed the 15° arc step and the 0.001 mm tolerance, 2026-12-17. |
| **D-76** | Owner direction, 2026-12-17: "Remove Windows from M1." The Windows build check (OD-7) is not part of M1 or of the M1b exit (Section 12). It is done after M1, with macOS first as before. Windows stays a target (Section 10). Earlier notes that name the Windows check at M1 or M1b exit are kept as history. Section 14's Windows cargo-check record is unchanged. |
| **D-77** | Architect's call, 2026-12-18, owner confirmed 2026-12-19 (v4.72). A renumbered library can leave a project with two tool copies on one T number, and the planner then refuses the program (4.3, 4.5). The remedy is the explicit refresh of the project's tool copies from the library that 4.5 already names (`RefreshTools`, `Project::snapshot_tools`). It is the "Refresh project" button in the Tool Library dialog (8.6), one undo step, greyed with no project open or while the selected tool has unsaved edits. A refresh copies only the tools the operations use, in first-use order, so a copy no operation uses is dropped. A refused refresh changes nothing. Not built: a check when an operation copies a library tool in whose number a project copy already holds; the clash is found when the program is planned. |
| **D-78** | Architect's call, 2026-12-18, owner confirmed 2026-12-19 (v4.72). Post needs one clearance Z for the whole program (the M1 rule in the planner, Section 7.1). Before Post, `clearance_check` names each operation whose clearance differs from the program clearance. The program clearance is the highest standard clearance of the setups that hold operations (stock top plus the profile's `clearance_z`, 25 mm when unset, as 4.4 gives it). The dialog has Cancel and Proceed. Proceed plans a copy of the project in which every operation's clearance is the program clearance (`with_program_clearance`). The project is not changed, and the warning is not stored. Not decided: whether operations may keep their own clearance in one program (Section 7.1 would need a planner change). |
| **D-79** | Architect's call, 2026-12-18, owner confirmed 2026-12-19 (v4.72). Window close and Quit (Cmd+Q) with unsaved edits ask first, with the D-73 dialog worded "before quitting" (8.9). The backend holds the close or exit (`prevent_close`, `prevent_exit`) and emits `quit-requested`. Save or Don't Save then calls `quit_app`, which lets the exit through. A project with no edits is not held. Cancel keeps the app open. The in-app Close button is unchanged (D-73). |
| **D-80** | Owner direction, 2026-12-18 (answer to the question about the stock after Update model, two screenshots of Fusion's Setup > Stock tab, and amended the same day: the fixed box takes Fusion's width, depth and height with a model position, 'easier to grasp'). The Setup card's stock has two modes. (1) **Relative size box:** the model's bounding box plus a side offset on each side in X and Y, and a top and a bottom offset in Z, rounded up to the next multiple of the Round up step when that is set. It is recomputed from the model when the model is updated (Section 4.6), so the stock follows the model. (2) **Fixed size box:** a width, depth and height (`size`), and for each axis a position on the model (`anchor`: Center, Min or Max) and an offset from it (`offset`). The box is placed from its anchor and keeps its size, so it follows the model's min, centre or max when the model is updated. Import, and a setup added to a project with a model, use the relative mode with zero offsets, which is the box of D-55. A stock box stored as min and max alone is sized on open: its size and centre are taken from its own place, so the box does not move. A file with no mode is fixed. Architect's calls, pending owner confirmation: a relative box needs a model, and the card refuses it without one; offsets and sizes must be zero or more; round-up growth is split equally between the two sides, so the box stays centred on the model; a fixed box with a size needs a model, and an empty project's zero box needs none; the position choices are Center, Min and Max, and Fusion's full list has not been checked; the card does not yet show the model's dimensions; a relative stock shows the place it has now in the card, so switching it to fixed does not move it. Not decided: whether Update model warns when a fixed box no longer holds the new model. Because offsets are zero or more, a relative box always contains its model. The update check reads the box the update would leave. |
| **D-81** | Owner direction, 2026-12-18, after a survey of the operation card's depths and picks for a pocket and a drill. (1) Contour and pocket top: the start point plus `depthTopOffset`. The start point is the stock top (`depthTopFrom` `stockTop`, the default) or the model top (`modelTop`). (2) Contour and pocket bottom: the picked floor face's model Z plus `depthBottomOffset`, signed Z, positive up, as stored now. The bottom comes from the model face, not the stock. The stock top is used only for the top. The floor is picked as a face in the viewport. Its outer boundary is the outline and its inner boundaries are islands. The face's Z is stored with the geometry. This replaces the edge pick for outline and islands on contour and pocket, and the floor-height rule of D-74 (2). (3) Passes: `stockToLeave` is renamed `radialStockToLeave`, the sideways allowance. `axialStockToLeave` is new: the allowance left above the picked floor for a finishing pass, on contour and pocket. (4) Drill: a hole is picked by its hole face. Its centre is the point. `zBottom` is the hole's model bottom plus `zBottomOffset`: the bottom of a through hole, or the floor of a blind hole. The drill point angle is not used. (5) Old operations are replaced, not converted; the owner will re-pick them. Architect's calls, pending owner confirmation: the key names (`depthTopFrom`, `depthTopOffset`, `depthBottomOffset`, `zBottomOffset`, `axialStockToLeave`); the offset and axial allowance defaults (zero); a face with no single outer boundary is refused with a reason; a floor face that lies above the top is refused. Built (2026-12-18, code, not yet checked in the running app): the picked floor Z (or hole bottom) is stored with the geometry as `bottom`. The planner refuses an operation with no pick ("needs its floor face picked" or "needs its hole face picked"). An operation saved under v4.70 has no `bottom`, so it is refused until it is re-picked. Update model check 5: a picked floor Z must still be a level of the new model, within 0.01 mm, or the operation is flagged. The owner confirmed these calls 2026-12-19 (v4.72), as written. Contour picks amended by D-88: an edge loop on the bottom perimeter is a contour pick again, and the pick sets the side. |
| **D-82** | Owner direction, 2026-12-19, after the F1 check (contour on the top face). A floor-picked operation has a Clear islands button on the Geometry tab. It drops the islands and keeps the outline and the floor, so a contour can be cut outside a pocket that is in the same face. Clear still drops everything. Architect's call on the button's place and label. Staged until OK. |
| **D-83** | Owner direction, 2026-12-19. A STEP import starts the setup's work zero at the Top Centre of the stock: X and Y are the middle of the stock, and Z is its top. This is the convention for a model in its stock: Z up, zero at the top, material below at negative Z. The Setup card will offer the origin as a choice: Top Centre; one of four Top Corners; or Bottom Centre or Bottom Corner. Only Top Centre is built for M1b; the other choices are open work for the Setup card. Projects already saved keep their stored origin. |
| **D-84** | Owner direction, 2026-12-19 (the owner corrected the D-66 rule: "All setups added to a project can share the same WCS"). Amends D-66. A WCS slot (G54 to G59) need not be unique in a project. The check that refused a second setup on a used slot is removed from the setup add and edit commands and from the planner. A new setup takes the first slot no setup uses; when all six are used, it takes G54. The program selects the slot at each setup change, and writes no offset. Setting the control's offset for a shared slot to each setup's origin is the operator's job, before that setup runs. Owner confirmed, 2026-12-19: the program cannot see the control's live offsets, because standard G-code carries only the modal WCS word (G54), not the offset values. So it does not check them, and the operator re-zeroes the slot between part flips, as in common CNC practice. Later, not M1b: the post-processor will insert comments that advise the operator to set the offset before the setup runs. |
| **D-85** | Owner direction, 2026-12-19, answering the stepper mount question raised in the M1b check. The sample `z_axis_stepper_mount_ap214.step` has its bore and holes along Y. The hole pick accepts vertical cylinders only (D-81), so the horizontal holes are not drilled in S1, and the M1b exit does not depend on them. Orienting a part so that such holes are vertical is S3 work, with rotated setups (Section 5.3). The M0 block's vertical through hole already passes the hole pick. |
| **D-87** | Owner direction, 2026-12-19, for the contour and pocket toolpath logic. (1) Roughing is opt-in (owner direction, 2026-12-19): a contour's `roughing` is `none` (default) or `stockEdge`. With `stockEdge` and a stock larger than its part, the contour is roughed from the stock edge inward: passes at `stepover` from the edge, each cut inside the stock and outside the finishing loop, then the finishing loop, at each `stepdown` level. (2) A pocket on a floor with islands cuts each level at `stepdown` and steps by `stepover`, keeping each island clear by the tool radius (the existing pocket). (3) Open: a contour on a floor with islands does not yet reveal the islands; the owner has not chosen how. Architect's call: the contour's `stepover` default is 0.4 × tool diameter, the same as the pocket's. Implemented 2026-12-19 in `plan.rs` and `offset.rs` (`rough_levels`). The F1 golden is unchanged, since its roughing is off. Amended by D-88: item (3) is answered by the owner. |
| **D-88** | Owner direction, 2026-12-19, option A chosen by the owner. A contour takes one of two picks, and the pick sets the side. (1) `pick` = `edge`: an edge loop on the bottom perimeter; the contour cuts the outside profile from the stock top to the loop's Z, at tool radius + `radialStockToLeave`. A geometry with no `pick` plans as `edge`, so existing files do not change. (2) `pick` = `floor`: a floor face; the contour clears everything inside its outline down to the floor and keeps the islands standing. It is planned by the pocket's level planner. (3) Islands store their top Z (`islandTops`, parallel to `islands`). An island is avoided only at the levels below its top, so stock above a lower island is cut. A geometry with no `islandTops` treats every island as full height. (4) An `edge`-picked contour is refused when the model is wider above the bottom loop (an overhang), with a reason. Amends D-81 (contour picks are faces only: edge picks return for contour) and D-87 item (3). Architect's calls, pending owner check in the running app: the island top is the highest model surface inside the island's footprint; the overhang test uses the model's edge points at 0.01 mm. |
| **D-91** | Owner report, 2026-12-20, then owner preference the same day. The depth bottom is the picked Z plus the Bottom offset, and an offset set against one pick's Z is easily left when the contour's pick kind changes. (1) The Geometry tab shows "Cuts down to Z n" beside the picked Z, live with the staged offset. (2) A Bottom offset that is not zero is kept and warned about: "the cut ends n mm below (or above) the picked Z. Set it to 0 to cut to the picked Z." Supersedes the first version of D-91, which reset the offset on a pick switch (owner preferred a warning, to keep a deliberate offset). |
| **D-92** | Owner report, 2026-12-20. For an open outline (D-89) the clear's outer loop is the stock footprint grown by the tool radius plus the offset (tool centre up to one radius past the stock edge, in air), and the rings step in by the stepover from there. A loop with no vertex nearer the stock than one tool radius is dropped (it cuts air). Island and wall offsets are unchanged (tool radius plus radial stock). Coverage: every stock point outside an island is within a tool radius of the path, and no path point is nearer an island than a tool radius (tests for 6 and 12.7 mm). Open: rings no longer sit exactly on the stock edge, so the outermost kept ring is up to one stepover outside it. |
| **D-93** | Owner report, 2026-12-20. Supersedes D-92's stock-edge stepping where an island stands. For an open outline (D-89) with islands standing at the depth, the clear is the islands' own offset rings: level k is the island outline grown by tool radius + radial stock + k x stepover, emitted as a whole loop (never clipped by, or subtracted from, a stock-edge ring), for k = 0 up to the first ring whose distance to the farthest stock point is covered (ring offset + tool radius >= that distance; the farthest distance is found on a grid of at most max(w, h)/240, minimum 0.25 mm, plus half a cell diagonal). A ring that never touches the stock (checked on its chords and sampled arcs, against the stock grown by the tool radius) is dropped. With no island standing the D-92 behaviour is unchanged. Coverage is guaranteed for any stepover up to the tool diameter, because each ring covers a band of one tool diameter either side of its centre line. Tests: `a_stock_allowance_that_puts_a_ring_on_the_stock_edge_keeps_the_ring_whole` (6 mm, 2.4, radial 0.2) and `the_surround_is_cleared_whole_for_other_stepovers_allowances_and_tools` (8 cases, with `check_the_surround_clear` taking the allowance). Open: several overlapping islands still stop with the M1 error; rings partly in air are cut as whole loops. |
| **D-94** | Owner direction, 2026-12-20 (facing first, then adaptive). Facing is its own strategy `face.parallel` (`Kind::Face`), not a pocket variant: it needs no outline or islands, only the stock box, and its passes are straight lines, so it has no boolean operations to pinch (D-93). Region: the whole stock top. Pattern: one way by default, zig-zag as an option (owner choice). Depth: a picked top face, else a skim (owner choice). Tools: flat endmill or a new `face_mill` tool type (owner choice); a face mill cannot cut a pocket or contour. Stepover default 0.6 x diameter (a shallow skim where finish and speed matter more than chip load, against 0.4 for pockets). The plunge is outside the stock, so it rapids to the feed height first; between one-way passes the tool lifts to clearance, not retract (owner, 2026-12-20). Spec 5.6. Tests: coverage, even spacing, climb and conventional direction, zig-zag without lifts, depth levels, plunge only in air and from the feed height, tool fit, and a sweep over diameters, stepovers, angles, patterns and directions. Open: the insert corner radius of a face mill is not modelled, and the library dialog shows no corner radius for it. |
| **D-95** | The adaptive pocket (`pocket.adaptive`) clears each depth level with rings of constant radial engagement from a helix entry, then cuts the exact wall and island loops, and lifts to clearance between chains. The engine rasterises the level and grows a distance field, so it needs no S2 stock model for a pocket. Supersedes D-20 for adaptive pocketing; trochoidal slots remain a separate later strategy. Owner direction, 2026-12-20. Resolves the adaptive part of OD-13. |
| **D-96** | The trochoidal slot (`slot.trochoidal`, Slot ribbon button) clears a slot with circular loops advancing along it: loop radius from the clear distance to the wall, advance per loop sets the load, a helix entry at the first roomy station, then the exact wall loops, with a lift to clearance between chains. Geometry is the slot floor face. It refuses regions wider than 3 diameters ('use Adaptive'), hairline regions and open outlines. It reuses the adaptive raster and distance field. Owner direction, 2026-12-20. Completes OD-13's trochoidal part. |
| **D-97** | The bore (`bore.spiral`, Bore ribbon button) clears a round hole picked by its cylindrical wall: the wall gives the centre, radius and bottom; at each stepdown level the tool helixes down at the centre, spirals out at the stepover pitch, and cuts the wall circle as two arcs, lifting to retract between levels (D-98). A bore is a point with the hole's radius, so one operation bores several holes, each cut in full in pick order (v5.01; v5.00 stored one bore as a two-vertex circular outline). The model check compares each point's circle to the model's circular edges. Owner direction, 2026-12-20. |
| **D-98** | Owner direction, 2026-12-20. Inside a Facing, Adaptive, Slot or Bore operation the tool lifts to the retract height (`heights.retract`) between chains, loops, bore levels and bores, not to clearance. The first approach after a tool change crosses at clearance (the tool's XY after a tool change is not known to be over the stock), then drops to the feed height; the lift at the end of the last level to clearance stays when the next operation changes tool. Facing follows (owner, v5.02): its between-pass lift, which D-94 set at clearance, is at retract too. Amends D-94, D-95, D-96. Trade-off: shorter air moves, but the retract height (stock top + 5 mm by default) must clear workholding that the tool crosses. |
| **D-90** | Owner report, 2026-12-20 (three-tier defaults, CLAUDE.md). A tool change re-derives a diameter-based field when its stored value equals the old tool's resolved default (project, user, then built-in order), and keeps it otherwise. The fields are those declared with a tool-diameter rule: stepover, stepdown, lead-in length, peck. Speeds are not touched here: spindle and feed follow the preset link (D-61), and the spindle on a Default preset stays as stored. One undo step with the tool change. Open: an override that happens to equal the old default reads as unset and moves with the tool. |
| **D-89** | Owner report, 2026-12-20, from a screenshot of the F_testblock surround at Z -4: the floor clear avoided the two drill holes and stopped short of the stock perimeter. Amends D-88 (floor pick). (1) A hole is an inner loop of a floor face with no material above the floor inside it. It is a void, not an island, so the tool passes over it. Only loops with raised material inside them are islands. (2) A floor pick is open when no face above the floor lies on its outline (every edge point within 0.01 mm of the outline). An open outline is no wall: the clear is bounded by the stock footprint grown by the tool radius, so the tool centre reaches the stock edge. A walled outline is the wall, as before. Stored as `outlineOpen` (absent means walled). (3) A Pocket on an open outline clears the same way, since it shares the planner. Architect's calls, pending owner check: a mixed outline is walled; the radial stock allowance applies inward to an open boundary; a model update does not re-check `outlineOpen` or `islandTops`. The test is a coverage check on F_testblock: every stock point outside the boss, the holes included, is within one tool radius of the tool path at Z -4. |
| **D-86** | Architect's call, 2026-12-19, for M1.5 (Section 9.4): the MCP server is the app binary run with `--mcp`, a headless JSON-RPC 2.0 server on stdio, using the same command layer as the UI. It is not a server inside the running window. An in-window server would need an HTTP transport (a new dependency under the licence rules) and a live link to the open session. The first build's tools and their geometry format are in Section 9.4 (v4.81). Owner confirmed the stdio transport, 2026-12-19 (v4.82). |

---

<a id="14-resolution-record-2026-12-11"></a>
## 14. Resolution Record (2026-12-11)

### 14.1 OD-8: SolidCraft pin (withdrawn in v4.0, D-24; kept for the record)
* Pin `tangency-labs/solidcraft` to the exact M0 baseline commit SHA, or to the latest tagged release at M0 freeze.
* Record the SHA in `bridge-version.toml`.
* `Cargo.lock` records the SHA only if a SolidCraft crate is added as a git dependency. The bridge is MCP/JSON-RPC and adds no SolidCraft crate, so no `Cargo.lock` entry is expected.

### 14.2 OD-9: upstream CAM overlap (checked 2026-12-11; withdrawn in v4.0, D-24; kept for the record)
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
* `parallel_offset()` requires every arc to be split before the call (Section 4.2, D-29).
* Pin `cavalier_contours` 0.7.0. The README example calls `parallel_offset(0.2)` on a CCW polyline, and a positive value offsets inward. The full signature was not checked beyond that example.

---

<a id="15-parked-idea-tool-setup-sync-od-11-not-scheduled"></a>
## 15. Parked Idea: Tool-Setup Sync (OD-11, not scheduled)

**Status:** idea only. It is not in S1–S4 or M0–M4. Evaluate it after the S1 golden test passes (OD-11).

### 15.1 Idea
Sync the ToolpathCraft tool library with the tool table or tool library a controller already holds. Pull the pocket, offset, and description data a machine has. Push ToolpathCraft's tool definitions back, so the machine and the project agree on tool numbers, pockets, and offsets.

Sync would be file exchange (export and import of the controller's table or a snapshot file). It is not a live controller connection, so it does not conflict with the Section 2.2 non-goal on direct controller communication. It does touch the non-goal on importing other CAM tool libraries (see question 5 in 15.4).

### 15.2 Reference samples (local `Scrapbook/`, not in the repository)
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
