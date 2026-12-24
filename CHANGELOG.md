# Changelog

Toutes les modifications notables de ce projet sont documentées dans ce fichier.

Le format suit [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/) et ce projet adhère à [Semantic Versioning 2.0.0](https://semver.org/lang/fr/) (voir [`docs/adr/0014-git-staging-semver-release-workflow.md`](./docs/adr/0014-git-staging-semver-release-workflow.md)).

## [Unreleased]

### Added

- **Scanner statique opt-in du glossaire & des termes bannis UI (`routeloom-scanner-nextjs`, `routeloom-ports`, `routeloom-server`, `routeloom-graph`)** :
  - Extraction AST bornée des textes UI visibles (`JSXText` et attributs `placeholder`, `title`, `aria-label`, `alt`, `label`, sans `className`/`href`/imports/commentaires) dans `FileAstSignals` et `DiscoveredSurface` (`#[serde(skip)]`, aucun impact sur les schémas publics).
  - Nouveau module `glossary.rs` parsant les règles explicites de `DesignContract.canonical_glossary` (`->`, `=>`, `→`, `(éviter: ...)`) et `DesignContract.anti_patterns` préfixés (`jargon:`, `terme banni:`, `banni:`, `interdit:`, `ne pas afficher:`, `éviter:`, `banned:`, `forbidden:`, `avoid term:`), avec matching insensible à la casse aux frontières de mots Unicode (zéro faux positif sur la prose design ou les sous-chaînes).
  - Préservation des champs humains du `DesignContract` lors de `run_full_ingestion` (`canonical_glossary`, `anti_patterns`, `approved_registries`, `expressiveness_by_zone`, `motion_profile`, `art_direction`), projection idempotente en `SurfaceSignal` (`source: "design-glossary"`), pénalité bornée (`min(15)`) et actions dédiées dans l'axe `design` de `AuditReport`.

- **Centralisation profonde des outils, Fédération OSS (`ADR-0019`) & Tour de contrôle Studio (`routeloom-scanner-sql`, `routeloom-graph`, `routeloom-server`, `routeloom-mcp`, `routeloom-cli`, `apps/studio`)** :
  - Linter migrations SQL PostgreSQL réel basé sur **`sqlparser` 0.55** (Apache-2.0) remplaçant l'heuristique ligne par ligne (`CREATE INDEX` non `CONCURRENTLY`, `ADD CONSTRAINT` sans `NOT VALID`, `DROP COLUMN/TABLE`, `ALTER COLUMN TYPE`).
  - Ingesteur universel **SARIF 2.1.0 + Lighthouse + Knip (v6 `issues[].files[]`) + Squawk 2.75 (`--reporter=json` → SARIF 2.1.0) + `axe-core` CDP** avec sélecteur CSS exact, rétention équitable par outil (40 slots réservés, max 300), exclusion des répertoires éphémères/build (`.routeloom/local/`, `supabase/.temp/`, `.next/`, `dist/`, `build/`, `target/`, `coverage/`, `node_modules/`), corrélation graphe strictement idempotente (préfixe dossier le plus long, expansion `object → surfaces` bornée aux objets directs) et déclassement des warnings lint sur fichiers `*.test.*`/`*.spec.*` en `Info`.
  - Runner CLI read-only sans shell (`gitleaks` mode `dir` sans `.git` + `--redact`, `osv-scanner`, `oxlint`, `knip --no-progress`, `squawk`, `semgrep`, `trivy`, `lighthouse`), stockage hors dépôt `ExternalAuditStore`, `routeloom tools` et drapeaux `--with-tools` / `--import-sarif` / `--import-lighthouse` / `--import-knip` / `--import-axe` sur `routeloom audit`.
  - Parseurs natifs **Playwright JSON & JUnit XML** (`ci_parsers.rs`) avec extraction d'indices (`RM-XXX`, `SC-XXX`, routes) et boundary XML strict, pull **Sentry REST** read-only (SSRF strict, token env-only, `dry_run: true` par défaut), et générateur **GitHub Actions + `CODEOWNERS`** sensible à la stack (`routeloom ci init`, `/api/ci/{preview,apply}`).
  - Tour de contrôle unifiée **`IntegrationsView`** (`Pilotage → Intégrations`, `GET /api/integrations/overview`) centralisant les 6 piliers (audit OSS + `axe-core`, CI Playwright/JUnit & Sentry, GitHub Actions/`CODEOWNERS`, BYO-AI, Trackers PM + Hub multi-agents, extraits MCP).
  - Garde ratchet anti-édition directe de `.routeloom/` hors `staged-proposals/`/`local/`, outils MCP **`read_compliance_report`** & **`run_ratchet_check`** (**15** ReadOnly / **16** Propose), bouton **« Approfondir (BYO-AI) »** dans `InteractiveGrillPanel` et gouvernance ADR-0018 par paliers (`Tier 0/1/2` + repli des doublons) dans `ProposalsDrawer`.
  - Profil `[profile.release]` (`lto = "thin"`, `codegen-units = 1`, `strip = true`), cible **`make release`** (`routeloom` + `routeloom-hub`) et `.gitleaksignore` ciblé sur le fixture de test historique.

### Changed

- **Calibrage proportionnel `ergonomics` & détection HMAC (`routeloom-graph`, `routeloom-scanner-nextjs`)** :
  - Scoring `ergonomics` normalisé par rapport au nombre de surfaces actives (`max(10)`), évitant l'écrasement artificiel à `0/100` sur les dépôts de 60–300+ surfaces.
  - Suppression du double préfixe `ACTION ACTION` dans `AuditActionItem` et le brief Markdown d'audit (`format_endpoint_label`).
  - Reconnaissance des gardes cryptographiques HMAC / jetons signés (`timingSafeEqual`, `verifyHmac`, `verifySignature`, `verifySignedToken`, `jwtVerify`, `createHmac`) à travers les helpers locaux importés.
  - Routage de `oxlint`, `eslint`, `biome` et `knip` vers l'axe `ergonomics` plutôt que `truth`.

### Fixed

- **Accessibilité WCAG 2.1 AA Studio (desktop & mobile `375×812`)** : correction du contraste clair/sombre, titre `<h1>` et `label-content-name-mismatch` dans `TopBar`, cibles tactiles `≥ 44×44px` sur `< 640px` (`CanvasView`, `SidebarNav`, `TopBar`, `styles.css`), et retrait d'`opacity-80` sur les compteurs de zone (`0 axe-core`, `0 contrast`, `0 overflow`, `0 touch_target` en sonde CDP live).
- **Hygiène TypeScript & Vite** : 35 erreurs `tsc --noEmit` pré-existantes résolues (`0` erreur) et découpage fonctionnel `manualChunks(id)` sans chunk vide.

### Added (socle antérieur `[Unreleased]`)

- **Pilier C — Intégrations live bout-en-bout : Sync Trackers `Linear`/`GitHub`/`Jira`, Radar `routeloom-hub` live & Ingestion Multi-Stack (`routeloom-server`, `apps/studio`)** :
  - Clients HTTP `reqwest` (`rustls-tls`, timeout 20 s, sans redirection, garde SSRF et refus explicite en `--offline`/`--no-ai` ou identifiants manquants) dans `tracker_sync.rs` avec calcul réel de `live_write_available` : **Linear GraphQL** (`issueCreate` + pull d'état), **GitHub Issues REST** (détection `owner/repo` via `$GITHUB_REPOSITORY` ou `git remote origin`) et **Jira REST v3** (ADF + Basic Auth), persistance des `TrackerLink` dans `.routeloom/tracker/links.toml`, nouvelle route `POST /api/tracker/pull` et boutons **« Synchroniser en live »** / **« Tirer les statuts (Pull) »** dans `SpecsExportView`.
  - Proxy async `hub_client.rs` + stockage hors dépôt `hub-config.json` (`GET /api/hub/status`, `PUT /api/hub/config`, `POST /api/hub/leases` préservant `201 Created` et `409 Conflict`, `DELETE /api/hub/leases/{lease_id}`), bouton live interactif remplaçant la pastille statique dans `CanvasView` et tiroir **`HubRadarDrawer`** (connexion, leases actifs, alertes de collision `409`, ordre de merge PR et journal de provenance).
  - Câblage de `routeloom_scanner_multistack::scan_multistack` dans `run_full_ingestion` (`ingest.rs`) : matérialisation idempotente des routes `Vite`/`SvelteKit`/`Nuxt` dans `.routeloom/surfaces/` + `canvas/layout.toml` en l'absence de surfaces Next.js, et des modèles `Prisma`/`Drizzle` absents du SQL dans `.routeloom/objects/`.

- **Pilier B — Vrai BYO-AI HTTPS (`rustls`), Atelier DA `<iframe>` sandboxé sur surfaces réelles & Radar Registres live (`routeloom-server`, `apps/studio`)** :
  - Transport HTTPS réel `reqwest` (`rustls-tls`, sans redirection, corps borné 4 MiB, filtrage SSRF DNS/métadonnées, garde stricte `--offline`/`--no-ai`) pour `OpenAiCompatibleProvider` (`OpenRouter`, `OpenAI`, `Ollama`, `vLLM`) et `AnthropicProvider` (`/v1/messages`), plus `CliRunnerProvider` (`.env_clear()`) et stockage hors dépôt `AiConfigStore` (`ai-config.json`, rejetant toute clé brute).
  - Nouvelles routes BYO-AI `GET/PUT /api/ai/config`, `POST /api/ai/test`, `POST /api/ai/grill` et `POST /api/ai/art-direction` (rebond maïeutique à 4 directions polarisées avec fallback local déterministe `maieutic-local` clairement tagué).
  - Catalogue Radar étendu à **37 librairies/registres UI & motion**, détection automatique lecture seule `scan_installed_packages` sur les `package.json` du dépôt (`installed` + `installed_version`), et recherche live `GET /api/design/registries/live?q=` (cache hors dépôt 24 h `registry-cache.json` + fallback local).
  - Atelier DA Studio réécrit sur de vraies `Surface` du projet : rendu isolé `<iframe sandbox="allow-scripts" srcDoc>` strictement échappé XSS (`sandboxHtmlBuilder.ts`), remix indépendant 4 couches (`Layout` / `Palette` avec contraste WCAG 2.1 live / `Typo` / `Motion`) écrivant de vrais `DesignToken[]` dans `.routeloom/design/tokens.toml`, rebond maïeutique + panneau **Configuration BYO-AI** dans `ArtDirectionWizard`, et badges **`Déjà installé`** + recherche live dans `RegistryRadarPanel`.

- **Pilier A — Profondeur « Passe au crible » : résolution `var()` WCAG 2.1, audit API/Server Actions 3-hop & sonde DOM live Chrome CDP (`routeloom-scanner-nextjs`, `routeloom-graph`, `routeloom-server`, `routeloom-cli`, `apps/studio`)** :
  - Priorisation des tokens sémantiques et dépendances `var(--...)` dans `scan_design_contract`, résolution récursive sans cycle (profondeur 8) des variables CSS `var(--foo[, fallback])` dans `contrast.rs` avec appariement automatique (`-foreground`, `-fg`/`-bg`, `-text`/`-tint`/`-surface`, `-dark`/`-pale`, texte vs fond primaire) et stockage des couleurs hex/rgb concrètes.
  - Résolution statique 0-1 BFS confinée jusqu'à 3 sauts (max 24 fichiers locaux) des chaînes de gardes d'authentification sur les routes API et les Server Actions (`"use server"` ingérées en `method: "ACTION"` via `scan_nextjs_advanced`), plus attachement des routes parallèles `@slot` / interceptantes `(.)` aux signaux de surface.
  - Sonde DOM headless Chrome via CDP pur Rust (`probe_runner.rs`, zéro nouveau crate, loopback uniquement anti-SSRF, nettoyage `Drop` garanti) auditant mobile `375×812` (débordement horizontal, cibles tactiles `< 44×44px`) et desktop `1280×800` (débordement, accessibilité, contraste calculé WCAG 2.1), exposée via `POST /api/surfaces/{id}/probe-run`, `routeloom probe run <url> [--surface <id>] [--json]` et le bouton **« Lancer sonde DOM live »** dans `InspectorDrawer`.

- **Phase 6 (cible `v0.4.0 opt-in`) — `routeloom-hub`, Signaux Production & Conformité PII/RGPD (`routeloom-hub`, `routeloom-graph`, `routeloom-server`, `routeloom-cli`, `apps/studio`, `deploy/`)** :
  - Nouveau crate optionnel self-hosted **`routeloom-hub`** (éphémère, zéro code source, loopback `127.0.0.1:4780` par défaut, `#![forbid(unsafe_code)]`) : baux sémantiques `POST/GET/DELETE /hub/leases` avec détection de collisions `409 Conflict` et TTL, ordre de merge recommandé (`GET /hub/merge-order`), journal de provenance chaîné `blake3` (`GET /hub/provenance`), healthcheck (`GET /hub/health`), et manifests `deploy/Dockerfile.hub` + `deploy/docker-compose.hub.yml`.
  - Classifieur statique **PII / RGPD** (`compliance.rs`, `GET /api/compliance`, `routeloom compliance export [--format json|md]`) avec comptage des champs sensibles non couverts par RLS, checklist multi-référentiels (`RGPD`, `SOC 2`, `ISO 27001`, `EAA`) et export Markdown Audit Trail.
  - Ingestion opt-in de **signaux production/CI** (`POST /api/signals/ingest`, `routeloom signals import <file.json>`) rattachés aux `Surface` par ID déterministe, et exposition HTTP des **Loom Packs** (`GET /api/loom-packs`, `POST /api/loom-packs/apply`).
  - Enrichissements Studio entreprise : vue **Multi-Domaines (Zones)** + indicateur **`Hub: mode local-first`** dans `CanvasView`, carte **Conformité PII / RGPD & Audit Trail** dans `AuditView`, sélecteur **Synchronisation Multi-Trackers (dry-run)** dans `SpecsExportView`, et section **Loom Packs** dans `CockpitView`.

- **Phase 5 (cible `v0.3.0-alpha.N`) — Scanners Multi-Stack, Loom Packs, Sync Multi-Trackers & Packaging 1-Commande (`routeloom-scanner-nextjs`, `routeloom-scanner-multistack`, `routeloom-store`, `routeloom-ports`, `routeloom-server`, `routeloom-cli`, `packaging/`)** :
  - Détection statique Next.js avancée (`advanced.rs` : Server Actions `"use server"`, Parallel routes `@slot`, Intercepting routes `(.)`/`(..)`/`(...)`).
  - Nouveau crate pur Rust lecture seule **`routeloom-scanner-multistack`** (Vite/React Router, SvelteKit, Nuxt, Prisma, Drizzle, OpenAPI) exposé via `routeloom scan-multistack [--json]`.
  - **Loom Packs** curatés (`saas-b2b`, `ecommerce`, `design-agency`, `rgpd`) dans `routeloom-store` avec application idempotente protégeant les fichiers humains (`routeloom loom-pack list|apply`).
  - Adaptateurs multi-trackers (`Linear`, `GitHub Issues`, `Jira`) avec `TrackerSyncPlan` en dry-run zéro-réseau par défaut et endpoints `GET /api/tracker/providers` + `POST /api/tracker/sync` (refus sécurisé en `--offline` / `--no-ai`).
  - Configuration de distribution 1-commande prête pour `v0.3.0` (`dist-workspace.toml`, `packaging/npm/routeloom/` sans `postinstall`, formule Homebrew `packaging/homebrew/routeloom.rb`, workflow `.github/workflows/release.yml` avec SBOM + Cosign keyless et guide `docs/DISTRIBUTION.md`).

- **Phase 4 (cible `v0.3.0-alpha.N`) — Cliquet Anti-Triche, Contrats Versionnés, Vagues Parallèles (`slice`), BYO-AI & AgentOps (`routeloom-model`, `routeloom-ports`, `routeloom-graph`, `routeloom-server`, `routeloom-mcp`, `routeloom-cli`, `apps/studio`)** :
  - Contrats versionnés avec empreinte `blake3` (`contract_hash`) et classification automatique de complexité (`TaskTier` : `Tier 1 Cadré` / `Tier 2 Multi-couches` / `Tier 3 Architecture`) sur `PageImplementationContract` et `FeatureImplementationContract`, vérifiables via `GET /api/contracts/verify`, `routeloom verify-contract` et l'outil MCP `verify_contract` (31 schémas JSON au total).
  - Moteur **Cliquet Anti-Triche** (`evaluate_ratchet`, `GET /api/ratchet`, `routeloom diff --ratchet [--ci]`) bloquant les régressions de score, l'affaiblissement RLS ou la suppression de gardes API, et signalant les politiques `USING (true)` permissives ou tests Playwright `.skip(`.
  - Découpe déterministe en **vagues parallèles sans collision** (`compute_feature_slices`, `GET /api/slice?zone=`, `routeloom slice <zone>`, outil MCP `read_feature_slices`) exposée dans `SpecsExportView`.
  - Port **BYO-AI** opt-in (`AiProviderPort`, adaptateurs `OpenAiCompatibleProvider` / `CliRunnerProvider` strictement gardés par `--offline`/`--no-ai`, filtrage SSRF/métadonnées et `.env_clear()`), métriques **AgentOps** locales hors dépôt (`AgentOpsStore`, `GET /api/agent-ops`, `POST /api/agent-ops/runs`, `AuditView`) et **Duel de Propositions** (`POST /api/proposals/duel`, `ProposalsDrawer`) produisant un ADR avec `alternatives_rejected`.

- **Phase 3 (cible `v0.3.0-alpha.N`) — Atelier DA Vivant « Anti-Stitch », Radar Librairies & Terrain Réel (`routeloom-model`, `routeloom-graph`, `routeloom-server`, `routeloom-cli`, `apps/studio`)** :
  - Extension TOML-safe de `DesignContract` (`ArtDirectionBrief`, `MotionProfile`, `ApprovedRegistryEntry`, `ExpressivenessLevel` par zone, `canonical_glossary`, `anti_patterns`), `Persona.field_constraints` (`FieldConstraints`) et `Surface.signals` / `Surface.dom_probe_findings` (`SurfaceSignal`, `DomProbeFinding`) — 27 schémas JSON + types TypeScript générés.
  - Catalogue curaté de 10 registres/librairies UI & motion (`GET /api/design/registries`), ingestion terrain (`POST /api/surfaces/{id}/dom-probe`, `POST /api/surfaces/{id}/signals`, CLI `routeloom probe import <file.json>`) et injection automatique des règles DA / expressivité / contraintes terrain / signaux dans `compile_page_contract` et `compile_feature_contract`.
  - Nouveaux onglets **`Atelier DA (3 portes)`**, **`Variantes Live`** (remix 3 couches `layout` / `palette` / `motion` avec `prefers-reduced-motion`) et **`Radar Librairies & Expressivité`** dans `DesignSystemView`, édition `FieldConstraints` dans `ScenariosView`, panneaux `Signaux utilisateurs` & `Sonde DOM` dans `InspectorDrawer` et badges compacts sur `SurfaceNode`.

- **Phase 2 (cible `v0.3.0-alpha.N`, ex-`v0.5`) — Profils d'accompagnement, Sandbox & Digests de Vague, Cycles de vie & Linter SQL Expand/Contract (`routeloom-model`, `routeloom-graph`, `routeloom-scanner-sql`, `routeloom-server`, `routeloom-mcp`, `routeloom-cli`, `apps/studio`)** :
  - Préférences utilisateur hors dépôt (`UserPreferencesStore`, `GET/PUT /api/preferences`) avec 3 profils d'accompagnement (**`Guidé`** / **`Standard`** / **`Expert`**) dans `TopBar`, catalogue pédagogique bilingue métier/technique (`PedagogyTip`), garde socratique (`SocraticGuardDialog`) sur les actions critiques et 4 archétypes Day-0 avec escape hatch CLI/TOML dans `WelcomeView`.
  - Mode **`Sandbox`** (`SurfaceStatus::Sandbox`, 0 blocage CI), double jauge **Incertitude Produit × Blast Radius**, promotion de zone **`POST /api/zones/promote`** (`Sandbox → Existing`) et **Digests de Vague** triés par risque (`GET /api/wave-digests`, `CockpitView`).
  - Machines à états sur les `DomainObject` (`ObjectLifecycle` / `LifecycleTransition`), éditeur compact dans `RulesRlsView` et diagnostic `lifecycle_invalid_transition` (y compris SARIF).
  - Linter statique de migrations SQL **Expand/Contract** (`lint_sql_migrations`, diagnostic `destructive_sql_migration`) intégré dans `/api/audit`, `routeloom audit`, `routeloom-mcp` et `AuditView`.

- **Audit multi-axes « Passe au crible », sécurité API `route.ts`, contraste WCAG 2.1 & Diff sémantique Git (`routeloom-model`, `routeloom-scanner-nextjs`, `routeloom-graph`, `routeloom-store`, `routeloom-server`, `routeloom-mcp`, `routeloom-cli`, `apps/studio`)** :
  - Détection statique des gardes d'authentification (`getUser`, `requireAuth`, `CRON_SECRET`, …), webhooks signés et clients `service_role`/admin sur les `route.{ts,js}` (et helpers locaux 1-hop) persistée dans `DomainObject.endpoint_audits`.
  - Nouveaux diagnostics `api_endpoint_unauthenticated` et `surface_without_e2e`, et rétrogradation en `info` des transitions `scenario_broken_transition` issues d'une surface `auth` (redirection serveur post-auth).
  - Calculateur WCAG 2.1 pur Rust (`contrast.rs` : `#hex`, `rgb`/`rgba`, `hsl`/`hsla`, `oklch`), moteur d'audit 6 axes (`audit.rs` : `security`, `states`, `ergonomics`, `e2e`, `design`, `truth`) avec brief Markdown agent, et diff sémantique Git en lecture seule (`git_ref.rs`, `diff.rs`).
  - Nouvelles interfaces `GET /api/audit`, `GET /api/diff?base=HEAD`, outil MCP `read_audit_report`, commandes CLI `routeloom audit [--format text|md|json] [--min-score N]` et `routeloom diff [base_ref] [--format text|md|json]`.
  - Vue Studio **`Audit & Santé`** (`AuditView.tsx`) avec score global, 6 axes filtrables, file d'actions priorisées, tableau API `route.ts`, routes sans E2E et diff Git ; section **Contraste WCAG 2.1** dans `DesignSystemView` ; colonne **E2E** + filtre **`Sans E2E`** dans `MatrixView` ; tri naturel des ADR + rendu `InlineMarkdown` sûr dans `DecisionsView` et le Walkthrough HUD.

- **Scanners statiques ADR Markdown & Scénarios E2E Playwright (`routeloom-scanner-nextjs`, `routeloom-server`, `routeloom-cli`)** :
  - `scan_adr_decisions` (`adr.rs`) : découvre et parse les ADR (`docs/adr/`, `adr/`, `docs/decisions/`) en lecture seule (`code`, `title`, `status`, `statement`, `rationale`, `alternatives_rejected`, `depends_on_codes`), avec upsert idempotent anti-cycle et protection des éditions humaines (`origin != "scanner-adr"`).
  - `scan_e2e_scenarios` (`e2e.rs`) : analyse statiquement via `oxc_parser` les specs Playwright (`*.spec.{ts,tsx,js,mjs}`, `*.e2e.*`) et leurs helpers locaux 1-hop pour reconstruire les parcours ordonnés reliés aux Surfaces connues (`E2E-001`, …) et jouables immédiatement via **Walkthrough (`W`)**.
- **Canvas spatial 2D & notes adhésives persistantes (`routeloom-model`, `apps/studio`)** :
  - Connexions interactives entre cartes (`ConnectionMode.Loose`, poignées `state:<key>` agrandies, `onConnect` persistant les transitions `navigation`), édition/suppression via `CanvasEdgePopover` et raccourcis `Delete`/`Backspace`/`Escape`.
  - Cadres de zone non interactifs (`CanvasZoneFrame`) en vue `Toutes`, `<MiniMap />` dimensionnée et lisible (81+ nœuds), recherche rapide **« Aller à une page… »**, auto-`fitView` et pile locale Annuler/Rétablir (`⌘Z`/`⌘⇧Z`, `Ctrl+Z`/`Ctrl+Shift+Z`, max 20 entrées).
  - Notes adhésives `CanvasNote` persistées dans `.routeloom/canvas/layout.toml` (exclues de `rev_hash`) avec bouton **`+ Note`** centré sur la vue, édition texte/couleur (`amber`/`blue`/`green`/`rose`), suppression et filtrage par zone.
- **Atelier Wireframe visuel & Grill-me interactif (`apps/studio`)** :
  - Rendu maquette basse-fidélité des 10 blocs sémantiques (`BlockVisualCard`), coque navigateur/mobile avec toggle **`Desktop` / `Mobile`**, simulation des 5 états (`Normal`, `Vide`, `Chargement`, `Erreur`, `Non autorisé`), réorganisation glisser-déposer (`P1/P2/P3`), layout `Split` sans troncature et inspecteur latéral `BlockInspectorPanel`.
  - Panneau `InteractiveGrillPanel` permettant de transformer chaque réponse en 1 clic en `Décision` (`DEC-XXX`), `Règle métier` (`RM-XXX`), mise à jour d'`Intention` ou ajout d'un `bloc P2` avec badges de confirmation inline.
- **Onboarding guidé Day-0 (`WelcomeView.tsx`)** :
  - Action **« Générer un parcours initial (3 écrans reliés) »** créant `DEC-001`, 1 Persona et 3 Surfaces fantômes reliées (`Entrée → Liste → Détail`) disposées de gauche à droite sur le Canvas.
- **Score de préparation & Contrats de Feature multi-surfaces (`routeloom-model`, `routeloom-graph`, `routeloom-server`, `routeloom-mcp`, `routeloom-cli`, `apps/studio`)** :
  - Nouveaux contrats `FeatureReadinessSummary` et `FeatureImplementationContract` (22 schémas JSON au total) exposés en HTTP (`GET /api/readiness`, `GET /api/feature-contract?zone=<zone>`), CLI (`routeloom pack feature-contract <zone> [--json]`) et MCP (`read_feature_contract`).
  - Badges **`Prêt à coder · XX%`** et bouton **`Contrat Feature`** sans navigation sur les cartes de zone du `Cockpit`, plus section **`Contrats de Feature par zone`** dans `SpecsExportView`.

### Fixed

- Favicon SVG inline (`data:image/svg+xml`) dans `apps/studio/index.html` pour éliminer l'erreur console HTTP 404 sur `/favicon.ico` (compatible CSP `img-src 'self' data:`), et corrections d'ergonomie en revue live (dimensionnement `<MiniMap />`, placement `+ Note`, hauteur minimale `InteractiveGrillPanel` et empilement `P3` en mode `Split`).

- **Canvas orienté flux & sous-zones agnostiques (`routeloom-scanner-nextjs`, `routeloom-graph`, `routeloom-server`, `apps/studio`)** :
  - Détection post-scan générique de sous-zones (`refine_subzones`) lorsqu'un sous-préfixe statique regroupe une sous-application distincte (`>= 4` pages, `>= 3` enfants statiques distincts, `>= 4` pages sœurs restantes), sans aucun nom codé en dur.
  - Layout topologique déterministe gauche → droite par bande de zone (`compute_flow_layout`, `POST /api/layout/flow`) et bouton **« Réorganiser en flux »** dans le Canvas.
- **Suivi de refonte V1 ↔ V2 (`routeloom-model`, `routeloom-graph`, `routeloom-server`, `apps/studio`)** :
  - Relation optionnelle `replaces_surface_id` sur `Surface` et rapport `RedesignParityReport` (`GET /api/parity`) avec détection automatique de paires candidates entre sous-zone et zone parente, score pondéré (`états` / `objets` / `règles` / `sorties métier`), badge `V2 · XX%` sur les cartes Canvas et panneau d'arbitrage dans `InspectorDrawer`.
- **Contrat Design System & Tokens vivant (`routeloom-model`, `routeloom-store`, `routeloom-scanner-nextjs`, `routeloom-server`, `apps/studio`)** :
  - Scanner CSS pur Rust en lecture seule (`scan_design_contract`) extrayant les variables `:root` / `@theme` / `.dark`, le résumé `DESIGN.md` et les primitives UI détectées vers `.routeloom/design/tokens.toml` (`GET/PUT /api/design`), avec watcher temps réel et nouvelle vue Studio **`Design`** (nuancier sécurisé, filtres, recherche, copie `var(--...)` et export Markdown).
- **Page IA V2 & Contrat de Page prêt à coder (`routeloom-scanner-nextjs`, `routeloom-graph`, `routeloom-mcp`, `routeloom-cli`, `routeloom-server`, `apps/studio`)** :
  - Séparation hop 0/1 (`direct_object_refs`) vs hop 2 (`object_refs` hérités via helpers partagés) pour réduire fortement le bruit dans le classement `Pivot / Satellite / Technical` et l'inspecteur, avec filtre **« Directs uniquement »**.
  - Compilateur `compile_page_contract` générant un brief Markdown autonome prêt pour un agent codeur (route, archétype, architecture `P1/P2/P3`, objets directs, matrice RLS, règles `RM-XXX`, états UI manquants, navigation et tokens Design System), exposé en HTTP (`GET /api/surfaces/{id}/page-contract`), CLI (`routeloom pack page-contract <surface_id>`), MCP (`read_page_contract`) et bouton **« Copier Contrat de Page »** dans l'Atelier Wireframe.

## [0.2.0] - 2026-12-23

Deuxième version **stable** (`main`, canal `stable`) de RouteLoom — regroupant le **MVP fonctionnel complet**, le **Moteur d'ingestion fidèle (4 lots)** et l'**Atelier Page IA (`P1 / P2 / P3`)**.

### Summary

- **Design, parcours & sécurité live** : Matrice des trous V1, Wireframe sémantique 10 blocs & split loopback, proxy d'authentification `*.localhost` chiffré AEAD (`ChaCha20Poly1305`) avec simulateur 4 états, Personas/Lentille Canvas, Scénarios d'usage & Walkthrough `W` pas-à-pas.
- **Gouvernance métier & compilation produit** : Règles métier `RM-XXX`, Objets métier & matrice RLS, Passe Sécurité Fonctionnelle (`rls_ui_asymmetry`, `object_missing_rls`, `rule_unbound`, `stale_tracker_ticket`), export CI SARIF 2.1.0, compilateur `SPEC.md` / `ROADMAP.md` / backlog JSON Linear (`--only-gaps` par zone).
- **Moteur d'ingestion fidèle (`routeloom-scanner-nextjs`, `routeloom-scanner-sql`)** : zones auto-détectées + masquage navigation globale (`navigation_chrome`), détection AST réelle des états & `middleware.ts`, parser SQL chronologique pur Rust avec support des boucles PL/pgSQL `DO $$ FOREACH`, extracteur de rôles TypeScript (`persona_draft`), API routes, Server Actions, surfaces `off-app/email` et Pack d'ingestion MCP (`≤ 3 000` tokens).
- **Page IA & performance à grande échelle** : classement **`Pivot` / `Satellite` / `Technical`**, pré-composition **`P1 / P2 / P3`**, jauge **Budget Cognitif**, **Lentille Persona intra-wireframe**, **questions Grill-me** ciblées, Pack Page IA MCP (`read_page_ia_pack`), `UpdateWireframe` en quarantaine et pagination complète de l'UI Studio (`Règles`, `Specs`, `Diagnostics`, `Tickets`).

### Added

- **Page IA & Organisateur d'information intra-page V0.7 (`routeloom-model`, `routeloom-graph`, `routeloom-mcp`, `routeloom-server`, `routeloom-cli`, `apps/studio`)** :
  - `WireframeBlock` enrichi (`placement`, `target_surface_id`, `graph_refs`, `hidden_for_personas`), `ProposalKind::WireframeProposal` / `ProposalPatch::UpdateWireframe` (avec promotion `Intention → Wireframe`), et schéma JSON `page-ia-blueprint.schema.json`.
  - Moteur déterministe `analyze_page_ia` classant les objets liés en **`Pivot` / `Satellite` / `Technical`**, pré-composant un squelette **`P1 / P2 / P3`** (budget `P1 ≤ 3` blocs, `≤ 1` CTA primaire), calculant le **Budget Cognitif** (`Calme` / `Dense` / `Surchargé`), les aperçus par Persona (`visible` / `lecture seule` / `masqué`), et des **questions Grill-me** ciblées par archétype.
  - Nouveaux diagnostics d'ergonomie intra-page (`surface_cognitive_overload`, `wireframe_unrepresented_rule`, `wireframe_orphan_block`).
  - Pack Page IA compact (`≤ 2 500` tokens) exposé en MCP (`read_page_ia_pack`), HTTP (`GET /api/surfaces/{id}/page-ia`, `GET /api/packs/page-ia/{id}`), CLI (`routeloom pack page-ia <surface_id> --json`) et dans le Studio (**Atelier Wireframe** : bandeau Budget Cognitif, **Composer depuis le graphe**, **Lentille Persona intra-wireframe**, panneau **Objets classés & Grill-me**, prévisualisation `wireframe_proposal`).
- **Support PL/pgSQL `DO $$ FOREACH ... IN ARRAY ... LOOP` (`routeloom-scanner-sql`)** : dépliage générique des boucles dynamiques `EXECUTE format(...)` pour `ENABLE/DISABLE ROW LEVEL SECURITY` et `CREATE POLICY` afin d'éliminer les faux négatifs `RLS désactivée`.

### Changed

- **Signal propre & performance V0.6.3 (`routeloom-graph`, `apps/studio`)** :
  - Réduction des fausses alertes `rls_ui_asymmetry` sur `via direct object_refs` pour les Personas dont l'accès UI n'est pas encore configuré explicitement ; regroupement des tickets `tests` `rls_ui_asymmetry` par Surface dans `compiler.rs`.
  - Pagination de la sidebar **Objets métier** (`30` lignes) et recherche/limite `20` surfaces dans `RuleEditor` (`RulesRlsView.tsx`).
  - Pagination des **Diagnostics** (`25`), **Tickets** (`30`) et du bandeau **Passe Sécurité Fonctionnelle** (`10`).

- **Moteur d'ingestion fidèle V0.6 — Lot 1 : Frontend, zones & navigation globale (`routeloom-scanner-nextjs`, `routeloom-graph`, `routeloom-server`, `apps/studio`)** :
  - Zones automatiques depuis les *Route Groups* Next.js (`extract_zone`), auto-layout déterministe groupé par zone dans `.routeloom/canvas/layout.toml` (préservant les nœuds déplacés manuellement), pills de filtre par zone et badges `zone` / `Entrée externe` / `Email` sur les cartes Canvas.
  - Distinction `EdgeKind::NavigationChrome` (liens de `layout.*` et composants de navigation partagée) vs `EdgeKind::Navigation` métier, avec toggle **« Masquer nav globale »** (activé par défaut au-delà de 25 liens chrome).
  - Détection AST réelle des états & auth : `middleware.{ts,tsx,js,mjs}` / `proxy.{ts,js}` (`MiddlewareAuthInfo`), redirections auth élargies, `<Suspense>`/`Skeleton`/`isLoading`, branches d'état vide (`Empty`/`length === 0`/`isEmpty`), qualification `StateCoverage::Na` sur les pages statiques publiques et d'auth, suppression des faux `OrphanSurface` sur les entrées externes (`[token]`, `[sig]`, `confirm`, `oauth`) et surfaces `off_app`, et titres lisibles sans répétition `Detail Detail`.
- **Moteur d'ingestion fidèle V0.6 — Lot 2 : Scanner SQL/RLS & rôles candidats (`routeloom-scanner-sql`, `routeloom-server`, `apps/studio`)** :
  - Nouveau crate pur Rust **lecture seule** (zéro dépendance externe SQL, zéro connexion BDD) rejouant chronologiquement les migrations `.sql` (`CREATE TABLE`, `ALTER TABLE`, `ENABLE`/`DISABLE ROW LEVEL SECURITY`, `CREATE POLICY`/`DROP POLICY`, `CREATE TYPE ... AS ENUM` / `ALTER TYPE`) et extrayant les rôles TypeScript (`oxc_parser`).
  - Upsert des `DomainObject` (`table_name`, `rls_enabled`, `fields`, `raw_policies`), hydratation automatique de `rls_matrix` via `compute_rls_for_role` et émission de propositions en quarantaine `persona_draft` (`CreatePersona`) validables en 1 clic ou en lot (*« Tout accepter »*) dans `ProposalsDrawer`.
- **Moteur d'ingestion fidèle V0.6 — Lot 3 : API routes, Server Actions & Surfaces email hors-app (`routeloom-scanner-nextjs`, `routeloom-graph`, `apps/studio`)** :
  - Scan des routes `app/**/api/**/route.{ts,js}` (`endpoints` rattachés aux `DomainObject`), propagation 2-hop des `'use server'` actions vers `surface.object_refs`, détection directe d'asymétrie `rls_ui_asymmetry` via `object_refs`, et création automatique des surfaces hors-app `email://...` (`OffAppChannel::Email`, `BindingOrigin::ScannerEmail`) reliées aux routes cibles.
  - Affichage des `Objets métier liés` cliquables dans `InspectorDrawer`.
- **Moteur d'ingestion fidèle V0.6 — Lot 4 : Pack d'ingestion MCP & compilation delta (`routeloom-graph`, `routeloom-mcp`, `routeloom-cli`, `routeloom-server`, `apps/studio`)** :
  - Pack d'ingestion compact (`≤ 3 000` tokens) exposé en MCP (`read_ingestion_pack`), HTTP (`GET /api/packs/ingestion`), CLI (`routeloom pack ingestion --json`) et dans le Studio (*« Copier Pack d'ingestion (Agent/MCP) »*), plus validation/application des patches `CreatePersona`, `CreateBusinessRule`, `CreateScenario`.
  - **Compilation orientée travail restant (`--only-gaps` / `?only_gaps=true`)**, regroupement des tickets `front` du Jalon 2 par zone (`### Zone : ...` + label `zone:<zone>`), et vue lisible structurée React (sans `dangerouslySetInnerHTML`) dans `SpecsExportView`.

### Changed

- **Polish V0.6.1 à grande échelle (`routeloom-scanner-sql`, `routeloom-server`, `apps/studio`)** :
  - Filtrage par mot entier (`contains_role_word` / `contains_auth_word`) dans `ts_roles.rs` et `sql_parser.rs` + suppression de l'extraction des champs `TSTypeLiteral` et `Record<string, ...>` génériques pour éliminer les faux positifs de `persona_draft`.
  - Grille auto-layout Canvas élargie à **6 colonnes** (`CARDS_PER_ROW = 6`).
  - Recherche rapide + filtre **`RLS−`** dans `RulesRlsView` et `SpecReadableView`, filtre **`Trous uniquement`** et pagination initiale à **25 lignes** (*« Afficher tout »*) dans `SpecReadableView`.

- **Matrice des trous V1 (`apps/studio`)** : vue transversale *Surfaces × 5 états* avec KPIs de couverture `tabular-nums`, filtres (recherche, *Trous uniquement*, fidélité, archétype), progression 1-coup des cellules (`missing → draft → covered → n/a`), édition inline de la fidélité/archétype et saut direct vers le Wireframe.
- **Wireframe sémantique & split côte à côte (`apps/studio`, `routeloom-server`)** : atelier de 10 blocs structurels typés avec squelettes par archétype, silhouettes basse fidélité, édition complète (`label`, `priority`, `intent`, `constraint`), barre de fidélité progressive, prévisualisation locale strictement **loopback** (`http://127.0.0.1:*` / `http://localhost:*`) protégée par validation client et directive CSP `frame-src 'self' http://127.0.0.1:* http://localhost:*; frame-ancestors 'none'`, plus compteur de blocs sur les cartes Canvas et dans l'Inspecteur.
- **Personas, Lentille Canvas, Scénarios d'usage & Walkthrough `W` (`routeloom-model`, `routeloom-store`, `routeloom-graph`, `routeloom-server`, `apps/studio`)** : stockage TOML canonique dans `.routeloom/personas/` et `.routeloom/scenarios/` (rétro-compatible V0.1), matrice d'accès par Surface (`allowed`/`restricted`/`paid`/`blocked`), Lentille Persona sur le Canvas, linter d'ergonomie `petgraph` (`scenario_empty`, `scenario_blocked_step`, `scenario_missing_step_state`, `scenario_broken_transition`), packs de contexte N1/N2/N3 étendus aux Personas/Scénarios, API REST CRUD `/api/personas` & `/api/scenarios`, onglet **Parcours** et mode **Walkthrough (`W`)** pas-à-pas à rythme humain (`←`/`→`/`Échap`).
- **Proxy d'authentification `*.localhost` & cookie jar chiffré AEAD (`routeloom-server`, `apps/studio`)** : profils de preview isolés par sous-domaine loopback (`<profil>.localhost:<port>`), coffre-fort de session local chiffré AEAD, connexion assistée `/login`, purge de cookies en 1 clic et simulateur zéro-code à 4 états (`Normal`, `Chargement`, `Erreur 500`, `403`) directement intégré à l'atelier **Wireframe**.
- **Règles métier `RM-XXX`, Objets/RLS & Passe Sécurité Fonctionnelle (`routeloom-model`, `routeloom-store`, `routeloom-graph`, `routeloom-server`, `apps/studio`)** : gestion CRUD des règles normatives (`must`/`should`/`info`) et des objets métier (champs typés, endpoints, matrice CRUD Personas × RLS), diagnostics automatisés (`rls_ui_asymmetry`, `object_missing_rls`, `rule_unbound`, `stale_tracker_ticket`), protection `dirty` contre les rafraîchissements SSE et raccourcis `RM-XXX` cliquables dans l'Inspecteur et la palette `⌘K`.
- **Compilateur Specs / Roadmap / Linear & Traçabilité (`routeloom-graph`, `routeloom-server`, `apps/studio`)** : nouvel onglet **Specs & Export** compilant `SPEC.md`, `ROADMAP.md` et un backlog JSON compatible Linear hors-ligne (`dry_run: true`, téléchargement Blob local), gestion des liens de traçabilité `TrackerLink` et badge ambre *« Ticket d'évolution suggéré »* dès qu'une entité liée devient obsolète.
- **CLI SARIF 2.1.0 & commande `compile` (`routeloom-cli`)** : export des diagnostics produit/sécurité au format SARIF 2.1.0 pour intégration CI/CD et sous-commande `compile` générant de façon déterministe le bundle produit hors-ligne.

## [0.1.0] - 2026-12-23

Première version **stable** (`main`, canal `stable`) de RouteLoom — *Compilateur de Vérité Produit* Git-natif, local-first et open source (Apache-2.0).

### Summary

- **Cœur Rust & vérité unique** : `routeloom-model`, `routeloom-store` (TOML canonique LF, écritures atomiques, verrou `fs2`, confinement des chemins/symlinks) et `routeloom-graph` (`petgraph`, cascade *À réconcilier* en RAM via `rev_hash` `blake3`, *Blast Radius* BFS, Packs de contexte **N1 / N2 / N3**).
- **Scanner Next.js App Router & monorepo** : analyse statique AST en lecture seule (`oxc_parser`/`oxc_resolver`), auto-détection `apps/*/src/app` & `packages/*/src/app` avec remontée au `tsconfig.json` local, denylist immuable.
- **Studio 2D Atomize 3.4 embarqué** : React 19 + `@xyflow/react` + Tailwind v4, thème Clair/Sombre/Système, polices SIL OFL-1.1 auto-hébergées hors-ligne (`font-src 'self'`, `assetsInlineLimit: 0`), double accueil Grill 5 cartes / scan, liaison Décision ↔ Surface dans l'Inspecteur, file calme Propositions (`A`/`E`/`R`) et palette `⌘K`.
- **Daemon local & pont MCP `stdio`** : serveur `axum` loopback `127.0.0.1` (`Host`/`Origin`/`Sec-Fetch-Site`, jeton CSPRNG 256-bit, `daemon.json` `0600`), 6 outils MCP typés (`--mcp-mode read-only`), quarantaine locale stricte et migration `superseded_by` lors de la réconciliation.
- **Qualité & supply chain** : E2E V0.1 vérifié, dogfooding lecture seule validé sur un vrai monorepo Next.js (77 surfaces, 305 arêtes, 0 warning en 1,74 s), CI `cargo-deny` / `cargo-audit`, `pnpm audit` à 0 vulnérabilité.

## [0.1.0-rc.2] - 2026-12-23

### Added

- **Refonte Studio « Atomize 3.4 » (`apps/studio`)** : architecture CSS 3 couches ([`tokens.css`](./apps/studio/src/tokens.css), [`styles.css`](./apps/studio/src/styles.css)) avec modes Clair/Sombre/Système (`ThemeToggle`), primitives UI réutilisables (`Button`, `Chip`, `InfoNote`, `FeatureIcon`, `Kbd`), polices SIL OFL-1.1 auto-hébergées hors-ligne (`Open Sauce Two`, `Radio Canada Big Variable`, `JetBrains Mono Variable`), directive CSP `font-src 'self'` et `assetsInlineLimit: 0`.
- **Auto-détection monorepo Next.js (`routeloom-scanner-nextjs`)** : découverte sécurisée des sous-apps `apps/*/src/app`, `apps/*/app`, `packages/*/src/app` et `packages/*/app` lorsque la racine ne contient pas d'App Router direct, avec `ConfinedResolver::for_app_root` remontant au `tsconfig.json` local pour résoudre les alias `@/*`.
- **Rattachement Décision ↔ Surface dans l'Inspecteur (`apps/studio`)** : section *Décisions rattachées* permettant de lier/délier des Décisions actives à une Surface depuis `InspectorDrawer`, plus rendu propre des extraits `` `code` `` inline dans l'intention d'une Surface.

### Fixed

- **Migration `superseded_by` lors de la réconciliation (`routeloom-server`)** : `POST /api/surfaces/{id}/reconcile` suit désormais la chaîne `superseded_by` (protégée contre les boucles) pour migrer `validated_refs` vers la Décision active de remplacement au lieu de perdre le lien normatif.
- **Lisibilité du Canvas (`apps/studio`)** : grille par défaut élargie à `360×220` et `fitViewOptions={{ padding: 0.22 }}` pour aérer les libellés d'arêtes et préserver la marge au-dessus de la barre flottante.

## [0.1.0-rc.1] - 2026-12-23

### Added

- **Modèle & contrats (`routeloom-model`, Lot 1 & 1.1)** : identifiants ULID Crockford Base32 immuables, `rev_hash` `blake3` (8 hex), export déterministe de 10 JSON Schemas (`docs/schemas/v1/`) et bindings TypeScript vérifiés (`apps/studio/src/generated/` + `index.ts`), `rust-toolchain.toml`, `deny.toml` et `Makefile` (`make check`).
- **Stockage & graphe produit (`routeloom-store`, `routeloom-graph`, Lot 2)** : TOML canonique LF trié, écritures atomiques, verrou `fs2`, confinement des chemins/symlinks, parsing résilient avec ligne/colonne exacte, watcher debouncé 120 ms, `StableDiGraph` séparant arêtes normatives et topologiques, calcul en RAM de `StaleStatus` (*À réconcilier*), `MissingRef`, cycles normatifs (`tarjan_scc`), `simulate_blast_radius` (BFS), `run_diagnostics` et Packs de contexte **N1 / N2 / N3**.
- **Ports, scanner Next.js & CLI (`routeloom-ports`, `routeloom-scanner-nextjs`, `routeloom-cli`, Lot 3)** : trait agnostique `ScannerPort`, scanner lecture seule `ignore` + `oxc_parser 0.164` + `oxc_resolver 11` (confinement `canonicalize`, denylist `.env*`/`.pem`/`.key`/`.git/`/`.routeloom/local/`, héritage `loading`/`error`/`not-found`/`unauthorized`, résolution 1-hop `@/`), fixture `examples/demo-saas` (13 pages) et CLI `init` / `scan [--apply]` / `check` / `pack`.
- **Daemon local & serveur MCP (`routeloom-server`, `routeloom-mcp`, Lot 4)** : API REST complète + SSE (`Last-Event-ID`) sur `127.0.0.1` avec garde-fous `Host`/`Origin`/`Sec-Fetch-Site`, jeton CSPRNG 256-bit, `daemon.json` `0600`, limite `1 MiB` ; pont MCP `stdio` JSON-RPC 2.0 (6 outils typés, `--mcp-mode read-only`, rate limiter `60 req/min`, limite `64 KiB`, quarantaine locale stricte) ; commandes CLI `dev`, `mcp`, `proposal stage`.
- **Studio 2D calme (`apps/studio`, Lot 5)** : React 19 + Vite + `@xyflow/react` + Tailwind v4 + Zustand (palette clair/sombre WCAG AA, double accueil Grill 5 cartes / scan Next.js, zoom sémantique 3 paliers + 5 `<Handle id="state:*">` permanents, Arbre de Décisions + *Blast Radius* ambre, file calme Propositions `A`/`E`/`R`, palette `⌘K` sur `<dialog>` natif), tests Vitest et embarquement dans le binaire via `rust-embed`.
- **Assurance qualité & supply chain (Lot 6)** : suite E2E couvrant les 3 critères de sortie V0.1 (`< 5 s`, diff Git 1-fichier, Pack `< 3 000` tokens sans Décision remplacée et zéro pollution `git status`), job CI `supply-chain` (`cargo-deny` + `cargo-audit`) et `pnpm audit` propre.
- **Gouvernance & documentation** : `GLOSSARY.md`, `ADR-0001` à `ADR-0014`, `SECURITY.md` (Threat Model), `CONTRIBUTING.md`, `OPEN_CORE_PLEDGE.md`, `docs/ROADMAP.md`, `docs/specs/` et archives `docs/discovery/`.
