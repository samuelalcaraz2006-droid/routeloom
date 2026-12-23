use std::path::{Path, PathBuf};

use oxc_resolver::{
    ResolveOptions, Resolver, TsconfigDiscovery, TsconfigOptions, TsconfigReferences,
};

use crate::security::{confine_existing_path, is_denied_path};

/// Safe wrapper around `oxc_resolver::Resolver` enforcing strict repository confinement.
pub struct ConfinedResolver {
    canonical_repo_root: PathBuf,
    resolver: Resolver,
}

impl ConfinedResolver {
    /// Builds a resolver confined to `canonical_repo_root`, auto-discovering `tsconfig.json`
    /// only when it resides inside the repository root and passes security checks.
    #[must_use]
    pub fn new(canonical_repo_root: PathBuf) -> Self {
        let root_copy = canonical_repo_root.clone();
        Self::for_app_root(canonical_repo_root, &root_copy)
    }

    /// Builds a resolver confined to `canonical_repo_root`, walking upward from `app_root`
    /// to `canonical_repo_root` (inclusive) to locate the nearest confined `tsconfig.json`.
    #[must_use]
    pub fn for_app_root(canonical_repo_root: PathBuf, app_root: &Path) -> Self {
        let tsconfig = find_confined_tsconfig(&canonical_repo_root, app_root).map(|config_file| {
            TsconfigDiscovery::Manual(TsconfigOptions {
                config_file,
                references: TsconfigReferences::Disabled,
            })
        });

        let options = ResolveOptions {
            extensions: vec![
                ".tsx".to_owned(),
                ".ts".to_owned(),
                ".jsx".to_owned(),
                ".js".to_owned(),
            ],
            extension_alias: vec![
                (".js".to_owned(), vec![".ts".to_owned(), ".tsx".to_owned()]),
                (".jsx".to_owned(), vec![".tsx".to_owned()]),
            ],
            main_files: vec!["index".to_owned()],
            tsconfig,
            ..ResolveOptions::default()
        };

        Self {
            canonical_repo_root,
            resolver: Resolver::new(options),
        }
    }

    /// Resolves a local import specifier from `from_file`, returning only a strictly
    /// confined, non-denied file path.
    #[must_use]
    pub fn resolve_local(&self, from_file: &Path, specifier: &str) -> Option<PathBuf> {
        let dir = from_file.parent()?;
        let resolution = self.resolver.resolve(dir, specifier).ok()?;
        let path = resolution.path();
        let confined = confine_existing_path(&self.canonical_repo_root, path).ok()?;
        let rel = confined.strip_prefix(&self.canonical_repo_root).ok()?;
        if is_denied_path(rel) {
            return None;
        }
        Some(confined)
    }
}

fn find_confined_tsconfig(canonical_repo_root: &Path, app_root: &Path) -> Option<PathBuf> {
    let mut current = if app_root.starts_with(canonical_repo_root) {
        app_root.to_path_buf()
    } else {
        canonical_repo_root.to_path_buf()
    };

    loop {
        if !current.starts_with(canonical_repo_root) {
            return None;
        }
        let candidate = current.join("tsconfig.json");
        if candidate.is_file() {
            if let Ok(confined) = confine_existing_path(canonical_repo_root, &candidate) {
                return Some(confined);
            }
        }
        if current == canonical_repo_root {
            return None;
        }
        if !current.pop() {
            return None;
        }
    }
}
