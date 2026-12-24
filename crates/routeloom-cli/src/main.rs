mod commands;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use routeloom_graph::{DiagnosticScope, DEFAULT_FOCUSED_PACK_BUDGET};

use crate::commands::{
    format_check_sarif, run_audit_with_options, run_check, run_ci_init, run_compile,
    run_compliance_export, run_dev, run_diff, run_diff_ratchet, run_init, run_loom_pack_apply,
    run_loom_pack_list, run_mcp, run_pack_entity, run_pack_feature_contract, run_pack_focused,
    run_pack_ingestion, run_pack_macro, run_pack_page_contract, run_pack_page_ia, run_probe_import,
    run_probe_run, run_proposal_stage, run_scan, run_scan_multistack, run_signals_import,
    run_signals_import_playwright, run_signals_pull_sentry, run_slice, run_tools,
    run_verify_contract, AuditCliOptions, CliError, CompileFormat,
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
        /// Output format (`text`, `json`, or `sarif`).
        #[arg(long, value_enum, default_value_t = CheckFormatArg::Text)]
        format: CheckFormatArg,
        #[arg(long)]
        json: bool,
    },
    /// Compile `.routeloom/` offline into specification, roadmap, and layered backlog tickets.
    Compile {
        /// Optional output directory (`SPEC.md`, `ROADMAP.md`, `linear-backlog.json`).
        #[arg(long)]
        out_dir: Option<PathBuf>,
        /// Export format (`markdown`, `linear-json`, or `all`).
        #[arg(long, value_enum, default_value_t = CompileFormatArg::All)]
        format: CompileFormatArg,
        /// Omit already-protected objects and already-complete existing surfaces.
        #[arg(long)]
        only_gaps: bool,
    },
    /// Emit tiered agent Context Packs (N1 macro, N2 focused, N3 entity).
    Pack {
        #[command(subcommand)]
        command: PackCommand,
    },
    /// Start the local loopback HTTP/SSE daemon (`127.0.0.1`).
    Dev {
        #[arg(long, default_value_t = routeloom_server::DEFAULT_PORT)]
        port: u16,
        #[arg(long)]
        offline: bool,
        #[arg(long)]
        no_ai: bool,
    },
    /// Run the JSON-RPC 2.0 MCP server over stdio (live daemon bridge or standalone).
    Mcp {
        #[arg(long, value_enum)]
        mcp_mode: Option<McpModeArg>,
    },
    /// Manage quarantined AI proposals.
    Proposal {
        #[command(subcommand)]
        command: ProposalCommand,
    },
    /// Compute the 6-axis `SaaS` readiness and audit report.
    Audit {
        /// Output format (`text`, `md`, or `json`).
        #[arg(long, value_enum, default_value_t = ReportFormatArg::Text)]
        format: ReportFormatArg,
        /// Optional minimum global score (exits non-zero when below).
        #[arg(long)]
        min_score: Option<u8>,
        /// Auto-detect and run installed open-source audit tools read-only.
        #[arg(long)]
        with_tools: bool,
        /// Restrict `--with-tools` to specific tool ID(s) (repeatable).
        #[arg(long = "tool")]
        tool_filter: Vec<String>,
        /// Loopback URL for Lighthouse when running `--with-tools`.
        #[arg(long)]
        url: Option<String>,
        /// Import one or more SARIF 2.1.0 report files (repeatable).
        #[arg(long)]
        import_sarif: Vec<PathBuf>,
        /// Import a Lighthouse JSON report file.
        #[arg(long)]
        import_lighthouse: Option<PathBuf>,
        /// Import a Knip `--reporter json` report file.
        #[arg(long)]
        import_knip: Option<PathBuf>,
        /// Import an `axe-core` JSON report file.
        #[arg(long)]
        import_axe: Option<PathBuf>,
        /// Ignore previously stored off-repo external findings.
        #[arg(long)]
        no_stored_external: bool,
    },
    /// Detect supported external open-source audit tools installed on `PATH`.
    Tools {
        #[arg(long)]
        json: bool,
    },
    /// Show the semantic product graph diff against a Git ref (default `HEAD`).
    Diff {
        /// Base Git ref to compare against.
        #[arg(default_value = "HEAD")]
        base_ref: String,
        /// Strict CI mode (exits non-zero when `--ratchet` fails).
        #[arg(long)]
        ci: bool,
        /// Evaluate the anti-regression ratchet gate against `base_ref`.
        #[arg(long)]
        ratchet: bool,
        /// Output format (`text`, `md`, or `json`).
        #[arg(long, value_enum, default_value_t = ReportFormatArg::Text)]
        format: ReportFormatArg,
    },
    /// Verify whether a previously issued contract hash matches the current graph.
    VerifyContract {
        /// Target Surface ID (`surf_*`) or feature zone name.
        target: String,
        /// Previously issued 16-char BLAKE3 contract hash prefix.
        #[arg(long)]
        base_hash: String,
        /// Emit structured JSON instead of Markdown.
        #[arg(long)]
        json: bool,
    },
    /// Partition active surfaces of a feature zone into collision-free parallelizable waves.
    Slice {
        /// Product zone name.
        zone: String,
        /// Emit structured JSON instead of Markdown.
        #[arg(long)]
        json: bool,
    },
    /// Import automated DOM/viewport probe findings into matching surfaces.
    Probe {
        #[command(subcommand)]
        command: ProbeCommand,
    },
    /// List or idempotently apply built-in curated Loom Packs.
    LoomPack {
        #[command(subcommand)]
        command: LoomPackCommand,
    },
    /// Run the read-only multi-stack static scanner (Vite/RR, `SvelteKit`, Nuxt, Prisma, Drizzle, `OpenAPI`).
    ScanMultistack {
        #[arg(long)]
        json: bool,
    },
    /// Export deterministic PII/RGPD compliance reports and immutable audit trails.
    Compliance {
        #[command(subcommand)]
        command: ComplianceCommand,
    },
    /// Import opt-in production/CI signals onto matching surfaces.
    Signals {
        #[command(subcommand)]
        command: SignalsCommand,
    },
    /// Generate CI audit workflows and `CODEOWNERS` protection.
    Ci {
        #[command(subcommand)]
        command: CiCommand,
    },
}

