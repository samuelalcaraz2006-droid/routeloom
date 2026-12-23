# RouteLoom — Contrat du Daemon Local & du Serveur MCP (V0.1)

> **Statut** : Spécification pré-code V0.1 (références : [`ADR-0003`](../adr/0003-human-gated-proposals-and-dual-ai-mode.md), [`ADR-0007`](../adr/0007-preview-auth-profiles-and-optional-state-mocks.md), [`ADR-0010`](../adr/0010-rust-core-react-studio-precompiled-distribution.md), [`ADR-0011`](../adr/0011-tiered-context-packs-for-agents.md), [`SECURITY.md`](../../SECURITY.md))

---

## 1. Topologie Daemon unique + Pont MCP léger

Afin d'éviter les accès concurrents, les doubles graphes en mémoire et la désynchronisation temps réel entre le Studio et les agents IA :

```mermaid
flowchart LR
    Agent["Agent IA (IDE / CLI)"] <-->|"JSON-RPC 2.0 (stdio)"| Bridge["routeloom mcp (bridge)"]
    Bridge <-->|"HTTP loopback + SSE"| Daemon["routeloom dev (axum 127.0.0.1)"]
    Studio["apps/studio (Navigateur)"] <-->|"HTTP loopback + SSE"| Daemon
    Daemon <--> Repo[".routeloom/ (fs2 lock)"]
```

- **Daemon actif (`routeloom dev`)** :
  - Écoute strictement sur `127.0.0.1:<port>` (port par défaut `4747`, fallback port libre si occupé).
  - Écrit `.routeloom/local/daemon.json` en mode **`0600`** : `{ pid, port, token, started_at, schema_version }`.
  - Maintient l'unique instance du graphe `petgraph` en mémoire, observe le disque (debounce 120 ms, respect `.git/index.lock`) et diffuse les événements via SSE.
- **Pont MCP (`routeloom mcp --root .`)** :
  - Si un daemon vivant répond à `GET /api/health` avec le token de `daemon.json`, il relaie les appels en HTTP loopback (`< 2 ms`) — toute Proposition posée par un agent apparaît **en direct** dans le Studio.
  - Si aucun daemon n'est démarré, `routeloom mcp` fonctionne en **mode standalone** en acquérant `.routeloom/local/repo.lock` (`fs2`).
  - **Logs strictement sur `stderr`** (ou fichier `.routeloom/local/mcp.log`) : `stdout` est exclusivement réservé au flux JSON-RPC 2.0.
  - **Séparation physique** : le pont MCP n'a jamais accès à `$XDG_DATA_HOME/routeloom/` (Profils de preview auth).

---

## 2. Sécurité HTTP du Daemon (`axum`)

- **Loopback strict** : jamais de bind `0.0.0.0` ni `::`.
- **Anti-DNS rebinding & anti-CSRF** :
  - Vérification stricte de l'en-tête `Host` (`127.0.0.1:<port>` ou `localhost:<port>`).
  - Vérification stricte de `Origin` et `Sec-Fetch-Site` sur toutes les requêtes mutantes.
  - Jeton CSPRNG éphémère par session (`X-RouteLoom-Token` ou cookie `HttpOnly; SameSite=Strict`).
