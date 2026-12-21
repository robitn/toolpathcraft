//! MCP server (spec 9.4, M1.5, D-86). A local server that speaks the Model Context Protocol over
//! stdio, JSON-RPC 2.0 with one message per line. It is the app binary started with `--mcp`: no
//! window opens, and the same command layer as the UI does the work (`project_commands`), so a
//! program posted here is the program the UI posts for the same project.
//!
//! Tools (M1.5): open a project or import a STEP, save as, add a setup or an operation, set its
//! geometry and parameters, preview a model update, and post. Errors from a tool come back as a
//! tool result with `isError: true`; protocol errors are JSON-RPC errors.

use serde_json::{json, Map, Value};
use std::io::{BufRead, Write};
use std::path::Path;
use tpc_core::project::{DrillPoint, Geometry, Loop, PickKind};
use tpc_core::tool::{Tool, ToolKind};
use tpc_core::session::Session;
use tpc_core::userdir::{ensure_user_dir, load_profile, user_dir, DEFAULT_PROFILE_ID};

use crate::project_commands::{
    add_operation_in, add_setup_in, import_in, machine_limits_in, open_in, post_in, preview_update_in, save_as_in,
    set_geometry_in, set_operation_tool_in, set_parameter_in, state_in, user_folder_data, write_program,
};

/// The protocol version this server answers when the client does not name one.
const DEFAULT_PROTOCOL: &str = "2024-11-05";

/// Run the server on stdin and stdout until stdin closes.
pub fn run_stdio() -> Result<(), String> {
    ensure_user_dir(&user_dir()?)?;
    let mut server = Server::new();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = server.handle_line(&line) {
            writeln!(out, "{reply}").map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// The server's state: one open project, as the UI has. Each tool works on it.
pub struct Server {
    slot: Option<Session>,
}

impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

impl Server {
    pub fn new() -> Self {
        Server { slot: None }
    }

    /// One line in, one line out. A notification gives no line.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        match serde_json::from_str::<Value>(line) {
            Ok(msg) => self.handle(&msg).map(|v| v.to_string()),
            Err(e) => Some(rpc_error(Value::Null, -32700, &format!("parse error: {e}")).to_string()),
        }
    }

    /// One message in. `None` for a notification (no `id`), which takes no reply.
    pub fn handle(&mut self, msg: &Value) -> Option<Value> {
        let id = msg.get("id")?.clone();
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let result = match method {
            "initialize" => initialize_result(&params),
            "ping" => json!({}),
            "tools/list" => json!({ "tools": tool_list() }),
            "tools/call" => self.call_tool(&params),
            _ => return Some(rpc_error(id, -32601, &format!("method not found: {method}"))),
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    /// A tool call. Its failures are tool results with `isError`, not protocol errors.
    fn call_tool(&mut self, params: &Value) -> Value {
        let name = params.get("name").and_then(Value::as_str).unwrap_or("");
        let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
        match self.run_tool(name, &args) {
            Ok(value) => tool_result(&value, false),
            Err(message) => tool_result(&json!({ "error": message }), true),
        }
    }

    fn run_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "state" => Ok(to_json(&state_in(&self.slot))),
            "open_project" => {
                let path = str_arg(args, "path")?;
                Ok(to_json(&open_in(&mut self.slot, Path::new(&path))?))
            }
            "import_step" => {
                let path = str_arg(args, "path")?;
                let step = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
                let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let profile = load_profile(&user_dir()?, DEFAULT_PROFILE_ID)?;
                Ok(to_json(&import_in(&mut self.slot, &step, &name, DEFAULT_PROFILE_ID, &profile)?))
            }
            "save_project_as" => {
                let path = output_path(args, "path", &["tpc"])?;
                Ok(to_json(&save_as_in(&mut self.slot, Path::new(&path))?))
            }
            "add_setup" => {
                let (id, summary) = add_setup_in(&mut self.slot)?;
                Ok(json!({ "setupId": id, "project": to_json(&summary) }))
            }
            "add_operation" => {
                let strategy = str_arg(args, "strategy")?;
                let setup = opt_str_arg(args, "setupId")?;
                let (user, library) = user_folder_data()?;
                let (id, summary) = add_operation_in(&mut self.slot, &strategy, setup.as_deref(), &user, &library)?;
                Ok(json!({ "operationId": id, "project": to_json(&summary) }))
            }
            "list_tools" => {
                let (_, library) = user_folder_data()?;
                Ok(json!({ "tools": tools_json(&library) }))
            }
            "machine_limits" => machine_limits_in(&self.slot),
            "set_operation_tool" => {
                let op = str_arg(args, "operationId")?;
                let tool = str_arg(args, "toolId")?;
                let preset = opt_str_arg(args, "presetId")?;
                let (user, library) = user_folder_data()?;
                set_operation_tool_in(&mut self.slot, &op, &tool, preset, &user, &library)
            }
            "set_geometry" => {
                let op = str_arg(args, "operationId")?;
                let geometry = geometry_arg(args)?;
                Ok(to_json(&set_geometry_in(&mut self.slot, &op, geometry)?))
            }
            "set_parameter" => {
                let op = str_arg(args, "operationId")?;
                let key = str_arg(args, "key")?;
                let value = args.get("value").cloned().ok_or("value is required")?;
                Ok(to_json(&set_parameter_in(&mut self.slot, &op, &key, value)?))
            }
            "preview_model_update" => {
                let path = str_arg(args, "path")?;
                let step = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
                Ok(to_json(&preview_update_in(&self.slot, &step)?))
            }
            "post" => {
                let program = output_path(args, "programPath", &["nc", "gcode", "tap"])?;
                let proceed = args.get("proceed").and_then(Value::as_bool).unwrap_or(false);
                let (text, summary) = post_in(&mut self.slot, proceed)?;
                write_program(program.clone(), text.clone())?;
                Ok(json!({ "programPath": program, "lines": text.lines().count(), "project": to_json(&summary) }))
            }
            other => Err(format!("unknown tool: {other}")),
        }
    }
}