#[derive(Debug, Subcommand)]
enum CiCommand {
    /// Generate `.github/workflows/routeloom-audit.yml` and `.github/CODEOWNERS`.
    Init {
        /// GitHub owner handle protecting `.routeloom/` (e.g. `@org/product`).
        #[arg(long, default_value = "@team/product")]
        owners: String,
        /// Overwrite existing workflow / `CODEOWNERS`.
        #[arg(long)]
        force: bool,
        /// Preview generated files without writing to disk.
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
enum ComplianceCommand {
    /// Export the PII/RGPD compliance report as JSON or Git-friendly Markdown.
    Export {
        /// Output format (`json` or `md`).
        #[arg(long, value_enum, default_value_t = ComplianceFormatArg::Md)]
        format: ComplianceFormatArg,
        /// Optional output file path (defaults to stdout).
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ComplianceFormatArg {
    Json,
    Md,
}

#[derive(Debug, Subcommand)]
enum SignalsCommand {
    /// Import production/CI signals JSON into `.routeloom/surfaces/`.
    Import {
        /// Path to a JSON file shaped as `{ "source": "sentry|lcp|ci|analytics", "items": [...] }`.
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Import a Playwright JSON or `JUnit` XML test report directly into signals & E2E audit.
    ImportPlaywright {
        file: PathBuf,
        #[arg(long, default_value = "json")]
        format: String,
        #[arg(long)]
        json: bool,
    },
    /// Pull unresolved issues from Sentry API (read-only; dry-run unless `--apply`).
    PullSentry {
        #[arg(long)]
        org: String,
        #[arg(long)]
        project: String,
        #[arg(long, default_value = "https://sentry.io")]
        base_url: String,
        #[arg(long, default_value = "SENTRY_AUTH_TOKEN")]
        token_env: String,
        #[arg(long)]
        apply: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
enum LoomPackCommand {
    /// List available curated Loom Packs.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Idempotently apply a curated Loom Pack without overwriting human-authored files.
    Apply {
        pack_id: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
enum ProbeCommand {
    /// Run a real headless Chrome CDP DOM probe against a loopback URL.
    Run {
        /// Target loopback URL (`http://127.0.0.1:<port>/...` or `http://localhost:<port>/...`).
        url: String,
        /// Optional Surface ID (`surf_*`) to persist findings into `.routeloom/surfaces/`.
        #[arg(long)]
        surface: Option<String>,
        /// Emit structured JSON `ProbeRunReport`.
        #[arg(long)]
        json: bool,
    },
    /// Import DOM probe findings JSON into `.routeloom/surfaces/`.
    Import {
        /// Path to a JSON file containing DOM probe findings.
        file: PathBuf,
        /// Optional explicit target Surface ID (overrides or supplies target for raw arrays).
        #[arg(long)]
        surface: Option<String>,
        /// Append findings instead of replacing existing findings on matched surfaces.
        #[arg(long)]
        append: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ReportFormatArg {
    Text,
    Md,
    Json,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum McpModeArg {
    Propose,
    ReadOnly,
}

impl From<McpModeArg> for routeloom_mcp::McpMode {
    fn from(value: McpModeArg) -> Self {
        match value {
            McpModeArg::Propose => Self::Propose,
            McpModeArg::ReadOnly => Self::ReadOnly,
        }
    }
}

#[derive(Debug, Subcommand)]
enum ProposalCommand {
    /// Promote pending local proposal(s) to `.routeloom/staged-proposals/` for PR review.
    Stage {
        proposal_id: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ScopeArg {
    All,
    Stale,
    MissingRefs,
    Ergonomics,
    Security,
}

impl From<ScopeArg> for DiagnosticScope {
    fn from(value: ScopeArg) -> Self {
        match value {
            ScopeArg::All => Self::All,
            ScopeArg::Stale => Self::Stale,
            ScopeArg::MissingRefs => Self::MissingRefs,
            ScopeArg::Ergonomics => Self::Ergonomics,
            ScopeArg::Security => Self::Security,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CheckFormatArg {
    Text,
    Json,
    Sarif,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CompileFormatArg {
    Markdown,
    LinearJson,
    All,
}

impl From<CompileFormatArg> for CompileFormat {
    fn from(value: CompileFormatArg) -> Self {
        match value {
            CompileFormatArg::Markdown => Self::Markdown,
            CompileFormatArg::LinearJson => Self::LinearJson,
            CompileFormatArg::All => Self::All,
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
    /// Build compact onboarding/ingestion pack summarizing zones, objects, personas, and gaps.
    Ingestion {
        #[arg(long)]
        json: bool,
    },
    /// Build compact intra-page information architecture pack for a Surface ID.
    PageIa {
        surface_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Emit a ready-to-code Markdown implementation brief for a Surface ID.
    PageContract {
        surface_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Emit a ready-to-code multi-surface Markdown implementation brief for a product zone.
    FeatureContract {
        zone: String,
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

fn dispatch_pack(root: &std::path::Path, command: PackCommand) -> Result<ExitCode, CliError> {
    match command {
        PackCommand::Macro { json: _ } => {
            let pack = run_pack_macro(root)?;
            println!("{}", serde_json::to_string_pretty(&pack)?);
        }
        PackCommand::Focused {
            entity_id,
            max_tokens,
            json: _,
        } => {
            let pack = run_pack_focused(root, &entity_id, max_tokens)?;
            println!("{}", serde_json::to_string_pretty(&pack)?);
        }
        PackCommand::Entity { entity_id, json: _ } => {
            let pack = run_pack_entity(root, &entity_id)?;
            println!("{}", serde_json::to_string_pretty(&pack)?);
        }
        PackCommand::Ingestion { json: _ } => {
            let pack = run_pack_ingestion(root)?;
            println!("{}", serde_json::to_string_pretty(&pack)?);
        }
        PackCommand::PageIa {
            surface_id,
            json: _,
        } => {
            let pack = run_pack_page_ia(root, &surface_id)?;
            println!("{}", serde_json::to_string_pretty(&pack)?);
        }
        PackCommand::PageContract { surface_id, json } => {
            let contract = run_pack_page_contract(root, &surface_id)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&contract)?);
            } else {
                print!("{}", contract.markdown);
            }
        }
        PackCommand::FeatureContract { zone, json } => {
            let contract = run_pack_feature_contract(root, &zone)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&contract)?);
            } else {
                print!("{}", contract.markdown);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn dispatch_check(
    root: &std::path::Path,
    scope: ScopeArg,
    format: CheckFormatArg,
    json: bool,
) -> Result<ExitCode, CliError> {
    let out = run_check(root, scope.into())?;
    let effective_format = if format == CheckFormatArg::Sarif {
        CheckFormatArg::Sarif
    } else if json || format == CheckFormatArg::Json {
        CheckFormatArg::Json
    } else {
        CheckFormatArg::Text
    };

    match effective_format {
        CheckFormatArg::Sarif => {
            let sarif = format_check_sarif(&out);
            println!("{}", serde_json::to_string_pretty(&sarif)?);
        }
        CheckFormatArg::Json => {
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        CheckFormatArg::Text => {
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
    }
    if out.report.error_count > 0 || !out.parse_errors.is_empty() {
        Ok(ExitCode::FAILURE)
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

fn dispatch_compile(
    root: &std::path::Path,
    out_dir: Option<&std::path::Path>,
    format: CompileFormatArg,
    only_gaps: bool,
) -> Result<ExitCode, CliError> {
    let res = run_compile(root, out_dir, format.into(), only_gaps)?;
    if let Some(content) = res.stdout_content {
        print!("{content}");
    } else {
        println!(
            "Compiled `{}` ({} ticket(s)):",
            res.project_name, res.ticket_count
        );
        for file in res.written_files {
            println!("  {file}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_lines)]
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
                        "Applied: {} surface(s) created, {} updated, {} unchanged, {} edge(s) wired, {} object(s) created, {} object(s) updated, {} role(s) proposed, {} layout node(s) placed, {} design token(s) extracted, {} decision(s) created, {} scenario(s) created",
                        summary.surfaces_created,
                        summary.surfaces_updated,
                        summary.surfaces_unchanged,
                        summary.edges_wired,
                        summary.objects_created,
                        summary.objects_updated,
                        summary.roles_proposed,
                        summary.layout_placed,
                        summary.design_tokens_extracted,
                        summary.decisions_created,
                        summary.scenarios_created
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
        Commands::Check {
            scope,
            ci: _,
            format,
            json,
        } => dispatch_check(&cli.root, scope, format, json),
        Commands::Compile {
            out_dir,
            format,
            only_gaps,
        } => dispatch_compile(&cli.root, out_dir.as_deref(), format, only_gaps),
        Commands::Pack { command } => dispatch_pack(&cli.root, command),
        Commands::Dev {
            port,
            offline,
            no_ai,
        } => {
            run_dev(&cli.root, port, offline, no_ai)?;
            Ok(ExitCode::SUCCESS)
        }
        Commands::Mcp { mcp_mode } => {
            run_mcp(&cli.root, mcp_mode.map(Into::into))?;
            Ok(ExitCode::SUCCESS)
        }
        Commands::Proposal { command } => match command {
            ProposalCommand::Stage {
                proposal_id,
                all,
                json,
            } => {
                let out = run_proposal_stage(&cli.root, proposal_id.as_deref(), all)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&out)?);
                } else {
                    println!("Staged {} proposal(s).", out.staged.len());
                    for path in out.staged {
                        println!("  {path}");
                    }
                }
                Ok(ExitCode::SUCCESS)
            }
        },
        Commands::Tools { json } => {
            let status = run_tools(&cli.root);
            if json {
                println!("{}", serde_json::to_string_pretty(&status)?);
            } else {
                println!(
                    "Moteurs open source fédérés (axe-core CDP: {}, imports stockés: {})",
                    if status.axe_core_available {
                        "disponible"
                    } else {
                        "absent"
                    },
                    status.stored_findings_count
                );
                for tool in &status.tools {
                    let state = if tool.installed {
                        tool.version
                            .as_deref()
                            .map_or_else(|| "installé".to_owned(), |v| format!("installé ({v})"))
                    } else {
                        format!("absent — {}", tool.install_hint)
                    };
                    println!(
                        "  {:14} {:12} [{}] {}",
                        tool.id, tool.category, tool.license, state
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Audit {
            format,
            min_score,
            with_tools,
            tool_filter,
            url,
            import_sarif,
            import_lighthouse,
            import_knip,
            import_axe,
            no_stored_external,
        } => {
            let opts = AuditCliOptions {
                with_tools,
                tool_filter,
                url,
                import_sarif,
                import_lighthouse,
                import_knip,
                import_axe,
                no_stored_external,
            };
            let report = run_audit_with_options(&cli.root, &opts)?;
            match format {
                ReportFormatArg::Json => println!("{}", serde_json::to_string_pretty(&report)?),
                ReportFormatArg::Md => print!("{}", report.markdown_brief),
                ReportFormatArg::Text => {
                    println!(
                        "Audit RouteLoom — {} ({}/100)",
                        report.project_name, report.global_score
                    );
                    for axis in &report.axes {
                        println!(
                            "  {:20} {:>3}/100  {}",
                            axis.label, axis.score, axis.summary
                        );
                    }
                    println!(
                        "  E2E: {}/{} · API: {} · WCAG: {} · Externes: {} · Actions: {}",
                        report.e2e_covered_surfaces,
                        report.e2e_target_surfaces,
                        report.api_endpoints.len(),
                        report.contrast_checks.len(),
                        report.external_findings.len(),
                        report.action_items.len()
                    );
                }
            }
            if let Some(min) = min_score {
                if report.global_score < min {
                    return Ok(ExitCode::FAILURE);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Diff {
            base_ref,
            ci,
            ratchet,
            format,
        } => {
            if ratchet {
                let report = run_diff_ratchet(&cli.root, &base_ref)?;
                match format {
                    ReportFormatArg::Json => println!("{}", serde_json::to_string_pretty(&report)?),
                    ReportFormatArg::Md | ReportFormatArg::Text => print!("{}", report.markdown),
                }
                if ci && !report.passed {
                    return Ok(ExitCode::FAILURE);
                }
                Ok(ExitCode::SUCCESS)
            } else {
                let diff = run_diff(&cli.root, &base_ref)?;
                match format {
                    ReportFormatArg::Json => println!("{}", serde_json::to_string_pretty(&diff)?),
                    ReportFormatArg::Md | ReportFormatArg::Text => println!("{}", diff.markdown),
                }
                Ok(ExitCode::SUCCESS)
            }
        }
        Commands::VerifyContract {
            target,
            base_hash,
            json,
        } => {
            let report = run_verify_contract(&cli.root, &target, &base_hash)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print!("{}", report.delta_markdown);
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Slice { zone, json } => {
            let plan = run_slice(&cli.root, &zone)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&plan)?);
            } else {
                print!("{}", plan.markdown);
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Probe { command } => match command {
            ProbeCommand::Run { url, surface, json } => {
                let report = run_probe_run(&cli.root, &url, surface.as_deref())?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                } else {
                    println!(
                        "Probed {} in {} ms — mobile overflow: {}px, desktop overflow: {}px, {} finding(s).",
                        report.url,
                        report.duration_ms,
                        report.viewport_mobile_overflow_px,
                        report.viewport_desktop_overflow_px,
                        report.findings.len()
                    );
                    for f in &report.findings {
                        println!(
                            "  [{}][{}][{}] {}: {}",
                            f.viewport, f.severity, f.kind, f.selector, f.message
                        );
                    }
                    if let Some(sid) = surface {
                        println!("Persisted findings to surface `{sid}`.");
                    }
                }
                Ok(ExitCode::SUCCESS)
            }
            ProbeCommand::Import {
                file,
                surface,
                append,
                json,
            } => {
                let out = run_probe_import(&cli.root, &file, surface.as_deref(), !append)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&out)?);
                } else {
                    println!(
                        "Imported {} DOM probe finding(s) across {} surface(s).",
                        out.findings_imported, out.surfaces_updated
                    );
                    for unmatched in &out.unmatched_keys {
                        println!("  [unmatched] {unmatched}");
                    }
                }
                Ok(ExitCode::SUCCESS)
            }
        },
        Commands::LoomPack { command } => match command {
            LoomPackCommand::List { json } => {
                let packs = run_loom_pack_list();
                if json {
                    println!("{}", serde_json::to_string_pretty(&packs)?);
                } else {
                    for pack in packs {
                        println!(
                            "{} — {} ({} dec, {} rule, {} pers, {} obj, {} surf)\n  {}",
                            pack.id,
                            pack.name,
                            pack.decision_count,
                            pack.rule_count,
                            pack.persona_count,
                            pack.object_count,
                            pack.surface_count,
                            pack.description
                        );
                    }
                }
                Ok(ExitCode::SUCCESS)
            }
            LoomPackCommand::Apply { pack_id, json } => {
                let res = run_loom_pack_apply(&cli.root, &pack_id)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&res)?);
                } else {
                    println!(
                        "Applied Loom Pack `{}`: {} decision(s), {} rule(s), {} persona(s), {} object(s), {} surface(s) created ({} skipped existing).",
                        res.pack_id,
                        res.decisions_created,
                        res.rules_created,
                        res.personas_created,
                        res.objects_created,
                        res.surfaces_created,
                        res.skipped_existing
                    );
                }
                Ok(ExitCode::SUCCESS)
            }
        },
        Commands::ScanMultistack { json } => {
            let summary = run_scan_multistack(&cli.root)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                println!(
                    "Scanned {} file(s): {} stack(s), {} route(s), {} entity/entities",
                    summary.scanned_files,
                    summary.detected_stacks.len(),
                    summary.routes.len(),
                    summary.entities.len()
                );
                for route in &summary.routes {
                    let method = route.method.as_deref().unwrap_or("PAGE");
                    println!(
                        "  [{:?}] {:6} {} ({})",
                        route.stack, method, route.path, route.source_file
                    );
                }
                for entity in &summary.entities {
                    println!(
                        "  [{:?}] ENTITY {} ({} field(s), {})",
                        entity.stack,
                        entity.name,
                        entity.fields.len(),
                        entity.source_file
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Compliance { command } => match command {
            ComplianceCommand::Export { format, out } => {
                let report = run_compliance_export(&cli.root)?;
                let rendered = match format {
                    ComplianceFormatArg::Json => serde_json::to_string_pretty(&report)?,
                    ComplianceFormatArg::Md => report.audit_trail_markdown,
                };
                if let Some(path) = out {
                    if let Some(parent) = path.parent() {
                        if !parent.as_os_str().is_empty() {
                            std::fs::create_dir_all(parent)?;
                        }
                    }
                    std::fs::write(&path, rendered)?;
                    println!("Wrote compliance export to {}", path.display());
                } else {
                    print!("{rendered}");
                    if format == ComplianceFormatArg::Json {
                        println!();
                    }
                }
                Ok(ExitCode::SUCCESS)
            }
        },
        Commands::Signals { command } => match command {
            SignalsCommand::Import { file, json } => {
                let summary = run_signals_import(&cli.root, &file)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&summary)?);
                } else {
                    println!(
                        "Ingested {} signal(s) across {} surface(s) ({} unmatched).",
                        summary.signals_ingested, summary.updated_surfaces, summary.unmatched_count
                    );
                }
                Ok(ExitCode::SUCCESS)
            }
            SignalsCommand::ImportPlaywright { file, format, json } => {
                let summary = run_signals_import_playwright(&cli.root, &file, &format)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&summary)?);
                } else {
                    println!(
                        "CI {}: {} tests ({} passed, {} failed, {} flaky, {} skipped) -> {} signal(s), {} surface(s), {} constat(s) E2E.",
                        summary.runner,
                        summary.total_tests,
                        summary.passed,
                        summary.failed,
                        summary.flaky,
                        summary.skipped,
                        summary.signals_ingested,
                        summary.updated_surfaces,
                        summary.external_findings_added
                    );
                }
                Ok(ExitCode::SUCCESS)
            }
            SignalsCommand::PullSentry {
                org,
                project,
                base_url,
                token_env,
                apply,
                json,
            } => {
                let summary = run_signals_pull_sentry(
                    &cli.root, &base_url, &org, &project, &token_env, !apply,
                )?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&summary)?);
                } else {
                    println!(
                        "Sentry pull ({}): {} issue(s), {} signal(s) ingéré(s), {} surface(s) ({} non matchées).",
                        if summary.dry_run { "dry-run" } else { "apply" },
                        summary.issues_fetched,
                        summary.signals_ingested,
                        summary.updated_surfaces,
                        summary.unmatched_count
                    );
                }
                Ok(ExitCode::SUCCESS)
            }
        },
        Commands::Ci { command } => match command {
            CiCommand::Init {
                owners,
                force,
                dry_run,
                json,
            } => {
                let (preview, applied) = run_ci_init(&cli.root, &owners, force, dry_run)?;
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "dry_run": dry_run,
                            "preview": preview,
                            "applied": applied,
                        }))?
                    );
                } else if let Some(res) = applied {
                    println!(
                        "CI init: workflow_written={} ({}) · codeowners_written={} ({}) · skipped={:?}",
                        res.workflow_written,
                        res.workflow_path,
                        res.codeowners_written,
                        res.codeowners_path,
                        res.skipped
                    );
                } else {
                    println!(
                        "CI dry-run: {} (exists={}) · {} (exists={}, protects_routeloom={})",
                        preview.workflow_path,
                        preview.workflow_exists,
                        preview.codeowners_path,
                        preview.codeowners_exists,
                        preview.codeowners_protects_routeloom
                    );
                }
                Ok(ExitCode::SUCCESS)
            }
        },
    }
}
