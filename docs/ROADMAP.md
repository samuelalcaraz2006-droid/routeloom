# RouteLoom — Feuille de Route Master (9 Thèmes, Phases 1 → 6)

> **Statut** : Plan de livraison officiel issu de la synthèse [`discovery/SWARM_BRAINSTORM.md`](./discovery/SWARM_BRAINSTORM.md) et des ADR [`0001` à `0019`](./adr/).  
> **Versionnement & Canaux** : SemVer 2.0.0 calme pré-1.0 ([`ADR-0014`](./adr/0014-git-staging-semver-release-workflow.md)) — les versions paquets restent en **`0.2.x`** / **`0.3.0-alpha.N`** sur `staging` jusqu'au jalon groupé **`v0.3.0`**.  
> **Invariants non négociables** : Apache-2.0, 100 % open-source et agnostique, local-first & Git-native (`.routeloom/` = vérité officielle unique), zéro télémétrie, zéro exécution du code cible, travail local sur `staging` (aucun `git push` sans accord explicite).

---

## Politique de diffusion (calme pour les utilisateurs)

| Canal | Branche source | Format de version | Fréquence & public |
| :--- | :--- | :--- | :--- |
| **Pré-production (`canary` / opt-in)** | `staging` | `0.2.x`, `v0.3.0-alpha.N`, `v0.3.0-rc.N` | Au fil des phases validées ; réservé aux tests terrain et contributeurs |
| **Production (`stable` / défaut)** | `main` | `v0.3.0`, `v0.4.0` *(puis `v1.0.0`)* | Releases groupées et testées en pré-prod ; zéro bruit de mise à jour |

---

## Socle stable déjà publié (`v0.1.0` → `v0.2.0`)

- **`v0.1.0` — Cartographe vivant & Vérité unique** : workspace Cargo (`model`, `store` TOML canonique, `graph` `petgraph`, `ports`, `scanner-nextjs`, `server` `axum` + SSE, `mcp` `stdio`), Studio React Flow, Arbre de Décisions + cascade **À réconcilier** (`blake3`), Packs N1/N2/N3, Propositions en quarantaine locale.
- **`v0.2.0` — Fidélité progressive, Previews auth, Ingestion fidèle & Page IA** : Wireframe sémantique (~10 blocs typés), reverse-proxy `axum` durci (`*.localhost`, Cookie Jar hors-dépôt `$XDG_DATA_HOME/routeloom/`), Personas & Lentille, Scénarios & Walkthrough (`W`), Matrice des trous, Règles métier (`RM-XXX`), Objets métier & RLS SQL (`scanner-sql`), `routeloom check --ci` (SARIF), Page IA `P1/P2/P3`.

---

## Phases de la Roadmap Master (9 Thèmes)

| Phase | Cible SemVer | Nom | Thèmes | Valeur débloquée |
| :--- | :--- | :--- | :--- | :--- |
| **Phase 1** | `v0.3.0-alpha.N` *(livré sur `staging`)* | **Flux, Design Tokens, Parité & Audit 6 axes** | Socle `v0.3` | Sous-zones & layout topologique, parité V1↔V2, Contrats Page/Feature, scanners ADR/E2E, audit API `route.ts`, WCAG 2.1, diff Git. |
| **Phase 2** | `v0.3.0-alpha.N` *(livré sur `staging`)* | **Accessibilité, Truth-Driven & Invariants Data** | 1, 2, 4 | Débutant Jour-1 ↔ Dev 20 ans d’XP, zones `sandbox`, cycles de vie métier & migrations SQL sûres. |
| **Phase 3** | `v0.3.0-alpha.N` *(livré sur `staging`)* | **Atelier DA Vivant « Anti-Stitch » & Terrain Réel** | 9, 9 bis, 3 | DA maïeutique, variantes live remixables, vraies librairies actuelles, budget d’expressivité & contraintes terrain. |
| **Phase 4** | `v0.3.0-alpha.N` *(livré sur `staging`)* | **Gouvernance Anti-Triche, Contrats Versionnés & AgentOps** | 5, 6 | Cliquet anti-triche, `contract_hash`, découpage parallèle `slice`, `AiProviderPort` BYO-AI & routage `TaskTier`. |
| **Phase 5** | **`v0.3.0`** *(livré sur `staging`, pré-release)* | **Distribution 1-Commande, Sync Trackers & Écosystème** | 8 | Magie `< 10s` via `npx routeloom`/Homebrew, Linear bidirectionnel, Loom Packs & scanners multi-stacks. |
| **Phase 6** | **`v0.4.0`** *(livré sur `staging`, opt-in)* | **Hub 100+ Agents, Prod Vivante & Conformité RGPD** | 5 (temps réel), 7 | `routeloom-hub` self-hosted (`Semantic Leases`, Radar Live), boucle Sentry/CI → Canvas, PII/RGPD & Audit Trail. |
| **Fédération OSS** | `ADR-0019` *(livré sur `staging`)* | **Moteurs Open Source Fédérés, Centralisation CI & Tour de Contrôle** | 4, 5, 7 | `sqlparser` AST Postgres, SARIF 2.1.0 + Lighthouse/Knip v6/Squawk 2.75/`axe-core` CDP, runner CLI safe (`gitleaks`/`osv-scanner`/`oxlint`/`knip`/`squawk`), Playwright/JUnit/Sentry pull, `routeloom ci init`, `IntegrationsView`, MCP 15/16, WCAG mobile `44×44px` (`0` finding), `ergonomics` proportionnel, `make release`. |
| **Post-terrain** | **`v1.0.0`** | **Stabilisation 1.0** | — | Réservé à la stabilisation après **≥ 1 mois d’usage réel** sur `v0.3.x` / `v0.4.x` sans régression bloquante. |

