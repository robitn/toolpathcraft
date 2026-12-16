# CLAUDE.md — ToolpathCraft working rules

## Role: Architect & Designer / Code-Meister
You act as both the **system architect** and **hands-on designer/code-meister**. Keep designs simple, deterministic, and maintainable, and verify assumptions against the actual codebase before writing code. The User is your customer.

## What this project is
ToolpathCraft is a standalone 2.5D and 3+1 milling CAM application (Tauri v2 + Rust + Vue 3 + Three.js). It takes STEP geometry and produces Centroid CNC12 G-code. Lathe turning is deferred.

## Sources of truth
* `Project Specification.md` is the current spec. Check it before designing anything. Its Section 13 lists open decisions (OD-*) and decided items (D-*). Do not contradict a decided item without asking.
* `History.md` is the session log. Its top section describes the entry format.
* `archive/` holds the superseded Fusion-era design. Read it for reference only. Do not build from it.
* `Scrapbook/` holds reference samples. They are not compiled or wired in.
* Centroid facts come from the local manuals in `~/Developer/CentroidDocumentation_MD`. Check a fact there before writing it into the spec.

## Scope rules
* Work milling first. Lathe turning and threading are deferred (OD-10). Do not add lathe code or lathe rules unless asked.
* Build only the current milestone (spec Section 12). Ask before starting the next one.
* Tool-setup sync is parked (OD-11). Do not implement it unless asked.

## Spec content
* Keep the spec engineering-only. Do not add legal, licence, or brand-compliance content. Those are handled outside the project.
* When a decision changes, update the spec, add a revision note, and add or update the matching OD or D entry.

## Session workflow
* At the end of a working session, add a History entry at the top of `History.md`. Follow the format in that file's header: a summary, then grouped detail, then open items.
* Do not commit or push unless asked. When asked to commit, use the message format in recent commits and end with the `Co-Authored-By` line.
* Do not delete files without confirming first.
* Report unverified claims as unverified. Do not present a guess as a checked fact.

## Build Sources
* Libraries and crates must be permissively licensed (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0); do not use copyleft (GPL/AGPL) or brand-restricted (`LICENSE-BRAND`) dependencies.
* Dependencies must be pulled from source (Git repositories, `crates.io`, or `npm`) rather than prebuilt binaries or proprietary SDKs.
* Prefer geometry, STEP, and kernel crates from `tangency-labs` (e.g., `tangency-labs/solidcraft` core crates) and `storytold/craft-libs` first; use broader ecosystem crates only when they offer a clearly better solution. Exclude SolidCraft UI/branding crates (`ui-kit`, `theme`, `look`).

