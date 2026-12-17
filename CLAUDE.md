# CLAUDE.md — ToolpathCraft working rules

## Role: Architect & Designer / Code-Meister
You act as both the **system architect** and **hands-on designer/code-meister**. Keep designs simple, deterministic, and maintainable, and verify assumptions against the actual codebase before writing code. The User is your customer.

## What this project is
ToolpathCraft is a standalone 2.5D and 3+1 milling CAM application (Tauri v2 + Rust + Vue 3 + Three.js). It takes STEP geometry and produces Centroid CNC12 G-code. Lathe turning is deferred.

## Sources of truth
* `Project Specification.md` is the current spec. Check it before designing anything. Its Section 13 lists open decisions (OD-*) and decided items (D-*). Do not contradict a decided item without asking.
* `History.md` is the session log. Its top section describes the entry format.
* `archive/` holds the superseded Fusion-era design. Read it for reference only. Do not build from it.
* `Scrapbook/` is local to the owner's Mac and is not in the repository (git-ignored, untracked since commit `5736c5f`). It holds reference samples and the UI mockup, the M1b port source. They are not compiled or wired in.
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

## Owner's libraries and test runs (owner decision, 2026-12-17)
* While testing or building in the app, create whatever the work needs without asking: tools, machines, workholding (vises, clamps), fixtures, setups and test projects. Keep them. Do not remove them afterwards.
* Say what was created in the final report or History entry so the owner can see it.
* This license covers creating records only. Deleting or overwriting existing records or files still needs confirmation first.
* Do not save test projects into `testdata/` or commit them unless asked.

## Licensing & Dependency Rules

- **Project License:** This application is licensed under `MIT`.
- **Allowed Dependency Licenses:** Only add dependencies licensed under `MIT`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `Unicode-3.0`, `MPL-2.0`, `MIT-0`, `CC0-1.0` (owner decision, 2026-12-17), or `LGPL-2.1-only` (with `OCCT-exception-1.0` for Cadrum/OpenCASCADE).
- **Dual-Licensed Crates:** Dual-licensed crates (`MIT OR Apache-2.0`) are allowed; always elect the `MIT` option.
- **Forbidden Licenses:** Do **not** add crates licensed solely under `Apache-2.0`, `GPL-*`, `AGPL-*`, or `LGPL-3.0` to the main binary. `Apache-2.0`-only is strictly incompatible with `LGPL-2.1-only` (OCCT) when linked into the same binary.
- **Verification:** Before introducing any new crate, verify its SPDX license expression on `crates.io` or `Cargo.toml`. If a needed crate is `Apache-2.0`-only, find an `MIT`/`BSD` alternative or isolate it in a separate helper process rather than linking it into the main binary.
- **Exception: Tauri's window runtime (owner decision, 2026-12-17).** `tao` (Apache-2.0 only) and `dpi` (Apache-2.0 AND MIT) are allowed in the main binary. They are Tauri's own window runtime, pulled in through `tauri-runtime-wry` and `muda`, and cannot be replaced without replacing Tauri. The project publishes source only, so no combined binary is distributed. This exception covers only these crates. Any other `Apache-2.0`-only crate still needs the rules above. If the project ever distributes binaries, this exception must be reviewed first.