fn initialize_result(params: &Value) -> Value {
    let version = params.get("protocolVersion").and_then(Value::as_str).unwrap_or(DEFAULT_PROTOCOL);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "toolpathcraft", "version": env!("CARGO_PKG_VERSION") },
    })
}

fn tool_result(value: &Value, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": value.to_string() }],
        "isError": is_error,
    })
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn to_json<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

fn str_arg(args: &Value, key: &str) -> Result<String, String> {
    args.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("{key} is required (a string)"))
}

/// A path a tool may write (spec 9.1, D-86). It must be absolute, with no `..` and no symlink as its
/// target, and end in one of `extensions`. An existing file is refused unless the call sets
/// `overwrite` to true. A check on the path only: the client is the owner's own tool, and the
/// reads (`open_project`, `import_step`) are not limited.
fn output_path(args: &Value, key: &str, extensions: &[&str]) -> Result<String, String> {
    let path = str_arg(args, key)?;
    let p = Path::new(&path);
    if !p.is_absolute() {
        return Err(format!("{key} must be an absolute path"));
    }
    if p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(format!("{key} must not contain .."));
    }
    let ext = p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    if !extensions.contains(&ext.as_str()) {
        return Err(format!("{key} must end in .{}", extensions.join(" or .")));
    }
    if p.is_symlink() {
        return Err(format!("{path} is a symbolic link: refused"));
    }
    let overwrite = args.get("overwrite").and_then(Value::as_bool).unwrap_or(false);
    if p.exists() && !overwrite {
        return Err(format!("{path} exists: set overwrite to true to replace it"));
    }
    Ok(path)
}

fn opt_str_arg(args: &Value, key: &str) -> Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_str().map(|s| Some(s.to_string())).ok_or_else(|| format!("{key} must be a string")),
    }
}

fn num(v: &Value, what: &str) -> Result<f64, String> {
    v.as_f64().filter(|n| n.is_finite()).ok_or_else(|| format!("{what} must be a finite number"))
}

fn point3(v: &Value, what: &str) -> Result<[f64; 3], String> {
    let a = v.as_array().filter(|a| a.len() == 3).ok_or_else(|| format!("{what} must be [x, y, bulge]"))?;
    Ok([num(&a[0], what)?, num(&a[1], what)?, num(&a[2], what)?])
}

fn loop_arg(v: &Value, what: &str) -> Result<Loop, String> {
    let points = v.as_array().ok_or_else(|| format!("{what} must be a list of [x, y, bulge] vertices"))?;
    let vertices = points.iter().map(|p| point3(p, what)).collect::<Result<Vec<_>, _>>()?;
    Ok(Loop { vertices, extra: Map::new() })
}

