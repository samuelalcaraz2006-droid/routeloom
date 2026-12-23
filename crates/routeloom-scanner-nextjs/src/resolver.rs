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
        let tsconfig_path = canonical_repo_root.join("tsconfig.json");
        let tsconfig = if tsconfig_path.is_file() {
            confine_existing_path(&canonical_repo_root, &tsconfig_path)
                .ok()
                .map(|config_file| {
                    TsconfigDiscovery::Manual(TsconfigOptions {
                        config_file,
                        references: TsconfigReferences::Disabled,
                    })
                })
        } else {
            None
        };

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