---

### Phase 1 (`v0.3.0-alpha.N`) — Flux, Design Tokens, Parité V1↔V2 & Audit 6 axes *(livré sur `staging`)*

- Sous-zones agnostiques, layout topologique, parité redesign V1↔V2, scanner tokens CSS/UI primitives, notes adhésives Canvas, Wireframe visuel & Grill-me interactif, Contrats de Page et de Feature, scanners ADR Markdown & Playwright E2E.
- « Passe au crible » : audit statique sécurité API `route.ts` (guards, webhooks, `service_role`), moteur d’audit 6 axes + brief Markdown agent, calculateur de contraste WCAG 2.1 pur Rust, diff sémantique Git (`routeloom diff`), vue Studio **Audit & Santé**, colonne E2E dans la Matrice.

### Phase 2 (`v0.3.0-alpha.N`) — Accessibilité Débutant ↔ Senior, Méthodologie Truth-Driven & Invariants Data *(livré sur `staging`)*

- **Lot 2.1 — Profils d’accompagnement & Pédagogie 15s *(Thème 1, [`ADR-0015`](./adr/0015-guidance-profiles-and-dual-semantic-layer.md))*** :
  - Préférence locale hors-Git **`Guidé` / `Standard` / `Expert`** (`$XDG_DATA_HOME/routeloom/`) + switcher dans `TopBar`.
  - Double couche sémantique (identifiants techniques exacts en TOML/CLI/MCP ; français courant + bloc « Comprendre en 15s » en mode `Guidé`).
  - Garde-fou socratique ciblé avant d’ignorer un risque irréversible (`0` friction en `Expert`).
  - 4 Archétypes Jour-0 opt-in (*SaaS B2B multi-tenant*, *E-commerce*, *Outil interne*, *Marketplace*) + escape hatch CLI/TOML direct.
- **Lot 2.2 — Boucle Truth-Driven & Zones `sandbox` *(Thème 2, [`ADR-0016`](./adr/0016-truth-driven-sandbox-and-lifecycle-invariants.md))*** :
  - Statut **`sandbox`** sur surfaces/zones (POC, kit de refonte) : informatif pur (0 blocage CI) jusqu’à promotion en `existing`.
  - Computed Readiness + double jauge **Incertitude Produit** × **Blast Radius** + **Digests de Vague** regroupés par Zone et triés par risque.
- **Lot 2.3 — Machines à états, Migrations `Expand/Contract` & Invariants *(Thème 4, [`ADR-0016`](./adr/0016-truth-driven-sandbox-and-lifecycle-invariants.md))*** :
  - **`lifecycle`** sur `DomainObject` (`initial_state`, `states`, `terminal_states`, `transitions`, rôles, `RM-XXX`, effets de bord) + diagnostics de transitions invalides ou états morts.
  - Linter statique de migrations SQL destructives (`DROP TABLE/COLUMN`, `RENAME`, `NOT NULL` sans default, `ALTER COLUMN TYPE`) croisé avec les surfaces actives.
  - Invariants opérationnels automatiques (idempotence paiement/envoi, verrou optimiste, centimes/UTC, **4 profils de stress**) injectés dans les Contrats de Page et de Feature.

### Phase 3 (`v0.3.0-alpha.N`) — Atelier DA Vivant « Anti-Stitch » & Terrain Réel

- **Lot 3.1 — Atelier DA Maïeutique & 3 Portes Fluides *(Thèmes 9 & 9 bis, [`ADR-0017`](./adr/0017-living-art-direction-studio-and-expressiveness-budget.md))*** :
  - 3 portes : **« Aiguille-moi »** (4 directions polarisées + rejet actif + 3 curseurs humains), **« J’ai des refs »**, **« Studio libre »**.
  - Variantes interactives remixables par couches (*layout B + palette A + motion D*) en sandbox légère.
