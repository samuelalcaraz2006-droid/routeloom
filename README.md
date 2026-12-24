# RouteLoom

**Compilateur de Vérité Produit (*Product Truth Compiler*) Git-natif, spatial et local-first pour l'ère agentique.**

RouteLoom relie vos **Décisions**, vos **Règles métier**, votre **Contrat Design System**, votre **Passe Sécurité Fonctionnelle** et vos **Surfaces vivantes** (React / Next.js) dans un canvas 2D calme et versionnable dans Git — tout en alimentant vos agents IA via des **Packs de contexte** ciblés et des **Propositions** maintenues en quarantaine humaine.

> **Statut du projet** : **`v0.2.0`** (stable sur `main` ; prochaines évolutions sur `staging`).  
> **Licence** : [Apache-2.0](./LICENSE) · **Zéro télémétrie** · **Engagement anti-rug-pull** : [OPEN_CORE_PLEDGE.md](./OPEN_CORE_PLEDGE.md)

---

## Comment ça fonctionne

```mermaid
flowchart LR
    Repo["Dépôt cible (Next.js)"] -->|"AST read-only (oxc)"| Scanner["ScannerPort"]
    Scanner --> Core["Moteur Rust (petgraph + blake3)"]
    Core <--> Store[".routeloom/ (TOML canonique)"]
    Store <--> Mcp["Serveur MCP (stdio bridge)"]
    Mcp <--> Agents["Agents IA (Propositions en quarantaine)"]
    Core <--> Server["Serveur local axum (127.0.0.1)"]
    Server <--> Studio["Studio 2D (React Flow)"]
    Core <--> Tracker["TrackerPort (Markdown / Linear)"]
```

- **Local-first & Git-native** : tout vit en **TOML canonique** granulaire dans `.routeloom/` (`ADR-0001`, `ADR-0008`).
- **Source unique anti-contradiction** : identifiants ULID immuables et invalidation calculée en mémoire par `rev_hash` `blake3` (`ADR-0002`).
- **UX calme à rythme humain** : 90 % de toile libre, **Wireframe sémantique**, **Grille d'empathie** par archétype et **Walkthrough** dès l'Intention.
- **Hub ouvert & agnostique** : 4 ports (`ScannerPort`, `TrackerPort`, `AssetIngestPort`, `AiProviderPort`) (`ADR-0012`).
- **Sécurité entreprise** : profils de preview auth isolés **hors dépôt** (`$XDG_DATA_HOME/routeloom/` + OS `keyring`), zéro accès depuis MCP, mode `--offline` / `--no-ai` (`ADR-0007`, [SECURITY.md](./SECURITY.md)).

---

## Feuille de route (résumé)

Voir la [Feuille de route détaillée](./docs/ROADMAP.md) :

| Palier | Contenu clé |
| :--- | :--- |
| **V0.1** | Scanner Next.js App Router, Canvas 2D compact/dépliable, Arbre de Décisions + *Blast Radius*, Packs N1–N3, MCP bridge, `routeloom check` |
| **V0.2** | Wireframe sémantique, split côte à côte, reverse-proxy `*.localhost` authentifié hors dépôt, Personas, Walkthrough, Matrice des trous |
| **V0.5** | Règles métier (`RM-XXX`), Objets/RLS, Passe Sécurité Fonctionnelle, CI SARIF / `diff` PR / `pr-guard`, Design System lean, Backlog MD + Linear |
| **Fédération OSS** | `ADR-0019` *(sur `staging`)* | `sqlparser` AST SQL, ingesteur universel SARIF 2.1.0 / Lighthouse / Knip v6 / Squawk 2.75 / `axe-core` CDP, parseurs Playwright JSON & JUnit XML, pull Sentry read-only, `routeloom ci init`, Tour de contrôle `IntegrationsView`, MCP 15/16 outils, profil `--release` |
| **V1.0** | `AiProviderPort` (OpenAI-compatible + CLI générique), `--offline` / `--no-ai`, CA privées, packaging 1-commande sans `postinstall`, SBOM & Cosign |

---

## Démarrage rapide

```bash
# Construire le Studio et vérifier tout le workspace
make check

# Compiler les binaires optimisés (target/release/routeloom & routeloom-hub)
make release

# Initialiser, scanner et lancer un audit fédéré (outillage OSS installé sur PATH)
routeloom --root /chemin/du/depot init --name mon-app
routeloom --root /chemin/du/depot scan --apply
routeloom --root /chemin/du/depot audit --with-tools --format md
routeloom --root /chemin/du/depot ci init --dry-run

# Importer un rapport Playwright JSON ou JUnit XML / vérifier le cliquet PR
routeloom --root /chemin/du/depot signals import-playwright report.json
routeloom --root /chemin/du/depot diff origin/staging --ci --ratchet

# Vérifier les outils externes et lancer le Studio 2D (127.0.0.1:4747)
routeloom tools
routeloom --root /chemin/du/depot dev
```

---

## Documentation fondatrice

- [GLOSSARY.md](./GLOSSARY.md) — Langage métier canonique du domaine RouteLoom
- [docs/adr/](./docs/adr/) — Décisions d'architecture (`ADR-0001` à `ADR-0019`)
- [docs/ROADMAP.md](./docs/ROADMAP.md) — Paliers de livraison et canaux de release
- [docs/discovery/BRAINSTORM.md](./docs/discovery/BRAINSTORM.md) — Carnet de cadrage (archive)
- [docs/discovery/SWARM_BRAINSTORM.md](./docs/discovery/SWARM_BRAINSTORM.md) — Synthèse critique multi-spécialistes (archive)
- [SECURITY.md](./SECURITY.md) — Modèle de menaces et divulgation coordonnée
- [CONTRIBUTING.md](./CONTRIBUTING.md) — Workflow collaboratif (`feat/* → staging → main`), DCO et SemVer
- [OPEN_CORE_PLEDGE.md](./OPEN_CORE_PLEDGE.md) — Garantie Apache-2.0 du cœur
- [CHANGELOG.md](./CHANGELOG.md) — Historique des versions

---

## Workflow collaboratif & versions

Le projet suit un cycle **pré-production / production** strict ([`ADR-0014`](./docs/adr/0014-git-staging-semver-release-workflow.md)) :

- `feat/*`, `fix/*`, `docs/*`, `chore/*` → Pull Request vers **`staging`** *(pré-production, tags `-alpha.N` / `-rc.N` sur canal `canary`)*
- **`staging`** → Pull Request de release vers **`main`** *(production `stable`, tags SemVer `vX.Y.Z` à cadence calme)*
- Commits au format **Conventional Commits** signés **DCO** (`git commit -s`).