- **Limites** : corps de requête borné à `1 MiB` (sauf futures routes d'assets V0.5), timeouts stricts, CSP `default-src 'self'; frame-ancestors 'none'` pour le Studio.

---

## 3. API REST & SSE du Daemon (V0.1)

| Méthode & Route | Rôle | Effet disque |
| :--- | :--- | :--- |
| `GET /api/health` | Statut du daemon, `schema_version`, mode `--offline` / `--no-ai` | Aucun |
| `GET /api/graph` | Graphe complet en mémoire : Décisions, Surfaces, **statuts `stale` calculés (`rev_hash`)**, `MissingRef`, `layout` | Aucun |
| `POST /api/scan` | Lance `ScannerPort` Next.js App Router (lecture seule) et retourne le diff proposé (nouvelles routes, états, renommages suggérés) | Aucun (jusqu'à validation) |
| `GET /api/check` | Exécute le validateur déterministe (`MissingRef`, cycles, `stale`, culs-de-sac, orphelines, codes dupliqués) | Aucun |
| `GET /api/decisions` | Liste des Décisions (`active`, `superseded`, `deprecated`) | Aucun |
| `POST /api/decisions` | Crée une Décision (`dec_<ulid>`) | Écrit 1 fichier TOML |
| `PUT /api/decisions/:id` | Met à jour une Décision et recalcule `rev_hash` | Écrit 1 fichier TOML |
| `POST /api/decisions/:id/blast-radius` | Dry-run BFS `petgraph` : renvoie la liste exacte des éléments qui passeraient **À réconcilier** | Aucun |
| `POST /api/decisions/:id/supersede` | Remplace une Décision par une nouvelle (archive l'ancienne, `superseded_by`) | Écrit 2 fichiers TOML |
| `GET /api/surfaces` | Liste des Surfaces avec statuts `stale` calculés | Aucun |
| `POST /api/surfaces` | Crée une Surface (`surf_<ulid>`, ex. Surface fantôme) | Écrit 1 fichier TOML |
| `PUT /api/surfaces/:id` | Met à jour une Surface et recalcule `rev_hash` | Écrit 1 fichier TOML |
| `POST /api/surfaces/:id/reconcile` | Met à jour `validated_refs` vers les `rev_hash` actifs après revue humaine | Écrit 1 fichier TOML |
| `PUT /api/layout` | Met à jour `canvas/layout.toml` (coordonnées `x/y`, repliage) — **zéro impact `rev_hash`** | Écrit `layout.toml` |
| `GET /api/proposals` | Liste la file de Propositions (`.routeloom/local/proposals/` + `staged-proposals/`) | Aucun |
| `POST /api/proposals/:id/accept` | Valide et applique le patch structuré sur l'entité officielle cible | Écrit cible + maj Proposition |
| `POST /api/proposals/:id/reject` | Rejette une Proposition avec `motif` optionnel | Maj Proposition |
| `POST /api/proposals/:id/stage` | Copie la Proposition vers `.routeloom/staged-proposals/` pour PR d'équipe | Copie TOML |
| `GET /api/packs/macro` | **Pack N1** (`≤ 2 000` tokens) | Aucun |
| `GET /api/packs/focused?target=<ulid>&budget=3000` | **Pack N2** ciblé (P1/P2/P3, exclut `superseded`/`deprecated`) | Aucun |
| `GET /api/packs/entity/:id` | **Pack N3** fiche complète unitaire | Aucun |
| `GET /api/events` | Flux **SSE** (`Last-Event-ID` supporté) : `graph.updated`, `layout.updated`, `proposal.added`, `proposal.updated`, `scan.completed` | Aucun |

---

## 4. Outils du Serveur MCP V0.1 (`stdio` JSON-RPC 2.0)

**Contraintes globales** : taille max `64 Ko` par requête entrante, validation stricte JSON Schema (générée depuis `schemars`), limitation de débit locale (ex. `60 req/min` par défaut), flag `--mcp-mode read-only` désactivant `propose_change`.

| Outil MCP | Accès | Paramètres principaux | Retour |
| :--- | :--- | :--- | :--- |
| `read_macro_index` | Lecture | `{}` | **Pack N1** (`≤ 2 000` tokens) : index des Surfaces (id, titre, route, fidélité, états manquants), Décisions actives (code, titre), compteurs `stale` et `MissingRef`, `estimated_tokens`. |
| `read_context_pack` | Lecture | `{ target_id: string, max_tokens?: number (défaut 3000, max 8000) }` | **Pack N2** assemblé par priorité (**P1** fiche cible + Décisions actives liées + alertes `stale` ; **P2** voisinage direct à 1 saut ; **P3** métadonnées secondaires). Exclut strictement tout élément `superseded`/`deprecated`. Inclut `estimated_tokens`, `truncated_ids[]`, `provenance` et `untrusted: true` sur tout champ issu de contenu externe. |
| `read_entity` | Lecture | `{ id: string }` | **Pack N3** : fiche TOML normalisée d'une Décision, Surface ou Proposition (avec son statut `stale` calculé si applicable). |
| `read_diagnostics` | Lecture | `{ scope?: "all" | "stale" | "missing_refs" | "ergonomics" }` | Rapport déterministe identique à `routeloom check` : culs-de-sac, orphelines, états manquants, `stale`, `MissingRef`, codes dupliqués. |
| `simulate_blast_radius` | Lecture | `{ decision_id: string }` | Liste exacte (BFS `petgraph`) des Décisions et Surfaces impactées si `decision_id` est modifiée ou remplacée, avec profondeur de cascade et total. |
| `propose_change` | Quarantaine | `{ lens, kind, target_ref, title, rationale, patch }` | Crée une **Proposition** `state = "pending"` dans `.routeloom/local/proposals/prop_<ulid>.toml` (et émet l'événement SSE `proposal.added`). Valide le `patch` contre le schéma cible sans jamais modifier les fichiers officiels. |

### Valeurs autorisées pour `propose_change` (V0.1)

- `lens` : `"explorer" | "ergonomics" | "simulator" | "security"`
- `kind` : `"finding" | "ghost_surface" | "decision_draft" | "edge_proposal" | "reconcile_suggestion"`

### Invariants non négociables

- **Zéro écriture** dans `.routeloom/decisions/`, `.routeloom/surfaces/`, `.routeloom/canvas/` ou tout fichier hors `.routeloom/local/proposals/`.
- **Zéro exécution shell** ni lecture arbitraire hors `.routeloom/`.
- **Zéro exposition de secret** ni d'accès au répertoire auth `$XDG_DATA_HOME/routeloom/`.