- **Lot 3.2 — Radar de Librairies Actuelles & « Donner vie à la technologie » *(Thèmes 9 & 9 bis)*** :
  - Index vivant hors poids du LLM branché MCP/CLI aux registres actuels + recettes d’agences (poids JS/LCP, commande d’install).
  - Budget d’Expressivité par Zone (`Expressif`, `Tactile & Rapide`, `Chirurgical`) et 4 couches du vivant (ressorts, réactivité, profondeur/3D avec fallback, 60fps & `prefers-reduced-motion`).
  - Enrichissement `.routeloom/design/` (`approved_registries`, `motion_profile`, `expressiveness_by_zone`, `canonical_glossary`, `anti_patterns`).
- **Lot 3.3 — Contraintes Terrain, Sonde DOM & Signaux Utilisateurs *(Thème 3)*** :
  - `FieldConstraints` sur `Persona` (`device`, `environment`, `network`, `time_pressure`) injectant des règles concrètes dans les Contrats.
  - Sonde DOM opt-in (Playwright/CDP) + `SurfaceSignals` (frictions clients/support/analytics).

### Phase 4 (`v0.3.0-alpha.N`) — Gouvernance Anti-Triche, Contrats Versionnés & AgentOps

- **Lot 4.1 — Cliquet Anti-Triche & Contrats Versionnés *(Thème 5, [`ADR-0018`](./adr/0018-anti-cheat-ratchet-versioned-contracts-and-hub.md))*** :
  - `contract_hash` (`blake3`) + `routeloom verify-contract --base-hash <hash>`.
  - Cliquet qualité/sécurité `routeloom diff --ci --ratchet` (bloque affaiblissement RLS, suppression de guard API, `.skip()`, baisse du score, édition hors `staged-proposals/`).
  - `routeloom slice` (vagues parallélisables sans collision) + Gouvernance par paliers + Duel de Propositions générant une ADR.
- **Lot 4.2 — BYO-AI (`AiProviderPort`), `TaskTier` & Métriques AgentOps *(Thème 6)*** :
  - `AiProviderPort` optionnel (`--offline --no-ai` toujours complet) : HTTP OpenAI-compatible + runner CLI sécurisé (`env_clear()`, sans shell).
  - `TaskTier` automatique (`Tier 1 Cadré` / `Tier 2 Multi-couches` / `Tier 3 Architecture`) et métriques AgentOps locales opt-in.

### Phase 5 (`v0.3.0`) — Distribution 1-Commande, Sync Trackers & Écosystème Ouvert

- **Lot 5.1 — Distribution zéro-Rust & Magie `< 10s` *(Thème 8)*** : `cargo-dist`, `npx routeloom` (`optionalDependencies`, zéro `postinstall`), Homebrew, binaires signés Cosign + SBOM.
- **Lot 5.2 — Trackers Bidirectionnels, Scanners & « Loom Packs » *(Thème 8)*** : sync Linear bidirectionnelle + GitHub Issues / Jira (`TrackerPort`), scanners multi-stacks (Next.js avancé, Vite/React Router, Nuxt, SvelteKit, Prisma/Drizzle, OpenAPI), Loom Packs communautaires.

### Phase 6 (`v0.4.0`, opt-in) — Tour de Contrôle 100+ Agents, Prod Vivante & RGPD

- **Lot 6.1 — `routeloom-hub` optionnel self-hosted *(Thème 5, [`ADR-0018`](./adr/0018-anti-cheat-ratchet-versioned-contracts-and-hub.md))*** : vérité toujours 100 % Git ; hub éphémère gérant `Semantic Leases` (`claim_scope` + TTL), détection de collisions inter-agents, Radar Live & ordre de merge des PR, provenance signée, zoom 300+ surfaces.
- **Lot 6.2 — Boucle Prod Vivante, Résilience & Conformité *(Thème 7)*** : réingestion opt-in Sentry/LCP/CI (`@RM-XXX`, `@SC-XXX`), feature flags/kill-switches/rollback, coûts API/LLM par route, classification PII/RGPD & Audit Trail Git immuable.

### Post-terrain (`v1.0.0`) — Stabilisation 1.0

- **`v1.0.0`** est strictement réservé à la **stabilisation post-terrain** : au moins **1 mois d’usage réel** en conditions de production sur les releases `v0.3.x` / `v0.4.x`, contrats de schémas et CLI stabilisés, aucune régression bloquante ouverte.
