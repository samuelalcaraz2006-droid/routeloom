# RouteLoom — Spécification du Schéma `.routeloom/` (V1)

> **Statut** : Spécification pré-code V0.1 (références : [`ADR-0001`](../adr/0001-local-first-in-target-repo.md), [`ADR-0002`](../adr/0002-single-source-decisions-with-cascade-invalidation.md), [`ADR-0007`](../adr/0007-preview-auth-profiles-and-optional-state-mocks.md), [`ADR-0008`](../adr/0008-granular-files-and-local-first-heavy-assets.md), [`ADR-0011`](../adr/0011-tiered-context-packs-for-agents.md))  
> **Source de vérité des types** : générée depuis `crates/routeloom-model` via `schemars` (JSON Schema) et `ts-rs` (types TypeScript).

---

## 1. Arborescence canonique

```text
.routeloom/                                # VERSIONNÉ DANS GIT (source unique)
├── .gitignore                             # Auto-généré par `routeloom init` (ignore `local/`)
├── manifest.toml                          # Métadonnées projet, version schéma, adaptateurs
├── decisions/
│   └── dec_<ulid>.toml                    # 1 fichier par Décision (V0.1)
├── surfaces/
│   └── surf_<ulid>.toml                   # 1 fichier par Surface (V0.1)
├── canvas/
│   └── layout.toml                        # Géométrie x/y & état replié (exclu du rev_hash) (V0.1)
├── staged-proposals/                      # Propositions promues explicitement via `proposal stage` (V0.1)
│   └── prop_<ulid>.toml
├── personas/                              # Réservé V0.2 : pers_<ulid>.toml
├── scenarios/                             # Réservé V0.2 : scen_<ulid>.toml
├── rules/                                 # Réservé V0.5 : rm_<ulid>.toml
├── objects/                               # Réservé V0.5 : obj_<ulid>.toml
├── design/                                # Réservé V0.5 : direction.toml, contract.toml
├── assets/                                # Réservé V0.5 : ast_<ulid>.toml, thumbs/<id>.webp
├── backlog/                               # Réservé V0.5 : BACKLOG.md (TrackerPort Markdown)
└── local/                                 # GITIGNORÉ — NON-SENSIBLE UNIQUEMENT
    ├── daemon.json                        # PID, port loopback, token CSPRNG (0600)
    ├── repo.lock                          # Verrou inter-processus fs2
    ├── proposals/
    │   └── prop_<ulid>.toml               # Quarantaine IA locale par défaut
    ├── thumbs/                            # Vignettes locales de preview
    └── cache/                             # Cache AST incrémental (mtime + blake3)

$XDG_DATA_HOME/routeloom/repos/<repo_id>/  # HORS DÉPÔT — INVISIBLE AU MCP & IMMUNISÉ CONTRE GIT
├── profiles.toml                          # Métadonnées des Profils de preview (V0.2)
└── sessions/                              # Cookie jars chiffrés (OS keyring, fallback 0600) (V0.2)
```

---

## 2. Identifiants & règles de sérialisation

### Identifiants immuables (`ULID`)

- Chaque entité possède un `id` technique **opaque et immuable** au format `<prefix>_<ulid>` (ULID Crockford Base32 en minuscules, 26 caractères) :
  - `dec_<ulid>` — **Décision**
  - `surf_<ulid>` — **Surface**
  - `prop_<ulid>` — **Proposition**
  - *(réservés)* `pers_<ulid>`, `scen_<ulid>`, `rm_<ulid>`, `obj_<ulid>`, `ast_<ulid>`
- Le champ `code` humain (`DEC-001`, `RM-014`…) est **découplé** de l'`id` : un renommage ou une renumérotation (`routeloom check --fix-codes`) ne casse jamais aucune référence.
- **Chemins strictement relatifs** : aucun chemin absolu machine n'est autorisé dans `.routeloom/`.

### Sérialisation TOML canonique & concurrence

