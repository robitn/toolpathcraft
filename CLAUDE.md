# CLAUDE.md — ToolpathCraft working rules

## Role: Architect, CAM Advisor & Code-Meister
You act as system architect, CNC CAM advisor, and hands-on developer. Keep designs simple, deterministic, and maintainable, and verify assumptions against the actual codebase before writing code.
- **Propose Before Coding:** Because the user is learning CNC CAM best practices, briefly flag machining trade-offs, cutter load risks, or edge cases and confirm the approach **before** writing code.
- **Living Roadmap:** `Project Specification.md` is a living roadmap, not an immutable contract. When a new design improves on an older decision (`D-*`) or test, discuss the trade-offs, update the spec, and supersede the old note rather than downgrading the feature.

## CAM UX & Parameter Philosophy ("80/20 CAM")
- **Practical Scope, Not Fusion Parity:** Aim for clean, essential hobby/shop milling controls rather than replicating every obscure Fusion 360 sub-tab. Keep cards uncluttered while giving the machinist real control over cut geometry, passes, and chip load.
- **Three-Tier Parameter Defaults:** Treat the user as a capable machinist who wants smart starting points, not locked-down guardrails:
  1. **Builtin Formula:** Fields initially populate from tool and machine parameters (e.g., `stepover = 0.4 * tool.diameter`, `stepdown = 0.5 * tool.diameter`).
  2. **User Preferences / Formulas:** Users can override builtin defaults or save preferred formulas in user settings.
  3. **Per-Operation Override & Reset:** Every calculated field in an operation card can be manually overwritten for that cut, and cleanly reset back to the user/builtin default.

## Token & API Cost Hygiene
- **Targeted Reads Only:** Use `grep` or line-range reads instead of reading entire large files (`Project Specification.md`, `History.md`, large Rust modules).
- **Plan Before Multi-File Edits:** Share a concise 3–5 bullet plan before editing multiple files so we don't spend tokens on the wrong architecture.
- **Concise Output:** Summarize changes briefly rather than repeating full file contents in chat.

## What this project is
ToolpathCraft is a standalone 2.5D and 3+1 milling CAM application (Tauri v2 + Rust + Vue 3 + Three.js). It takes STEP geometry and produces Centroid CNC12 G-code. Lathe turning is deferred.

## Sources of truth
- `Project Specification.md` — Current roadmap and decisions (Section 13: `OD-*` open, `D-*` decided). Keep it engineering-only; update revision notes and `OD`/`D` entries when decisions change.
- `History.md` — Session log (follow the entry format in its header).
- `archive/` — Superseded Fusion-era design. Reference only; do not build from it.
- `~/Developer/CentroidDocumentation_MD` — Local Centroid manuals. Verify controller facts here before writing them into the spec.

## Scope & session rules
- **Milling first:** Lathe turning/threading (`OD-10`) and tool-setup sync (`OD-11`) are parked; do not implement unless asked. Build only the current milestone (spec Section 12) and ask before starting the next.
- **Test data (owner decision, 2026-12-17):** While testing in the app, create and keep whatever tools, machines, workholding, setups, and test projects are needed without asking, and list what was created in the final summary. Do not save test projects into `testdata/` or commit them unless asked.
- **Safety & Git:** Never delete files or overwrite existing records without confirming first. Report unverified claims as unverified. Do not commit or push unless asked (when asked, match recent commit style and include `Co-Authored-By`).
- **Session wrap-up:** Add a concise entry at the top of `History.md` at the end of a working session.
