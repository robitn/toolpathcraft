# ToolpathCraft and Claude: a plain guide

## What is this?

ToolpathCraft is a program that turns a 3D part into instructions for a milling machine.
Those instructions are called G-code.

Claude can now use ToolpathCraft too. Think of it like giving Claude a set of tools,
like a helper with its own workbench:

- Claude can open a part.
- Claude can add a setup (the way the part sits in the machine).
- Claude can add a pocket, a contour, or drill holes.
- Claude can pick the cutting tool and the material.
- Claude can make the G-code file.

Everything Claude does here is the same as if you clicked it yourself in the app.

## How does Claude talk to the program?

Claude starts the program in the background and talks to it through a quiet pipe.
Messages go in one way and answers come back the other way.

There is no address, no port, and no internet. Nothing else on your computer can reach it.

## Is it already set up?

Yes. It was added to Claude Code for this project:

```
claude mcp add toolpathcraft -- /Users/timber/Developer/toolpathcraft/tpc/target/debug/tpc-app --mcp
```

To check it, run `claude mcp list`. You should see `toolpathcraft` marked as connected.

## How do I use it?

Open Claude Code in the ToolpathCraft folder and ask in plain words. For example:

> "Open the part at /Users/timber/Developer/TPC_SandBucket/part.step, add a pocket, pick a tool,
> post the G-code to /Users/timber/Developer/TPC_SandBucket/part.nc, and save the project as
> /Users/timber/Developer/TPC_SandBucket/part.tpc."

Claude will pick the right tools and do the steps in order.

## What tools can Claude use?

| Tool | What it does in plain words |
|---|---|
| `state` | Shows what is open right now. Changes nothing. |
| `import_step` | Opens a STEP part file as a new project. |
| `open_project` | Opens a saved project file (`.tpc`). |
| `save_project_as` | Saves the project to a new `.tpc` file. |
| `add_setup` | Adds a setup. It starts at the top middle of the part. |
| `add_operation` | Adds a cut, such as `pocket.contour_parallel`, `contour` or `drill.cycle`. |
| `set_geometry` | Says where the cut goes: the outline, any islands, the floor height, or drill spots. |
| `set_parameter` | Changes one setting of a cut, such as a feed or a depth. |
| `list_tools` | Lists the tools you own, with their materials and speeds. Changes nothing. |
| `machine_limits` | Shows the machine's top spindle speed and top feed. Changes nothing. |
| `set_operation_tool` | Picks the tool and material for a cut. The speeds are worked out for you. |
| `preview_model_update` | Checks what would change if the part changed. Changes nothing. |
| `post` | Writes the G-code file. |

## Safety rules (the program keeps these for you)

- A file name must be a full path, like `/Users/...`. Short names are refused.
- The G-code file must end in `.nc`, `.gcode` or `.tap`.
- The project file must end in `.tpc`.
- If a file already exists, nothing is replaced unless the request says `overwrite: true`.
- Links to files are refused.

## Speeds and feeds

The spindle is how fast the cutter spins. The feed is how fast it moves through the material.
You don't have to work them out. The program does it from three things:

1. The **material** (a preset on the tool), which gives the cutting speed and the chip load.
2. The **tool**, which gives its size and number of flutes.
3. The **machine limits**, which cap both numbers.

The spindle limit is 3000 rpm (the real machine). The feed limit is still a placeholder.

## Troubleshooting

- **Claude says it can't reach toolpathcraft:** run `claude mcp list`. If it's not connected,
  check that the program exists at the path above. Build it with `cargo build -p tpc-app`
  in the `tpc` folder.
- **A tool says "exists":** the file is already there. Ask Claude to use a new name,
  or to overwrite it on purpose.
- **A cut is refused:** the message says why. Usually a tool is the wrong kind (a drill on a pocket),
  or the cut has no outline yet.
- **Something is wrong with the app window:** the MCP program does not open a window. It works
  without the app running. Open the saved `.tpc` file in the app to look at it.

## Removing it

```
claude mcp remove toolpathcraft
```

## For the curious

The program is the same app binary, started with `--mcp`. It speaks a standard language
called MCP over a pipe. Its code is in `tpc/src-tauri/src/mcp.rs`.