/// The geometry a client sets (D-81 shape, as the UI's picks store it). `outline` and `islands`
/// are loops of `[x, y, bulge]` vertices (spec 4.5): the bulge is `tan(θ/4)` for the arc from this
/// vertex to the next (0 for a straight edge, at most 1, so at most 180° a segment). `bottom` is the
/// floor's model Z, and `points` are drill positions `[x, y]`. Any part left out is cleared.
fn geometry_arg(args: &Value) -> Result<Geometry, String> {
    let outline = match args.get("outline") {
        None | Some(Value::Null) => None,
        Some(v) => Some(loop_arg(v, "outline")?),
    };
    let islands = match args.get("islands") {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => v
            .as_array()
            .ok_or("islands must be a list of loops")?
            .iter()
            .map(|l| loop_arg(l, "island"))
            .collect::<Result<Vec<_>, _>>()?,
    };
    let points = match args.get("points") {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => v
            .as_array()
            .ok_or("points must be a list of [x, y] (or [x, y, radius] for a bore)")?
            .iter()
            .map(|p| {
                let a = p.as_array().filter(|a| a.len() == 2 || a.len() == 3).ok_or("each point must be [x, y], or [x, y, radius] for a bore")?;
                let radius = a.get(2).map(|r| num(r, "radius")).transpose()?;
                Ok(DrillPoint { x: num(&a[0], "x")?, y: num(&a[1], "y")?, radius, extra: Map::new() })
            })
            .collect::<Result<Vec<_>, String>>()?,
    };
    let bottom = match args.get("bottom") {
        None | Some(Value::Null) => None,
        Some(v) => Some(num(v, "bottom")?),
    };
    // The pick keys match the UI's picks (D-88): a contour's `pick`, the island tops parallel to the
    // islands, and `outlineOpen` for a floor pick whose outline has no wall (spec 4.5, D-89).
    let pick = match args.get("pick") {
        None | Some(Value::Null) => None,
        Some(v) => Some(match v.as_str() {
            Some("edge") => PickKind::Edge,
            Some("floor") => PickKind::Floor,
            _ => return Err("pick must be \"edge\" or \"floor\"".into()),
        }),
    };
    let island_tops = match args.get("islandTops") {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => v
            .as_array()
            .ok_or("islandTops must be a list of Z values, one per island")?
            .iter()
            .map(|z| num(z, "islandTops"))
            .collect::<Result<Vec<_>, _>>()?,
    };
    if !island_tops.is_empty() && island_tops.len() != islands.len() {
        return Err(format!("islandTops must have one Z per island: {} tops for {} islands", island_tops.len(), islands.len()));
    }
    let outline_open = match args.get("outlineOpen") {
        None | Some(Value::Null) => false,
        Some(v) => v.as_bool().ok_or("outlineOpen must be true or false")?,
    };
    Ok(Geometry { outline, islands, points, bottom, pick, island_tops, outline_open, face_name: None, extra: Map::new() })
}

/// The tool library as a client chooses from it: each tool's id, kind, size and presets (a preset
/// holds the material, the surface speed in m/min and the chip load in mm per tooth).
fn tools_json(library: &[Tool]) -> Value {
    Value::Array(
        library
            .iter()
            .map(|t| {
                json!({
                    "id": t.id,
                    "number": t.number,
                    "name": t.name,
                    "kind": to_json(&t.kind),
                    "isDrill": t.kind == ToolKind::Drill,
                    "diameter": t.diameter,
                    "flutes": t.flutes,
                    "presets": to_json(&t.presets),
                })
            })
            .collect(),
    )
}