- Encodage **UTF-8**, fins de ligne **LF (`\n`)**, newline finale obligatoire.
- Toutes les tables / clés (`BTreeMap`) et listes d'IDs référencés sont **triées lexicographiquement** pour des diffs Git déterministes.
- **Écriture atomique** : écriture dans un fichier temporaire du même répertoire puis `fs::rename` (+ `sync_all` sur le fichier).
- **Verrou inter-processus** : toute opération d'écriture acquiert un verrou exclusif `fs2` sur `.routeloom/local/repo.lock`.

---

## 3. Algorithme `rev_hash` & calcul en mémoire « À réconcilier »

Conformément à [`ADR-0002`](../adr/0002-single-source-decisions-with-cascade-invalidation.md), **le statut « À réconcilier » n'est jamais écrit sur disque**.

1. **Calcul de `rev_hash`** :
   - Construire une projection canonique contenant **uniquement les champs sémantiques** de l'entité (exclure `code`, `created_at`, `updated_at`, `reviewed_by`, `origin`, `validated_refs`, `rev_hash`, les coordonnées `canvas/layout.toml` et les liens tracker).
   - Sérialiser cette projection en chaîne canonique (UTF-8 déterministe, clés triées).
   - Calculer `blake3` et conserver les **8 premiers caractères hexadécimaux minuscules** (ex. `"a3f90c21"`).
2. **Enregistrement de validation** :
   - Tout élément dépendant `X` stocke dans `[validated_refs]` la paire `target_id = "<rev_hash_au_moment_de_la_validation>"`.
3. **Détection en RAM (moteur `petgraph`)** :
   - Si `target` n'existe plus → signaler **`MissingRef`**.
   - Si `target.status == "superseded" | "deprecated"` → `X` est **`À réconcilier` (`stale: true`, raison `target_superseded`)**.
   - Si `target.rev_hash != X.validated_refs[target_id]` → `X` est **`À réconcilier` (`stale: true`, raison `hash_mismatch`)**.
   - Modifier une **Décision** ne réécrit donc **qu'un seul fichier Git**.

---

## 4. Schémas TOML détaillés (V0.1)

### 4.1 `.routeloom/manifest.toml`

```toml
schema_version = 1

[project]
id = "proj_01j9example0000000000000000"
name = "demo-saas"
description = "SaaS de facturation fictif pour démonstration"
default_locale = "fr"

[scanners.nextjs]
enabled = true
app_roots = ["app", "src/app"]
link_components = ["Link", "AppLink"]
overlay_components = ["Dialog", "Sheet", "Drawer"]
exclude = ["node_modules", ".next", "dist"]

[trackers]
default = "markdown"

[ai]
mcp_default_mode = "propose" # "propose" | "read-only"

[security]
network_policy = "standard"  # "standard" | "air-gapped"
allowed_dev_origins = ["http://127.0.0.1:3000", "http://localhost:3000"]
```

### 4.2 `.routeloom/decisions/dec_<ulid>.toml`

```toml
id = "dec_01j9dec0000000000000000001"
code = "DEC-001"
title = "Édition d'un devis dans un tiroir latéral plutôt qu'une page dédiée"
status = "active" # "active" | "superseded" | "deprecated"
statement = "Toute édition rapide d'un devis depuis la liste s'ouvre dans un tiroir latéral afin de conserver les filtres et la position de scroll."
rationale = "Réduit le coût cognitif et les allers-retours pour un usage fréquent."
alternatives_rejected = [
  "Page dédiée /devis/[id]/edit (perte de contexte de la liste)",
  "Modale centrée (espace trop restreint pour les lignes de devis)",
]
# superseded_by = "dec_01j9dec0000000000000000042" # présent si status = "superseded"
depends_on = []
origin = "human" # "human" | "ai-proposal:<author>"
reviewed_by = "human"
created_at = "2026-12-23T12:00:00Z"
updated_at = "2026-12-23T12:00:00Z"
rev_hash = "9e2b44c1"

[validated_refs]
# "dec_..." = "abcd1234"
```

*Champs hachés dans `rev_hash` : `status`, `statement`, `rationale`, `alternatives_rejected`, `superseded_by`, `depends_on`.*

