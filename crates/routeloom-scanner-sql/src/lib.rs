//! Read-only static SQL migration (Postgres/Supabase) and TypeScript role scanner.

pub mod migration_linter;
pub mod security;
pub mod sql_parser;
pub mod ts_roles;

pub use migration_linter::{lint_sql_content, lint_sql_migrations};

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use routeloom_model::{RlsPermissions, SqlPolicySummary};
use routeloom_ports::{
    DiscoveredRole, DomainScannerPort, PortError, SqlScanOptions, SqlScanResult,
};

use crate::security::humanize_identifier;
use crate::sql_parser::scan_sql_migrations;
use crate::ts_roles::scan_ts_roles;

/// Read-only backend domain/RLS/role scanner implementing [`DomainScannerPort`].
#[derive(Debug, Default, Clone, Copy)]
pub struct SqlDomainScanner;

impl DomainScannerPort for SqlDomainScanner {
    fn scan_domain(
        &self,
        repo_root: &Path,
        options: &SqlScanOptions,
    ) -> Result<SqlScanResult, PortError> {
        let canonical_root = fs::canonicalize(repo_root)
            .map_err(|_| PortError::InvalidRoot(repo_root.to_path_buf()))?;
        if !canonical_root.is_dir() {
            return Err(PortError::InvalidRoot(canonical_root));
        }

        let sql_output = scan_sql_migrations(&canonical_root, options);
        let ts_output = scan_ts_roles(&canonical_root, options);

        let mut merged_roles: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (role, sources) in sql_output.roles {
            merged_roles.entry(role).or_default().extend(sources);
        }
        for (role, sources) in ts_output.roles {
            merged_roles.entry(role).or_default().extend(sources);
        }

        let roles = merged_roles
            .into_iter()
            .map(|(role, sources)| DiscoveredRole {
                display_name: humanize_identifier(&role),
                role,
                sources: sources.into_iter().collect(),
            })
            .collect();

        let mut warnings = sql_output.warnings;
        warnings.extend(ts_output.warnings);
        warnings.sort();
        warnings.dedup();

        Ok(SqlScanResult {
            scanner_name: "scanner-sql".to_owned(),
            objects: sql_output.objects,
            roles,
            warnings,
            scanned_files: sql_output.scanned_files + ts_output.scanned_files,
            skipped_files: sql_output.skipped_files + ts_output.skipped_files,
        })
    }
}

/// Computes effective RLS permissions for a role against discovered SQL policies.
///
/// A policy matches `role` when:
/// - `app_roles` contains `role` (case-insensitive), OR
/// - `app_roles` is empty and `sql_roles` matches `role`, `authenticated`, or `public`
///   (note: `anon` and `service_role` policies only match when querying for `anon` or
///   `service_role` explicitly).
#[must_use]
pub fn compute_rls_for_role(role: &str, policies: &[SqlPolicySummary]) -> Option<RlsPermissions> {
    let target = role.trim().to_ascii_lowercase();
    if target.is_empty() {
        return None;
    }

    let mut matched = false;
    let mut effective = RlsPermissions::default();

    for policy in policies {
        let policy_matches = if policy.app_roles.is_empty() {
            policy.sql_roles.iter().any(|r| {
                let sql_role = r.trim().to_ascii_lowercase();
                if sql_role == target {
                    return true;
                }
                if sql_role == "public" {
                    return target != "service_role";
                }
                sql_role == "authenticated" && target != "anon" && target != "service_role"
            })
        } else {
            policy
                .app_roles
                .iter()
                .any(|r| r.trim().eq_ignore_ascii_case(&target))
        };

        if policy_matches {
            matched = true;
            effective.read |= policy.commands.read;
            effective.create |= policy.commands.create;
            effective.update |= policy.commands.update;
            effective.delete |= policy.commands.delete;
        }
    }

    matched.then_some(effective)
}
