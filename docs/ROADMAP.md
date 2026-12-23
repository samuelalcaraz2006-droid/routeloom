# RouteLoom — Feuille de Route (V0.1 → V1.0 & au-delà)

> **Statut** : Plan de livraison officiel issu de la synthèse [`discovery/SWARM_BRAINSTORM.md`](./discovery/SWARM_BRAINSTORM.md) et des ADR [`0001` à `0014`](./adr/).  
> **Versionnement & Canaux** : SemVer 2.0.0 ([`ADR-0014`](./adr/0014-git-staging-semver-release-workflow.md))

---

## Politique de diffusion (calme pour les utilisateurs)

| Canal | Branche source | Format de version | Fréquence & public |
| :--- | :--- | :--- | :--- |
| **Pré-production (`canary` / opt-in)** | `staging` | `vX.Y.Z-alpha.N`, `vX.Y.Z-rc.N` | Au fil des jalons validés ; réservé aux tests terrain et contributeurs |
| **Production (`stable` / défaut)** | `main` | `vX.Y.Z` | Releases groupées et testées en pré-prod ; zéro bruit de mise à jour |

---

## Paliers de construction

| Palier | Durée cible | Périmètre livré | Critère de validation terrain |
| :--- | :--- | :--- | :--- |
| **V0.1 — Cartographe vivant & Vérité unique** | **1–2 sem.** | Workspace Cargo (`model`, `store` TOML canonique, `graph` `petgraph`, `ports`, `scanner-nextjs` FS + `oxc_parser`/`oxc_resolver`, `server` `axum` + SSE, `mcp` bridge `stdio`). Studio React Flow : double accueil (feuille blanche avec Grill déterministe 5 cartes + Templates vs scan Next.js), Surfaces compactes/dépliables 5 états, Surfaces fantômes, Arbre de Décisions + cascade **À réconcilier** (`rev_hash` `blake3`) + simulateur *Blast Radius*. Packs N1/N2/N3 + bouton « Copier le Pack », Propositions en quarantaine locale (`.routeloom/local/proposals/` + `proposal stage`), `routeloom check` de base. | Ouvrir un vrai SaaS Next.js (20+ routes) → carte + états manquants en `< 5 s`, simuler & valider un changement de Décision, voir la cascade live et livrer un Pack `< 3k` tokens à un agent MCP. |
| **V0.2 — Fidélité progressive, Previews auth & Walkthrough** | **+2–3 sem.** | **Wireframe sémantique** natif (~10 blocs typés) + paliers de fidélité + split côte à côte *Wireframe ↔ Maquette vivante*. Reverse-proxy `axum` durci (`*.localhost`, Cookie Jar serveur hybride, réécriture `Location:` / `x-nextjs-redirect`, login assisté, stockage auth hors dépôt `$XDG_DATA_HOME/routeloom/` + OS `keyring`, max 1–2 iframes au focus, `Chargement`/`Erreur` zéro-code). **Personas/Rôles** + Lentille 2 temps, **Scénarios d'usage** + **Walkthrough (`W`)** + Linter ergonomie `petgraph`, **Matrice des trous** V1. | Rejouer un parcours complet en comparant *Admin* vs *Invité* sur de vraies pages Next.js authentifiées sans aucune fuite d'identifiants. |
| **V0.5 — Règles Métier, Backend/RLS, Design System & Trackers** | **+3–4 sem.** | Registre **Règles métier** (`RM-XXX`), **Objets métier + matrice RLS** (`ADR-0009`, incluant endpoints `route.ts`), **Passe Sécurité Fonctionnelle** + détection d'asymétrie UI/RLS. `routeloom check --ci` (SARIF, gates progressifs), `routeloom diff --format md`, `pr-guard` syntaxique opt-in, Diff visuel Git sur le Canvas. **Contrat Design System** lean + **Direction Artistique** légère + `AssetIngestPort` (images/liens/snippets `< 200 Ko`). `TrackerPort` : Backlog Markdown + **Linear** (couches configurables par labels/sous-tickets + ticket d'évolution sur **À réconcilier**). | Boucle complète sur un sprint réel : specs compilées sans contradiction, gate CI vert + diff lisible en PR, traçabilité Linear active. |
| **V1.0 — Distribution 1-commande, Modes IA complets & Durcissement** | **+3–4 sem.** | `AiProviderPort` structuré (zéro chatbot) : 1 connecteur HTTP OpenAI-compatible (OpenRouter / Ollama / vLLM) + 1 runner CLI générique (`claude`/`codex`/`agy`, `env_clear()`, sans shell) + questions de Grill générées depuis les trous du graphe. Modes `--offline` / `--no-ai`, CA privées `rustls`, contrastes WCAG/APCA statiques sur `contract.toml`, manifeste vérifiable PR. Packaging précompilé (`cargo-dist`, `npx routeloom` par `optionalDependencies` sans `postinstall`, Homebrew, `cargo`, `rust-embed`, SBOM double + Cosign). Scanner Next.js enrichi (Parallel/Intercepting routes, `.next/types/routes.d.ts`). Doc open source complète. | Installation zéro-Rust en 1 commande sur macOS/Linux/Windows, fonctionnement 100 % validé en mode air-gapped et avec un agent MCP/CLI/Ollama. |

---

## Explicitement reporté en V1.5 / V2

- Réingestion *read-only* de rapports de tests (`@RM-XXX`, `@SC-XXX`, `@SEC-XXX`).
- Audits DOM live (overflow mobile / Axe) via opt-in Chrome CDP ou CI Playwright.
- Lecture *read-only* de schémas DB existants (Prisma, Drizzle, SQL Supabase).
- Export **Walkthrough** HTML statique & Dossier d'Architecture.
- *Loom Packs* complets & Packs de conformité (RGPD, SOC 2, EAA, AI Act).
- Médias lourds d'équipe (`.blend`, `.glb`, vidéos brutes, Git LFS, S3/R2).
- Scanners additionnels (Vite, Remix, Astro, SvelteKit) et connecteurs GitHub Issues / Jira.
- Collaboration temps réel hébergée (hors périmètre local-first V1).