fn tool_list() -> Value {
    let op = json!({ "type": "string", "description": "The operation id, such as OP01." });
    json!([
        tool("state", "The open project's summary: setups, operations, model. Nothing is changed.", json!({})),
        tool("open_project", "Open a .tpc project file. Refused if the open project has unsaved edits.",
            json!({ "path": { "type": "string" } })),
        tool("import_step", "Import a STEP file as a new project (or into an empty project, keeping its setups). Uses the default machine.",
            json!({ "path": { "type": "string" } })),
        tool("save_project_as", "Save the open project to an absolute .tpc path, which the UI can open. An existing file is refused unless overwrite is true.",
            json!({ "path": { "type": "string" }, "overwrite": { "type": "boolean" } })),
        tool("add_setup", "Add a setup. It is named Setup n, takes the first free WCS slot, and starts at the stock top centre.", json!({})),
        tool("add_operation", "Add an operation of a strategy, such as pocket.contour_parallel, contour or drill.cycle, to a setup (the first setup by default). Its geometry is set with set_geometry.",
            json!({ "strategy": { "type": "string" }, "setupId": { "type": "string" } })),
        tool("list_tools", "The user's tool library: each tool's id, kind, isDrill, diameter, flutes and presets. A preset holds the material, the surface speed (m/min) and the chip load (mm per tooth). Nothing is changed.", json!({})),
        tool("machine_limits", "The project's machine limits: maxSpindleRpm and maxFeedMmMin (null when the machine sets none). Nothing is changed.", json!({})),
        tool("set_operation_tool", "Choose an operation's tool and preset. The tool must fit: a drill for drill.cycle, a mill otherwise. presetId is one of the tool's presets, or \"\" for the Default preset; left out, the operation keeps its choice. Returns the linked spindleRpm, feedXY and feedZ: spindle is the surface speed over pi times the diameter, capped at the machine maximum; feedXY is the chip load times the flutes times the spindle, capped at the machine feed maximum; feedZ is one third of feedXY.",
            json!({ "operationId": op, "toolId": { "type": "string" }, "presetId": { "type": "string" } })),
        tool("set_geometry", "Set an operation's geometry: outline and islands as loops of [x, y, bulge] vertices (bulge 0 for a straight edge, tan of a quarter of the arc's sweep to the next vertex, at most 180 degrees a segment), bottom as the floor's model Z, or drill points as [x, y]. A contour may say pick \"edge\" (outside profile) or \"floor\" (clear inside the outline); islandTops gives each island's top Z, one per island; outlineOpen true means no wall stands on a floor pick's outline, so the clear runs to the stock edge. Parts left out are cleared.",
            json!({ "operationId": op, "outline": { "type": "array" }, "islands": { "type": "array" },
                    "points": { "type": "array" }, "bottom": { "type": "number" } })),
        tool("set_parameter", "Set one parameter of an operation, such as feedXY or stepdown. The value is a number, string or object, as the parameter declares it.",
            json!({ "operationId": op, "key": { "type": "string" }, "value": {} })),
        tool("preview_model_update", "Preview a STEP file as the new model: the frame shift and each operation's checks. Nothing is changed.",
            json!({ "path": { "type": "string" } })),
        tool("post", "Post the open project to an absolute .nc, .gcode or .tap file. The checks run first, and a refusal writes nothing unless proceed is true. An existing file is refused unless overwrite is true.",
            json!({ "programPath": { "type": "string" }, "proceed": { "type": "boolean" }, "overwrite": { "type": "boolean" } })),
    ])
}

