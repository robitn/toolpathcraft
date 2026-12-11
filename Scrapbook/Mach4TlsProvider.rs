/**
 * A tool sync provider for interacting with Centroid CNC controllers.
 * To be reviewed and improved, as the Centroid tool library format is not well documented.
 * A possible future feature, to be reviewed.
 */

pub struct Mach4TlsProvider {
    pub path: std::path::PathBuf,
    pub units: Units,
}

impl ToolSyncProvider for Mach4TlsProvider {
    fn provider_id(&self) -> &'static str {
        "mach4_tls"
    }

    fn pull_tools(&self) -> Result<ToolLibraryDoc, ToolSyncError> {
        let content = std::fs::read_to_string(&self.path)?;
        let mut tools = Vec::new();
        let mut current: Option<ToolEntry> = None;

        for (idx, raw_line) in content.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }

            if line.starts_with("[Tool") && line.ends_with(']') {
                if let Some(prev) = current.take() {
                    tools.push(prev);
                }
                let num_str = &line[5..line.len() - 1];
                let tool_num: u32 = num_str.parse().map_err(|_| ToolSyncError::Parse {
                    line: idx + 1,
                    message: format!("Invalid section header '{line}'"),
                })?;
                current = Some(ToolEntry {
                    tool_number: tool_num,
                    pocket_number: tool_num,
                    description: String::new(),
                    category: ToolCategory::Milling,
                    offsets: ControllerOffsets {
                        length_offset_num: tool_num,
                        diameter_offset_num: tool_num,
                        ..Default::default()
                    },
                    geometry: None,
                    default_cutting_data: None,
                });
            } else if let (Some(tool), Some((k, v))) = (current.as_mut(), line.split_once('=')) {
                let key = k.trim();
                let val = v.trim();
                match key {
                    "Desc" => tool.description = val.to_string(),
                    "Pocket" => tool.pocket_number = val.parse().unwrap_or(tool.tool_number),
                    "Height" => tool.offsets.height_offset = val.parse().unwrap_or(0.0),
                    "HeightWear" => tool.offsets.height_wear = val.parse().unwrap_or(0.0),
                    "Dia" => tool.offsets.diameter = val.parse().unwrap_or(0.0),
                    "DiaWear" => tool.offsets.diameter_wear = val.parse().unwrap_or(0.0),
                    _ => {}
                }
            }
        }
        if let Some(last) = current {
            tools.push(last);
        }

        Ok(ToolLibraryDoc {
            schema_version: "1.0.0".into(),
            machine_profile: "Mach4".into(),
            units: self.units,
            synced_at: chrono::Utc::now().to_rfc3339(),
            source: SyncSourceMeta {
                controller: "mach4_tls".into(),
                endpoint: self.path.display().to_string(),
            },
            tools,
        })
    }

    fn push_tools(&self, doc: &ToolLibraryDoc) -> Result<(), ToolSyncError> {
        let mut out = String::new();
        for t in &doc.tools {
            out.push_str(&format!("[Tool{}]\n", t.tool_number));
            out.push_str(&format!("Desc={}\n", t.description));
            out.push_str(&format!("Pocket={}\n", t.pocket_number));
            out.push_str(&format!("Height={:.4}\n", t.offsets.height_offset));
            out.push_str(&format!("HeightWear={:.4}\n", t.offsets.height_wear));
            out.push_str(&format!("Dia={:.4}\n", t.offsets.diameter));
            out.push_str(&format!("DiaWear={:.4}\n\n", t.offsets.diameter_wear));
        }
        std::fs::write(&self.path, out)?;
        Ok(())
    }
}
