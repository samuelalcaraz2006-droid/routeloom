# Changelog

Toutes les modifications notables de ce projet sont documentées dans ce fichier.

Le format suit [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/) et ce projet adhère à [Semantic Versioning 2.0.0](https://semver.org/lang/fr/) (voir [`docs/adr/0014-git-staging-semver-release-workflow.md`](./docs/adr/0014-git-staging-semver-release-workflow.md)).

## [Unreleased]

### Added

- Glossaire métier canonique (`GLOSSARY.md`).
- Décisions d'architecture fondatrices (`ADR-0001` à `ADR-0014`), incluant le stockage TOML canonique granulaire, les identifiants ULID immuables avec invalidation en mémoire (`rev_hash` `blake3`), l'isolation des profils de preview hors dépôt (`$XDG_DATA_HOME`), l'architecture par ports/adaptateurs, la licence Apache-2.0 et le workflow collaboratif `feat/* → staging → main` + canaux `canary`/`stable`.
- Feuille de route détaillée V0.1 → V1.0 (`docs/ROADMAP.md`) et synthèse multi-spécialistes (`docs/discovery/SWARM_BRAINSTORM.md`).
- Socle open source entreprise : `README.md`, `LICENSE` (Apache-2.0), `SECURITY.md` (Threat Model), `CONTRIBUTING.md` (DCO + Conventional Commits), `OPEN_CORE_PLEDGE.md`, `.github/CODEOWNERS`, template de PR et CI d'hygiène & secret scanning.
