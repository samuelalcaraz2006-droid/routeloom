# Changelog

Toutes les modifications notables de ce projet sont documentées dans ce fichier.

Le format suit [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/) et ce projet adhère à [Semantic Versioning 2.0.0](https://semver.org/lang/fr/) (voir [`docs/adr/0014-git-staging-semver-release-workflow.md`](./docs/adr/0014-git-staging-semver-release-workflow.md)).

## [Unreleased]

## [0.1.0-rc.1] - 2026-12-23

### Added

- **Modèle & contrats (`routeloom-model`, Lot 1 & 1.1)** : identifiants ULID Crockford Base32 immuables, `rev_hash` `blake3` (8 hex), export déterministe de 10 JSON Schemas (`docs/schemas/v1/`) et bindings TypeScript vérifiés (`apps/studio/src/generated/` + `index.ts`), `rust-toolchain.toml`, `deny.toml` et `Makefile` (`make check`).
- **Stockage & graphe produit (`routeloom-store`, `routeloom-graph`, Lot 2)** : TOML canonique LF trié, écritures atomiques, verrou `fs2`, confinement des chemins/symlinks, parsing résilient avec ligne/colonne exacte, watcher debouncé 120 ms, `StableDiGraph` séparant arêtes normatives et topologiques, calcul en RAM de `StaleStatus` (*À réconcilier*), `MissingRef`, cycles normatifs (`tarjan_scc`), `simulate_blast_radius` (BFS), `run_diagnostics` et Packs de contexte **N1 / N2 / N3**.
- **Ports, scanner Next.js & CLI (`routeloom-ports`, `routeloom-scanner-nextjs`, `routeloom-cli`, Lot 3)** : trait agnostique `ScannerPort`, scanner lecture seule `ignore` + `oxc_parser 0.164` + `oxc_resolver 11` (confinement `canonicalize`, denylist `.env*`/`.pem`/`.key`/`.git/`/`.routeloom/local/`, héritage `loading`/`error`/`not-found`/`unauthorized`, résolution 1-hop `@/`), fixture `examples/demo-saas` (13 pages) et CLI `init` / `scan [--apply]` / `check` / `pack`.
- **Daemon local & serveur MCP (`routeloom-server`, `routeloom-mcp`, Lot 4)** : API REST complète + SSE (`Last-Event-ID`) sur `127.0.0.1` avec garde-fous `Host`/`Origin`/`Sec-Fetch-Site`, jeton CSPRNG 256-bit, `daemon.json` `0600`, limite `1 MiB` ; pont MCP `stdio` JSON-RPC 2.0 (6 outils typés, `--mcp-mode read-only`, rate limiter `60 req/min`, limite `64 KiB`, quarantaine locale stricte) ; commandes CLI `dev`, `mcp`, `proposal stage`.
- **Studio 2D calme (`apps/studio`, Lot 5)** : React 19 + Vite + `@xyflow/react` + Tailwind v4 + Zustand (palette clair/sombre WCAG AA, double accueil Grill 5 cartes / scan Next.js, zoom sémantique 3 paliers + 5 `<Handle id="state:*">` permanents, Arbre de Décisions + *Blast Radius* ambre, file calme Propositions `A`/`E`/`R`, palette `⌘K` sur `<dialog>` natif), tests Vitest et embarquement dans le binaire via `rust-embed`.
- **Assurance qualité & supply chain (Lot 6)** : suite E2E couvrant les 3 critères de sortie V0.1 (`< 5 s`, diff Git 1-fichier, Pack `< 3 000` tokens sans Décision remplacée et zéro pollution `git status`), job CI `supply-chain` (`cargo-deny` + `cargo-audit`) et `pnpm audit` propre.
- **Gouvernance & documentation** : `GLOSSARY.md`, `ADR-0001` à `ADR-0014`, `SECURITY.md` (Threat Model), `CONTRIBUTING.md`, `OPEN_CORE_PLEDGE.md`, `docs/ROADMAP.md`, `docs/specs/` et archives `docs/discovery/`.
