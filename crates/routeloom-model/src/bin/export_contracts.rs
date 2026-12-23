use std::fs;
use std::path::PathBuf;

use routeloom_model::{
    all_json_schemas, BlastRadiusReport, CanvasLayout, DaemonEvent, Decision, DiagnosticReport,
    EntityStatusSummary, FocusedContextPack, MacroIndexPack, Manifest, Proposal, Surface,
};
use ts_rs::TS;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .ok_or("failed to locate workspace root")?;

    let schema_dir = workspace_root.join("docs/schemas/v1");
    let ts_dir = workspace_root.join("apps/studio/src/generated");

    fs::create_dir_all(&schema_dir)?;
    fs::create_dir_all(&ts_dir)?;

    for (name, schema) in all_json_schemas() {
        let mut json = serde_json::to_string_pretty(&schema)?;
        json.push('\n');
        fs::write(schema_dir.join(format!("{name}.schema.json")), json)?;
    }

    // Export all canonical TypeScript definitions and their transitive dependencies.
    Manifest::export_all_to(&ts_dir)?;
    Decision::export_all_to(&ts_dir)?;
    Surface::export_all_to(&ts_dir)?;
    CanvasLayout::export_all_to(&ts_dir)?;
    Proposal::export_all_to(&ts_dir)?;
    MacroIndexPack::export_all_to(&ts_dir)?;
    FocusedContextPack::export_all_to(&ts_dir)?;
    BlastRadiusReport::export_all_to(&ts_dir)?;
    DiagnosticReport::export_all_to(&ts_dir)?;
    EntityStatusSummary::export_all_to(&ts_dir)?;
    DaemonEvent::export_all_to(&ts_dir)?;

    Ok(())
}