fn tool(name: &str, description: &str, properties: Value) -> Value {
    let required: Vec<String> = match name {
        "state" | "add_setup" => Vec::new(),
        "add_operation" => vec!["strategy".into()],
        "list_tools" | "machine_limits" => Vec::new(),
        "set_operation_tool" => vec!["operationId".into(), "toolId".into()],
        "set_geometry" => vec!["operationId".into()],
        "set_parameter" => vec!["operationId".into(), "key".into(), "value".into()],
        "post" => vec!["programPath".into()],
        _ => properties.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default(),
    };
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_geometry_keeps_the_floor_pick_its_island_tops_and_its_open_outline() {
        // D-89: a client that sends a floor pick keeps the pick, the tops and the open outline.
        let args = json!({
            "outline": [[30.0, -20.0, 0.0], [-30.0, -20.0, 0.0], [-30.0, 20.0, 0.0], [30.0, 20.0, 0.0]],
            "islands": [[[5.0, -5.0, 0.0], [-5.0, -5.0, 0.0], [-5.0, 5.0, 0.0], [5.0, 5.0, 0.0]]],
            "bottom": -4.0,
            "pick": "floor",
            "islandTops": [0.0],
            "outlineOpen": true
        });
        let g = geometry_arg(&args).unwrap();
        assert_eq!(g.pick, Some(PickKind::Floor));
        assert_eq!(g.island_tops, vec![0.0]);
        assert!(g.outline_open);
        // Left out, the same keys read as before: no pick, no tops, a walled outline.
        let plain = geometry_arg(&json!({ "bottom": -4.0 })).unwrap();
        assert!(plain.pick.is_none() && plain.island_tops.is_empty() && !plain.outline_open);
        assert!(geometry_arg(&json!({ "pick": "face" })).unwrap_err().contains("pick must be"));
        let one_top_two_islands = json!({
            "islands": [[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]], [[2.0, 0.0, 0.0], [3.0, 0.0, 0.0], [3.0, 1.0, 0.0]]],
            "islandTops": [0.0]
        });
        assert!(geometry_arg(&one_top_two_islands).unwrap_err().contains("one Z per island"));
    }

    fn f1_step() -> String {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata/f1/f1-fusion.step").display().to_string()
    }

    /// A tool call as a client sends it, and its parsed result.
    fn call(server: &mut Server, id: u64, name: &str, args: Value) -> Value {
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": args } });
        let reply = server.handle(&msg).expect("a call gets a reply");
        let result = &reply["result"];
        let text = result["content"][0]["text"].as_str().expect("text content");
        let value: Value = serde_json::from_str(text).expect("JSON text");
        assert_eq!(result["isError"], json!(false), "{name} failed: {value}");
        value
    }

    fn scratch(name: &str) -> String {
        std::env::temp_dir().join(format!("tpc-mcp-{}-{name}", std::process::id())).display().to_string()
    }

    /// The F1 pocket on the F1 model, set the way a client sets it: the outline in model
    /// coordinates (straight edges, bulge 0), the island as a circle of radius 3 in three 120°
    /// arcs (bulge tan(30°)), and the floor at Z -4 (D-81).
    fn pocket_args(op: &str) -> Value {
        let r = 3.0_f64;
        let bulge = (std::f64::consts::PI / 6.0).tan();
        let island: Vec<Value> = (0..3)
            .map(|k| {
                let a = (k as f64) * std::f64::consts::TAU / 3.0;
                json!([r * a.cos(), r * a.sin(), bulge])
            })
            .collect();
        json!({
            "operationId": op,
            "outline": [[15, -10, 0], [15, 10, 0], [-15, 10, 0], [-15, -10, 0]],
            "islands": [island],
            "bottom": -4,
        })
    }

    #[test]
    fn a_pocket_built_and_posted_over_mcp_matches_the_same_project_opened_in_the_ui() {
        let mut server = Server::new();
        call(&mut server, 1, "import_step", json!({ "path": f1_step() }));
        let added = call(&mut server, 2, "add_operation", json!({ "strategy": "pocket.contour_parallel" }));
        let op = added["operationId"].as_str().expect("an operation id").to_string();
        call(&mut server, 3, "set_geometry", pocket_args(&op));
        let project = scratch("pocket.tpc");
        let program = scratch("pocket.nc");
        call(&mut server, 4, "save_project_as", json!({ "path": project }));
        let posted = call(&mut server, 5, "post", json!({ "programPath": program }));
        assert!(posted["lines"].as_u64().unwrap_or(0) > 10, "a program was written: {posted}");
        let over_mcp = std::fs::read_to_string(&program).expect("the program file");

        // The UI path: open the saved project in a fresh session and post it.
        let mut ui: Option<Session> = None;
        open_in(&mut ui, Path::new(&project)).expect("the project opens");
        let (in_ui, _) = post_in(&mut ui, false).expect("the UI posts");
        assert_eq!(over_mcp, in_ui, "the MCP program is the UI program for the same project");
        assert!(over_mcp.contains("G1"), "the pocket cuts");

        let _ = std::fs::remove_file(&project);
        let _ = std::fs::remove_file(&program);
    }

    #[test]
    fn a_refused_post_writes_nothing_and_reports_as_a_tool_error() {
        let mut server = Server::new();
        call(&mut server, 1, "import_step", json!({ "path": f1_step() }));
        call(&mut server, 2, "add_operation", json!({ "strategy": "pocket.contour_parallel" }));
        let program = scratch("refused.nc");
        let msg = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": "post", "arguments": { "programPath": program } } });
        let reply = server.handle(&msg).expect("a reply");
        assert_eq!(reply["result"]["isError"], json!(true), "an operation with no geometry is refused");
        assert!(!Path::new(&program).exists(), "nothing is written");
    }

    #[test]
    fn an_output_path_is_absolute_has_a_known_extension_and_is_not_overwritten_by_default() {
        let mut server = Server::new();
        call(&mut server, 1, "import_step", json!({ "path": f1_step() }));
        call(&mut server, 2, "add_operation", json!({ "strategy": "pocket.contour_parallel" }));
        let op = json!({ "operationId": "OP01", "outline": [[15, -10, 0], [15, 10, 0], [-15, 10, 0], [-15, -10, 0]],
            "bottom": -4 });
        call(&mut server, 3, "set_geometry", op);
        let refused = |server: &mut Server, id: u64, name: &str, args: Value| {
            let msg = json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": args } });
            let reply = server.handle(&msg).expect("a reply");
            assert_eq!(reply["result"]["isError"], json!(true), "{name} {args} should be refused");
            reply["result"]["content"][0]["text"].as_str().unwrap().to_string()
        };
        let program = scratch("guard.nc");
        assert!(refused(&mut server, 4, "post", json!({ "programPath": "relative.nc" })).contains("absolute"));
        assert!(refused(&mut server, 5, "post", json!({ "programPath": scratch("../escape.nc") })).contains(".."));
        assert!(refused(&mut server, 6, "post", json!({ "programPath": scratch("guard.txt") })).contains(".nc"));
        assert!(refused(&mut server, 7, "save_project_as", json!({ "path": scratch("guard.nc") })).contains(".tpc"));
        call(&mut server, 8, "post", json!({ "programPath": program }));
        assert!(refused(&mut server, 9, "post", json!({ "programPath": program })).contains("overwrite"));
        call(&mut server, 10, "post", json!({ "programPath": program, "overwrite": true }));
        let _ = std::fs::remove_file(&program);
    }

    #[test]
    fn a_mill_is_set_on_an_operation_with_its_speeds_capped_by_the_machine() {
        let mut server = Server::new();
        call(&mut server, 1, "import_step", json!({ "path": f1_step() }));
        let added = call(&mut server, 2, "add_operation", json!({ "strategy": "pocket.contour_parallel" }));
        let op = added["operationId"].as_str().unwrap().to_string();
        let listed = call(&mut server, 3, "list_tools", json!({}));
        let tools = listed["tools"].as_array().expect("tools");
        let mill = tools.iter().find(|t| t["isDrill"] == json!(false)).expect("a mill in the library");
        let limits = call(&mut server, 4, "machine_limits", json!({}));
        assert!(limits.get("maxSpindleRpm").is_some() && limits.get("maxFeedMmMin").is_some());
        let cut = call(&mut server, 5, "set_operation_tool", json!({ "operationId": op, "toolId": mill["id"] }));
        assert_eq!(cut["toolId"], mill["id"]);
        let rpm = cut["spindleRpm"].as_f64().expect("a spindle speed");
        assert!(rpm > 0.0);
        if let Some(max) = limits["maxSpindleRpm"].as_f64() {
            assert!(rpm <= max, "the spindle is capped at the machine maximum");
        }
        assert!(cut["feedXY"].as_f64().expect("a feed") > 0.0);
    }

    #[test]
    fn a_drill_cannot_be_set_on_a_pocket_over_mcp() {
        let mut server = Server::new();
        call(&mut server, 1, "import_step", json!({ "path": f1_step() }));
        let added = call(&mut server, 2, "add_operation", json!({ "strategy": "pocket.contour_parallel" }));
        let op = added["operationId"].as_str().unwrap().to_string();
        let listed = call(&mut server, 3, "list_tools", json!({}));
        if let Some(drill) = listed["tools"].as_array().unwrap().iter().find(|t| t["isDrill"] == json!(true)) {
            let msg = json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call",
                "params": { "name": "set_operation_tool", "arguments": { "operationId": op, "toolId": drill["id"] } } });
            let reply = server.handle(&msg).expect("a reply");
            assert_eq!(reply["result"]["isError"], json!(true), "a drill does not cut a pocket");
        }
    }

    #[test]
    fn protocol_messages_are_answered_and_notifications_are_not() {
        let mut server = Server::new();
        let init = server
            .handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }))
            .expect("initialize is answered");
        assert_eq!(init["result"]["protocolVersion"], json!("2025-06-18"));
        assert!(init["result"]["capabilities"]["tools"].is_object());
        assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        let list = server.handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).expect("listed");
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"post") && names.contains(&"set_geometry") && names.contains(&"import_step"));
        let unknown = server.handle(&json!({ "jsonrpc": "2.0", "id": 3, "method": "nope" })).expect("error reply");
        assert_eq!(unknown["error"]["code"], json!(-32601));
        let bad = server.handle_line("{not json").expect("parse error reply");
        assert!(bad.contains("-32700"));
    }
}
