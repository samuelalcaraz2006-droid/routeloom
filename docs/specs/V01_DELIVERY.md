# RouteLoom — Plan de Livraison & Contrat Visuel de la V0.1

> **Statut** : Plan d'exécution pré-code V0.1 (références : [`ROADMAP.md`](../ROADMAP.md), [`ADR-0010`](../adr/0010-rust-core-react-studio-precompiled-distribution.md), [`ADR-0014`](../adr/0014-git-staging-semver-release-workflow.md))

---

## 1. Contrat Visuel Calme du Studio V0.1

RouteLoom s'applique à lui-même sa propre règle : **un moteur rigoureux sous le capot, une interface belle, aérée et à rythme humain** (esprit Linear × Zed × Canva, zéro « cockpit à 200 km/h »).

### Palette & Sémantique couleur

| Rôle | Mode clair | Mode sombre | Signification stricte |
| :--- | :--- | :--- | :--- |
| Fond toile (dot-grid subtil) | `#F8F8F7` | `#111214` | Neutralité reposante |
| Surface carte / panneau | `#FFFFFF` | `#181A1F` | Lisibilité sans ombre lourde |
| Bordure 1 px | `#E5E7EB` | `#2A2D35` | Séparation calme |
| Texte principal / secondaire | `#111827` / `#6B7280` | `#F3F4F6` / `#9CA3AF` | Contraste WCAG AA garanti |
| **Ambre doux** | `#D97706` | `#F59E0B` | **À réconcilier** / *Blast Radius* |
| **Bleu-violet discret** | `#6366F1` | `#818CF8` | **Proposition** IA en quarantaine |
| **Vert sauge** | `#15803D` | `#4ADE80` | Validé / Surface existante couverte |
| **Gris voilé** | `#9CA3AF` | `#6B7280` | Surface fantôme / élément remplacé |

### Typographie & Châssis

- **Typographie** : `Inter` (ou `Geist`) pour l'UI, `JetBrains Mono` pour les codes (`DEC-001`), ULID courts, routes (`/quotes`) et compteurs tokens.
- **90 % de toile libre** : barre supérieure fine `44 px` avec uniquement :
  - à gauche : onglets **Décisions** · **Canvas** *(Direction & System arrive en V0.5)* ;
  - à droite : pastille calme de la file **Propositions (`N`)**, bouton **Copier Pack**, et palette **`⌘K`**.
- **Inspecteur droit éphémère** : fermé par défaut, s'ouvre au clic sur un élément.
- **Zoom sémantique à 3 paliers** (`@xyflow/react`) :
  - *Macro (`≤ 50 %`)* : quartiers par domaine, liens principaux, halos ambre **À réconcilier**.
  - *Atelier (`50–110 %`)* : Surfaces compactes (titre, palier de fidélité, 5 pastilles d'états, `code_binding` discret).
  - *Focus (`> 110 %` ou clic « Déplier »)* : affiche les 5 états câblables sur 5 `<Handle id="state:*">` permanents.
- **File calme de Propositions** : zéro clignotement pendant les sessions MCP ; triage clavier **`A`** Accepter · **`E`** Ajuster · **`R`** Rejeter.

---

## 2. Découpage en 6 lots (branches `feat/v0.1-*` → PR vers `staging`)

Chaque lot est développé sur sa propre branche courte créée depuis `staging`, signé DCO (`git commit -s`), vérifié en CI puis fusionné par PR vers `staging` (`ADR-0014`).

| Lot / Branche | Contenu livré | Critère de validation ("Done") |
| :--- | :--- | :--- |
| **1. `feat/v0.1-workspace-model`** | Workspace Cargo (`Cargo.toml`), crate `routeloom-model` (ULID, `blake3` `rev_hash`, structs TOML conformes à `SCHEMA_V1.md`, `schemars`, `ts-rs`), activation des jobs Rust/TS dans `.github/workflows/ci.yml`. | `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, génération déterministe JSON Schema + types TS vérifiée. |
| **2. `feat/v0.1-store-graph`** | Crates `routeloom-store` (TOML canonique trié atomique, `fs2` lock, watcher debouncé, `MissingRef`) + `routeloom-graph` (`petgraph`, cascades `rev_hash` en RAM, *Blast Radius*, Packs N1/N2/N3, `routeloom check`). | Tests unitaires & d'intégration : écriture atomique, invalidation 1-fichier-modifié, cycles refusés, budget tokens Packs N2. |
| **3. `feat/v0.1-scanner-cli`** | Crates `routeloom-ports` (`ScannerPort`) + `routeloom-scanner-nextjs` (FS `ignore` + `oxc_parser`/`oxc_resolver` 3 couches, confinement `canonicalize`, denylist `.env`/`.git`) + `examples/demo-saas` (mini app Next.js App Router fictive 10+ routes) + `routeloom-cli` minimal (`init`, `scan`, `check`, `pack`). | Tests sécurité (path traversal `../`, symlink sortant, exclusion `.env*`/`.pem`/`.git/`), extraction exacte de `loading.tsx`/`error.tsx`/`not-found.tsx` et `<Link>` sur `demo-saas`, et tranche verticale CLI bout-en-bout (`init → scan → check → pack`). |
| **4. `feat/v0.1-daemon-mcp`** | Crates `routeloom-server` (`axum` `127.0.0.1`, Host/Origin/Sec-Fetch-Site/CSRF, API REST + SSE) + `routeloom-mcp` (`stdio` bridge + 6 outils de `MCP_AND_DAEMON_V01.md`, quarantaine, `--mcp-mode read-only`) + extension de `routeloom-cli` (`dev`, `mcp`, `proposal stage`). | Tests sécurité HTTP (rejet `Host`/`Origin` invalide, CSRF), tests MCP (payload invalide/trop grand rejeté, zéro écriture hors `local/proposals/`), synchro live SSE vérifiée. |
| **5. `feat/v0.1-studio-canvas`** | `apps/studio` (React + Vite + `@xyflow/react` + Tailwind, types générés `ts-rs`, Zustand) : double accueil (*feuille blanche Grill déterministe 5 cartes* vs *scan Next.js*), Canvas 2D zoom 3 paliers + Surfaces compactes/dépliables, Arbre de Décisions + *Blast Radius* ambre, file calme Propositions (`A/E/R`), Copier le Pack, palette `⌘K`. | Build Vite embarqué via `rust-embed`, navigation fluide à 30+ surfaces (zéro freeze), zéro erreur console, tests composants critiques. |
| **6. `feat/v0.1-qa-dogfood`** | Tests E2E bout-en-bout (`demo-saas` + un vrai projet Next.js local en lecture seule), `cargo audit` & `cargo deny`, vérification manuelle d'une session agent MCP réelle, mise à jour `CHANGELOG.md`. | Tag pré-release **`v0.1.0-rc.1`** sur `staging`, puis PR de release vers `main` (**`v0.1.0`**) après validation terrain. |

---

## 3. Critères globaux de sortie V0.1

- Ouvrir un projet Next.js de **20+ routes** → carte spatiale + états manquants affichés en **`< 5 s`**.
- Simuler et valider le remplacement d'une **Décision** → **1 seul fichier Git modifié** + cascade **À réconcilier** instantanée sur le Canvas.
- Livrer un **Pack de contexte** (`< 3 000` tokens, zéro décision remplacée) à un agent MCP et voir sa **Proposition** apparaître en direct dans la file calme sans jamais polluer `git status`.
