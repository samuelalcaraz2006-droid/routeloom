# AGENTS.md — Guide pour les agents de code travaillant sur RouteLoom

Ce dépôt contient **RouteLoom**, un compilateur de vérité produit (*Product Truth Compiler*) local-first sous licence **Apache-2.0**.

## 1. Sources de vérité à lire avant d'agir

1. [`GLOSSARY.md`](./GLOSSARY.md) — Langage métier canonique *(aucun détail d'implémentation ne doit y entrer)*.
2. [`docs/adr/`](./docs/adr/) — Décisions d'architecture acceptées (`0001` à `0014`).
3. [`docs/specs/`](./docs/specs/) — Contrats pré-code exacts (`SCHEMA_V1.md`, `MCP_AND_DAEMON_V01.md`, `V01_DELIVERY.md`).
4. [`SECURITY.md`](./SECURITY.md) — Modèle de menaces et invariants sécurité.

## 2. Workflow Git obligatoire (`ADR-0014`)

- Partir **toujours** de la branche **`staging`** (pré-production), créer une branche courte (`feat/*`, `fix/*`, `docs/*`, `chore/*`).
- **Jamais** de commit direct sur `main` (production stable).
- **Conventional Commits** (`feat(scope): ...`, `fix:`, `docs:`, `chore:`, `security:`) et signature **DCO obligatoire** (`git commit -s`).
- Ne jamais publier de release stable à chaque commit : voir les canaux `canary` (`staging`) vs `stable` (`main`) dans `docs/ROADMAP.md`.

## 3. Règles d'architecture non négociables

- **Source unique des types** : les schémas canoniques sont définis en Rust (`routeloom-model`), puis exportés vers JSON Schema (`schemars`) et TypeScript (`ts-rs`). Ne pas dupliquer manuellement les structures côté Studio.
- **Format `.routeloom/`** : TOML canonique trié (`BTreeMap`, LF, écriture atomique + verrou `fs2`), identifiants ULID opaques immuables (`dec_<ulid>`, `surf_<ulid>`…), `code` humain découplé. Ne **jamais** persister le statut « À réconcilier » sur disque (`rev_hash` `blake3` calculé en RAM).
- **Ports & adaptateurs (`ADR-0012`)** : `routeloom-core` / `routeloom-graph` restent indépendants de Next.js, Linear et de tout fournisseur LLM.
- **Propositions IA** : `.routeloom/local/proposals/` par défaut (quarantaine humaine) ; jamais d'écriture officielle directe par MCP.

## 4. Garde-fous sécurité absolus

- **Serveur `axum`** : bind strictement sur `127.0.0.1`, validation `Host` / `Origin` / `Sec-Fetch-Site`, jeton CSRF.
- **Scanner** : AST 100 % statique (`oxc_parser`), confinement `canonicalize` dans `repo_root`, denylist hardcodée (`.env*`, `*.pem`, `*.key`, `.git/`, `.routeloom/local/`), zéro `eval`.
- **Profils de preview auth (`ADR-0007`)** : stockés **hors dépôt** (`$XDG_DATA_HOME/routeloom/`), strictement inaccessibles depuis `routeloom mcp`.
- **CLI locaux** : `Command::new(bin).args(...)` sans shell, `env_clear()` + allowlist stricte.
- **Hygiène repo** : zéro secret, zéro donnée réelle client, **zéro chemin absolu machine** dans les fichiers, fixtures ou tests.

## 5. Avant de terminer une tâche

- Vérifier l'hygiène du dépôt (`LICENSE`, `SECURITY.md`, frontmatter `status:` des ADR, absence de chemins absolus locaux).
- Dès que le workspace Rust/TS existe : exécuter `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `pnpm typecheck` et `pnpm test`.
