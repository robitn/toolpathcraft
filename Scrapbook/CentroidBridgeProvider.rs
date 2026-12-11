/**
 * A tool sync provider for interacting with Centroid CNC controllers.
 * To be reviewed and improved, as the Centroid tool library format is not well documented.
 * A possible future feature, to be reviewed.
 */

pub struct CentroidBridgeProvider {
    pub machine_profile: String,
    pub units: Units,
    pub snapshot_path: std::path::PathBuf,
}

#[derive(Debug, Deserialize)]
struct CentroidRawTool {
    tool_num: u32,
    bin_num: u32,
    height_offset: f64,
    height_wear: f64,
    diameter_offset: f64,
    diameter_wear: f64,
    description: String,
}

impl ToolSyncProvider for CentroidBridgeProvider {
    fn provider_id(&self) -> &'static str {
        "centroid_cnc12"
    }

    fn pull_tools(&self) -> Result<ToolLibraryDoc, ToolSyncError> {
        let raw_json = std::fs::read_to_string(&self.snapshot_path)?;
        let rows: Vec<CentroidRawTool> = serde_json::from_str(&raw_json)?;

        let tools = rows
            .into_iter()
            .map(|r| ToolEntry {
                tool_number: r.tool_num,
                pocket_number: r.bin_num,
                description: r.description,
                category: ToolCategory::Milling,
                offsets: ControllerOffsets {
                    length_offset_num: r.tool_num,
                    diameter_offset_num: r.tool_num,
                    height_offset: r.height_offset,
                    height_wear: r.height_wear,
                    diameter: r.diameter_offset,
                    diameter_wear: r.diameter_wear,
                    ..Default::default()
                },
                geometry: None,
                default_cutting_data: None,
            })
            .collect();

        Ok(ToolLibraryDoc {
            schema_version: "1.0.0".into(),
            machine_profile: self.machine_profile.clone(),
            units: self.units,
            synced_at: chrono::Utc::now().to_rfc3339(),
            source: SyncSourceMeta {
                controller: "centroid_cnc12".into(),
                endpoint: self.snapshot_path.display().to_string(),
            },
            tools,
        })
    }

    fn push_tools(&self, doc: &ToolLibraryDoc) -> Result<(), ToolSyncError> {
        let payload = serde_json::to_string_pretty(doc)?;
        std::fs::write(&self.snapshot_path, payload)?;
        Ok(())
    }
}
