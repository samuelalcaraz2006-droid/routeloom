mod commands;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use routeloom_graph::{DiagnosticScope, DEFAULT_FOCUSED_PACK_BUDGET};

use crate::commands::{
    run_check, run_init, run_pack_entity, run_pack_focused, run_pack_macro, run_scan, CliError,
};

#[derive(Debug, Parser)]
#[command(
    name = "routeloom",
    version,
    about = "Git-native, local-first Product Truth Compiler"
)]
struct Cli {
    /// Target repository root directory.
    #[arg(long, global = true, default_value = ".")]
    root: PathBuf,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Initialize `.routeloom/` canonical storage in the target repository.
    Init {
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Run the read-only Next.js App Router scanner (dry-run unless `--apply`).
    Scan {
        /// Persist discovered surfaces and navigation edges into `.routeloom/surfaces/`.
        #[arg(long)]
        apply: bool,
        #[arg(long)]
        json: bool,
    },
    /// Run deterministic product diagnostics against `.routeloom/`.
    Check {
        #[arg(long, value_enum, default_value_t = ScopeArg::All)]
        scope: ScopeArg,
        /// Strict CI mode (exits non-zero on errors or corrupt TOML files).
        #[arg(long)]
        ci: bool,
        #[arg(long)]
        json: bool,
    },
    /// Emit tiered agent Context Packs (N1 macro, N2 focused, N3 entity).
    Pack {
        #[command(subcommand)]
        command: PackCommand,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ScopeArg {
    All,
    Stale,
    MissingRefs,
    Ergonomics,
}

impl From<ScopeArg> for DiagnosticScope {
    fn from(value: ScopeArg) -> Self {
        match value {
            ScopeArg::All => Self::All,
            ScopeArg::Stale => Self::Stale,
            ScopeArg::MissingRefs => Self::MissingRefs,
            ScopeArg::Ergonomics => Self::Ergonomics,
        }
    }
}

#[derive(Debug, Subcommand)]
enum PackCommand {
    /// Build Level-1 ultra-light macro index pack.
    Macro {
        #[arg(long)]
        json: bool,
    },
    /// Build Level-2 focused context pack scoped around an entity ID.
    Focused {
        entity_id: String,
        #[arg(long, default_value_t = DEFAULT_FOCUSED_PACK_BUDGET)]
        max_tokens: usize,
        #[arg(long)]
        json: bool,
    },
    /// Build Level-3 complete unit fiche for an entity ID.
    Entity {
        entity_id: String,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match dispatch(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn dispatch(cli: Cli) -> Result<ExitCode, CliError> {
    match cli.command {
        Commands::Init {
            name,
            description,
            json,
        } => {
            let out = run_init(&cli.root, name, description)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!(
                    "Initialized RouteLoom project `{}` ({}) at {}",
                    out.name, out.project_id, out.routeloom_dir
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Scan { apply, json } => {
            let out = run_scan(&cli.root, apply)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!(
                    "Scanned {} file(s) ({} skipped): {} surface(s), {} warning(s)",
                    out.scan.scanned_files,
                    out.scan.skipped_files,
                    out.scan.surfaces.len(),
                    out.scan.warnings.len()
                );
                if let Some(summary) = &out.apply_summary {
                    println!(
                        "Applied: {} created, {} updated, {} unchanged, {} edge(s) wired",
                        summary.created, summary.updated, summary.unchanged, summary.edges_wired
                    );
                } else if let Some(diff) = &out.diff {
                    println!(
                        "Dry-run diff: {} new, {} updated, {} unchanged, {} missing from code",
                        diff.new_surfaces.len(),
                        diff.updated_surfaces.len(),
                        diff.unchanged_count,
                        diff.missing_from_code.len()
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Check { scope, ci: _, json } => {
            let out = run_check(&cli.root, scope.into())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!(
                    "Diagnostics: {} error(s), {} warning(s), {} corrupt file(s)",
                    out.report.error_count,
                    out.report.warning_count,
                    out.parse_errors.len()
                );
                for err in &out.parse_errors {
                    println!(
                        "  [corrupt] {} ({:?}:{:?}): {}",
                        err.relative_path, err.line, err.column, err.message
                    );
                }
                for item in &out.report.items {
                    println!("  [{:?}] {:?}: {}", item.severity, item.code, item.message);
                }
            }
            if out.report.error_count > 0 || !out.parse_errors.is_empty() {
                Ok(ExitCode::FAILURE)
            } else {
                Ok(ExitCode::SUCCESS)
            }
        }
        Commands::Pack { command } => match command {
            PackCommand::Macro { json: _ } => {
                let pack = run_pack_macro(&cli.root)?;
                println!("{}", serde_json::to_string_pretty(&pack)?);
                Ok(ExitCode::SUCCESS)
            }
            PackCommand::Focused {
                entity_id,
                max_tokens,
                json: _,
            } => {
                let pack = run_pack_focused(&cli.root, &entity_id, max_tokens)?;
                println!("{}", serde_json::to_string_pretty(&pack)?);
                Ok(ExitCode::SUCCESS)
            }
            PackCommand::Entity { entity_id, json: _ } => {
                let pack = run_pack_entity(&cli.root, &entity_id)?;
                println!("{}", serde_json::to_string_pretty(&pack)?);
                Ok(ExitCode::SUCCESS)
            }
        },
    }
}