### 4.3 `.routeloom/surfaces/surf_<ulid>.toml`

```toml
id = "surf_01j9surf000000000000000001"
title = "Liste des devis"
summary = "Vue principale permettant de filtrer, consulter et initier l'édition d'un devis."
kind = "page"        # "page" | "drawer" | "modal" | "command" | "off_app"
# channel = "email"  # requis si kind = "off_app" ("email" | "notification" | "webhook" | "billing")
fidelity = "live_mockup" # "intention" | "wireframe" | "live_mockup" | "shipped"
status = "existing"  # "ghost" | "existing" | "deprecated"
archetype = "bulk_list" # optionnel : "editor" | "dashboard" | "bulk_list" | "confirm_modal" | "settings"

[code_binding]
route_pattern = "/quotes"
entry_file = "src/app/(app)/quotes/page.tsx"
fingerprint = "f71d8a02"
origin = "scanner-nextjs"
confidence = "exact" # "exact" | "heuristic" | "manual"

[states]
normal = "covered"       # "missing" | "draft" | "covered" | "na"
empty = "missing"
loading = "covered"      # loading.tsx détecté
error = "covered"        # error.tsx détecté
unauthorized = "missing"

[[edges]]
target_id = "surf_01j9surf000000000000000002"
kind = "navigation"      # "navigation" | "data_impact" | "ergonomic_proposal"
trigger = "Clic sur une ligne"
from_state = "normal"
to_state = "normal"
preserves_context = true

[validated_refs]
"dec_01j9dec0000000000000000001" = "9e2b44c1"

created_at = "2026-12-23T12:00:00Z"
updated_at = "2026-12-23T12:00:00Z"
rev_hash = "31ac770e"
```

*Champs hachés dans `rev_hash` : `title`, `summary`, `kind`, `channel`, `fidelity`, `status`, `archetype`, `states`, `edges` (triées).*  
*Note V0.2 : le bloc optionnel `[[wireframe.blocks]]` y sera ajouté avec rétrocompatibilité (`schema_version = 1`).*

### 4.4 `.routeloom/canvas/layout.toml`

```toml
# Géométrie visuelle du canvas (exclu du rev_hash : déplacer une carte ne déclenche aucun "À réconcilier").

[nodes."surf_01j9surf000000000000000001"]
x = 120.0
y = 180.0
collapsed = true
group = "Quotes"

[nodes."surf_01j9surf000000000000000002"]
x = 520.0
y = 180.0
collapsed = false
group = "Quotes"
```

### 4.5 `.routeloom/local/proposals/prop_<ulid>.toml`

```toml
id = "prop_01j9prop000000000000000001"
author = "mcp:agent-client"
lens = "ergonomics" # "explorer" | "ergonomics" | "simulator" | "security"
kind = "ghost_surface" # "finding" | "ghost_surface" | "decision_draft" | "edge_proposal" | "reconcile_suggestion"
title = "Tiroir d'édition rapide de devis"
rationale = "Conforme à DEC-001 : évite de quitter la liste et préserve les filtres."
state = "pending" # "pending" | "accepted" | "rejected"
created_at = "2026-12-23T12:05:00Z"

[target_ref]
surface_id = "surf_01j9surf000000000000000001"
# decision_id = "..."

[patch]
op = "create_surface"
# Payload JSON/TOML validé contre le schéma de l'entité cible avant acceptation humaine.
```

*`routeloom proposal stage <id|--all>` copie une Proposition `pending` vers `.routeloom/staged-proposals/` pour la soumettre en Pull Request.*

---

## 5. Chargement résilient & erreurs de référence

- Si un fichier TOML contient une référence vers un ULID inexistant, le chargeur **ne plante pas** : il matérialise un nœud virtuel `MissingRef` dans le graphe en mémoire.
- Le Studio affiche ces références à réparer de manière calme ; `routeloom check` (et `routeloom check --ci`) les remonte comme **erreurs bloquantes**.
- En cas de fichier TOML syntaxiquement corrompu, l'erreur retourne le chemin relatif exact, la ligne et la colonne, sans écraser le fichier.
