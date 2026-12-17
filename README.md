# ToolpathCraft

ToolpathCraft is a standalone CAM application for 2.5D and 3+1 milling. It is being built with Tauri v2, Rust, Vue 3, TypeScript, and Three.js.

The application imports STEP geometry (AP214 and AP242), plans milling operations, produces Centroid CNC12 G-code through a Rhai post-processing engine, and previews generated toolpaths. Lathe turning and threading are deferred.

> **Current status:** M1 implementation is in progress. The running development UI currently loads the F1 test project, renders its toolpath, and displays G-code and fixture checks. The full M1 workflow is not yet complete.

## Features

### Planned and in progress

- STEP import for AP214 and AP242 models
- Setup, stock, tool, and operation data
- Contour, pocket, and drilling strategies
- Centroid CNC12 G-code output
- Three.js toolpath and stock visualization
- Tool library and machine profile managers
- Undo/redo
- `.tpc` project containers
- Local MCP automation after M1

### Implemented foundations

- Tauri v2 desktop shell
- Rust workspace for geometry, core planning, and post-processing
- Rhai-based post engine with the Centroid CNC12 dialect
- F1 toolpath planning and G-code preview
- Golden F1 G-code test
- STEP loading and tessellation through the `cadrum` OCCT binding
- User profile, tool-library, settings, and window-state support

## Repository layout

```text
.
├── Project Specification.md   # Current engineering specification
├── History.md                 # Engineering session history
├── Scrapbook/                 # UI drafts and reference materials
└── tpc/                       # Tauri application and Rust workspace
    ├── crates/
    │   ├── tpc-core/          # Project, IR, strategies, and planning
    │   ├── tpc-geom/          # STEP ingest and geometry operations
    │   └── tpc-post/          # Rhai posting and G-code generation
    ├── src/                   # Vue 3 frontend
    ├── src-tauri/             # Rust Tauri application
    └── testdata/              # M0 and M1 fixture files
```

The current specification is [Project Specification.md](./Project%20Specification.md). UI and reference files in `Scrapbook/` are not compiled application code.

## Prerequisites

- Rust toolchain with Cargo
- Node.js and npm
- Tauri v2 platform prerequisites
- macOS Xcode command-line tools for the current macOS build

An internet connection may be required on the first build because dependencies and the OCCT build support must be downloaded.

## Development

The Tauri application is under `tpc/`.

```bash
cd tpc
npm install
npm run tauri dev
```

Run the frontend build and type check:

```bash
cd tpc
npm run build
```

Run the Rust workspace tests:

```bash
cd tpc
cargo test --workspace
```

## F1 Golden Test

The F1 fixture validates a contour and drill plan against a known Centroid CNC12 G-code output.

```bash
cd tpc
cargo test -p tpc-post --test golden_f1
```

Fixture files are located in `tpc/testdata/f1/`. The expected output is in `F1-golden.nc`.

## Milestones

| Milestone | Scope | Status |
| --- | --- | --- |
| M0 | STEP feasibility, Tauri scaffold, and F1 golden fixture | Complete |
| M1 | Stage 1 milling workflow and `.tpc` container | In progress |
| M1.5 | Local MCP server | Scheduled after M1 |
| M2 | Stock model, collision checks, and simulation | Planned |
| M3 | 3+1 indexed milling | Planned |
| M4 | 4th-axis cylindrical wrapping | Planned |

The current milestone and exit criteria are recorded in [Project Specification.md](./Project%20Specification.md), under Implementation Milestones.

## License

ToolpathCraft is released under the [MIT License](./LICENSE). You may use, copy, change, and share the code, including in your own projects, as long as you keep the copyright notice and license text. The software comes with no warranty.

## Building from source

ToolpathCraft is published as source code only. There are no prebuilt downloads or installers. To run it, build it yourself by following [Development](#development). The build downloads third-party packages, and each one is under its own license.