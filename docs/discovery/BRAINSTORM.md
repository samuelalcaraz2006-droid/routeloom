# RouteLoom — Carnet de Brainstorming (Archive de cadrage)

> **Archive** : Document de découverte initial conservé à titre historique. Les décisions normatives, schémas et spécifications vivent désormais dans [`docs/adr/`](../adr/) et [`docs/specs/`](../specs/).  
> **Rôle d'origine** : Zone libre de réflexion et de tri. Une idée ne devient officielle que lorsqu'elle est tranchée ensemble et déplacée dans [`GLOSSARY.md`](../../GLOSSARY.md) ou [`docs/adr/`](../adr/).  
> **Légende** : `[ ]` À explorer · `[~]` Esquissé à l'oral, à formaliser · `[x]` Tranché & consigné

---

## 0. Déjà tranché (références officielles — ne pas dupliquer ici)

- Vocabulaire acté : [`GLOSSARY.md`](../../GLOSSARY.md)
- Décisions fondatrices actées :
  - [`ADR-0001`](../adr/0001-local-first-in-target-repo.md) — Stockage local-first dans le dépôt Git du projet cible
  - [`ADR-0002`](../adr/0002-single-source-decisions-with-cascade-invalidation.md) — Décisions à source unique et invalidation en cascade (« À réconcilier »)
  - [`ADR-0003`](../adr/0003-human-gated-proposals-and-dual-ai-mode.md) — Propositions IA en quarantaine et trois modes IA officiels (MCP, CLI locaux, BYOK)
  - [`ADR-0004`](../adr/0004-reference-design-system-not-visual-ui-editor.md) — Greffe sur maquettes codées et Contrat Design System (pas d'éditeur UI)
  - [`ADR-0005`](../adr/0005-universal-mcp-cli-asset-hub.md) — Hub ouvert MCP/CLI d'ingestion d'Assets
  - [`ADR-0006`](../adr/0006-routeloom-product-master-linear-delivery-mirror.md) — Primauté produit de RouteLoom et traçabilité multi-couches Linear
  - [`ADR-0007`](../adr/0007-preview-auth-profiles-and-optional-state-mocks.md) — Previews authentifiées par comptes de test locaux et mocks d'états optionnels
  - [`ADR-0008`](../adr/0008-granular-files-and-local-first-heavy-assets.md) — Stockage granulaire anti-conflits Git et assets lourds local-first
  - [`ADR-0009`](../adr/0009-conceptual-backend-rls-model-first.md) — Modélisation conceptuelle Backend et RLS en V1
  - [`ADR-0010`](../adr/0010-rust-core-react-studio-precompiled-distribution.md) — Cœur Rust, Studio 2D React/TypeScript et distribution par binaire précompilé
  - [`ADR-0011`](../adr/0011-tiered-context-packs-for-agents.md) — Chargement progressif par Packs de contexte ciblés pour les agents
  - [`ADR-0012`](../adr/0012-agnostic-ports-and-adapters-core.md) — Cœur agnostique par ports et adaptateurs (scanners, trackers, assets, IA)
  - [`ADR-0013`](../adr/0013-apache-2-0-license.md) — Licence open source Apache-2.0
  - [`ADR-0014`](../adr/0014-git-staging-semver-release-workflow.md) — Workflow collaboratif `feat → staging → main`, SemVer et canaux de diffusion
- Documents de pilotage :
  - [`SWARM_BRAINSTORM.md`](./SWARM_BRAINSTORM.md) — Synthèse critique multi-spécialistes
  - [`ROADMAP.md`](../ROADMAP.md) — Feuille de route officielle V0.1 → V1.0 et politique de diffusion

---

## Thème 1 — Parcours « Jour 1 », Rythme de travail & Ergonomie du Grill

- `[x]` **Première ouverture (double accueil)** : Deux cartes d'action simples dès l'ouverture — démarrer à blanc (création + Grill) OU brancher un projet/des maquettes existantes — avec un léger guidage selon la maturité du projet.
- `[x]` **Séance type & branchement IA (3 modes officiels, voir ADR-0003)** : Compagnon live MCP (navigateur / double écran), invocation des CLI officiels locaux (`claude`, `codex`, `agy` / Antigravity, etc.), et clé API directe BYOK (OpenRouter, Anthropic, OpenAI, Gemini ou Ollama).
- `[x]` **Ergonomie & rythme du Grill intégré** : Rythme adaptatif selon le moment du projet — plus soutenu au cadrage initial pour poser les fondations, puis léger et contextuel en cours de route (réglable pour ne jamais noyer l'utilisateur).
- `[~]` **Ordre libre + Rails** : 3 espaces accessibles en parallèle (Arbre de Décisions, Direction Artistique / Design System, Canvas des Surfaces) avec un ordre conseillé non-bloquant.
- `[x]` **Principe du noyau vital V1** : Concentrer la V1 sur le cœur utile (Arbre de décisions, Contrat Design System, Scanner code, boucle produit) et renvoyer les extras (moodboards animés, templates motion avancés, auto-génération visuelle) en V2. *(Découpage exact de la V0.1 encore à préciser.)*

---

## Thème 2 — Surfaces, États, Parcours & Fidélité progressive

- `[x]` **États visibles directement sur le canvas** : Basculer chaque Surface entre vue compacte (pastilles d'états) et vue dépliée sur le canvas (*Normal / Vide / Chargement / Erreur / Non autorisé*), avec câblage visuel possible depuis/vers un état précis.
- `[x]` **Sélecteur de Rôle / Persona / Plan** : Filtrer le canvas selon qui regarde (*Admin, Membre, Invité, Plan Gratuit vs Pro*) pour repérer droits, blocages et paywalls.
- `[x]` **Fidélité progressive par Surface** : `Intention → Wireframe (blocs schématiques) → Maquette vivante → Livrée` pour valider le contenu et les parcours à moindre coût avant de coder la page entière.
- `[x]` **Forme concrète du stade Wireframe** : Blocs structurels sémantiques en natif dès la V1 (lisibles par les agents en quelques tokens), avec possibilité d'attacher un croquis papier ou Excalidraw en tant qu'Asset.
- `[x]` **Le « SaaS hors-pages » (bien amené)** : Intégrer progressivement sur le canvas les surfaces hors-app (emails transactionnels, notifications, onboarding, parcours billing / échec paiement) sans alourdir le démarrage.
- `[x]` **Grille d'empathie humaine contextuelle (Personas + Archétypes + cas par cas)** : Personas enrichis de leur contexte réel (fréquence, interruptions, aisance) + socle court universel + **archétypes de surface** extensibles (*Éditeur/Devis*, *Dashboard/Agrégateur*, *Liste en volume*, *Modale de validation*, *Paramètres*) qui chargent les bonnes questions ergonomiques, affinées au cas par cas par le Grill + alertes de friction objectives sur le graphe.
- `[x]` **Responsive, micro-interactions, accessibilité & interface calme** : Modèle par héritage (*Axiomes globaux dans le Contrat Design System → Déduction automatique `Archétype × Persona` → Surcharge locale pour les exceptions uniquement + Vérifications mesurées sur previews : overflow mobile, contraste/a11y*). Principe UX transverse : **calcul puissant sous le capot, mais rendu esthétique, aéré et à rythme humain** (divulgation progressive des règles héritées, transitions lisibles contrôlées par l'humain, file calme pour les propositions d'agents — jamais un écran qui clignote à 200 km/h).
- `[x]` **Mode « Rejouer / Présenter un parcours » (Walkthrough interactif)** : Lecture étape par étape sur le canvas dès l'amont (Intention / Wireframe / Maquette) avec contexte du Persona, règles métier actives et détection de frictions pour optimiser et raccourcir les parcours en direct ; export HTML statique partageable en lecture seule en V1.5/V2.

---

## Thème 3 — Direction Artistique, Design Vivant & Assets externes

- `[x]` **Continuité Direction Artistique → Contrat Design System** : Espace d'exploration libre (moodboard, ambiance, palettes testées) conçu en **continuité directe** vers le Contrat Design System (source unique des choix validés pour les agents), sans rupture artificielle entre les deux.
- `[~]` **Librairies UI & Motion** : Connexion à des registres ouverts (`shadcn/ui`, registres `registry.json`, bibliothèques de motion, composants React/Next.js) pour suggérer et épingler de vraies briques avant de coder.
- `[x]` **Interopérabilité universelle MCP / CLI & Assets (voir ADR-0005)** : Hub ouvert ingérant des Assets typés avec provenance (images, vidéos/motion, `.glb` + lien `.blend`, liens Figma, snippets) en direct pendant le travail en double écran avec l'agent.
- `[x]` **Stockage & poids des assets lourds (voir ADR-0008 amendé)** : **V0.5 / V1.0** : Contrat Design System lean + assets légers (images, liens, snippets, miniatures WebP `< 200 Ko`). **V1.5 / V2** : report des médias lourds d'équipe (`.blend`, `.glb`, vidéos brutes, Git LFS, S3/R2) tout en gardant un pointeur léger (métadonnées, provenance, hash `blake3`).

---

## Thème 4 — Règles Métier & Dimension Backend / Données

- `[x]` **Registre unique des Règles Métier** : Fiches uniques par ID (`RM-XXX`), rattachées à un Objet métier (`Quand / Alors / Sauf`), affichées en badges cliquables sur les Surfaces, capturables en 1 phrase à la volée avec alerte contradiction et détection des autres pages touchant le même objet.
- `[x]` **Modélisation Données & Permissions (RLS) dans le parcours** : Intégrer les Objets métier et leurs permissions / RLS dans le parcours pour garantir la cohérence Front/Back.
- `[x]` **Profondeur exacte du Backend (voir ADR-0009)** : Modélisation conceptuelle structurée en V1 (Objets métier, champs clés, relations, matrice permissions/RLS par rôle, actions/endpoints principaux) ; lecture *read-only* d'un schéma existant (Prisma / Drizzle / SQL Supabase) reportée en V1.5/V2.
- `[x]` **Sécurité fonctionnelle dès la conception** : Passe Sécurité Fonctionnelle intégrée à la Matrice des trous (isolation inter-tenant, vérification serveur des actions sensibles, validation des entrées à risque) et compilée automatiquement en critères d'acceptation sécurité dans chaque spec et ticket.

---

## Thème 5 — Compilation Specs, Roadmap, Templates & Linear

- `[x]` **Specs et Roadmap compilées** : Vues générées automatiquement depuis la source unique (Graphe + Décisions actives + Règles métier + Contrat Design System) pour éliminer les contradictions. *(Paliers officiels dans [`ROADMAP.md`](../ROADMAP.md).)*
- `[x]` **Traçabilité multi-couches avec Linear (voir ADR-0006)** : Rattacher Surfaces, Règles métier, Scénarios ou Specs à un ou plusieurs tickets Linear (`Élément ↔ 1..N tickets`) avec mapping de couches **configurable** par labels ou sous-tickets (**Front / Back / Tests** ou personnalisées) ; RouteLoom reste maître du produit, Linear remonte uniquement l'avancement.
- `[x]` **Changement de décision en cours de dev (voir ADR-0006)** : Marquage « À réconcilier » + proposition d'un nouveau ticket d'évolution/correction lié sans jamais casser l'historique Linear.
- `[~]` **Bibliothèque de Templates SaaS** : Parcours types réutilisables et partageables en open source (Auth + Invitations, Billing + Paywall, CRUD + Filtres + Corbeille…).
- `[x]` **Architecture agnostique & autres trackers (voir ADR-0012)** : Cœur découplé par ports/adaptateurs (Scanners, Trackers, Assets, IA) ; livraison en V1 d'un **backlog local Markdown zéro-config** + **adaptateur Linear**, laissant GitHub Issues, Jira ou tout autre outil branchables librement.

---

## Thème 6 — Réalité terrain, Architecture Technique, Sécurité & Open Source

- `[x]` **Besoin acté : Previews authentifiées & données fictives** : Pouvoir visualiser une vraie page Next.js qui demande une session ou un jeu de données fictif (`vide` / `rempli` / `erreur`) directement dans RouteLoom.
- `[x]` **Mécanisme concret des Previews (voir ADR-0007 amendé)** : Profils de preview et sessions chiffrées stockés **hors dépôt** (`$XDG_DATA_HOME/routeloom/repos/<repo_id>/` + OS `keyring`, invisibles du MCP et immunisés contre `git add -f`) + reverse-proxy `axum` hybride (`*.localhost`, `Chargement`/`Erreur` zéro-code, `Vide` RSC via profil dédié). Audits DOM live reportés en V1.5.
- `[x]` **Exigences actées : anti-conflits Git, budget contexte agents & installation légère** : Stockage granulaire TOML canonique (ADR-0008), Packs de contexte (ADR-0011) et packaging précompilé sans `postinstall` (ADR-0010) actés.
- `[x]` **Cohabitation Git & branches/worktrees parallèles (voir ADR-0008 amendé)** : TOML canonique « 1 fichier par objet » avec ULID immuables + `canvas/layout.toml` versionné exclu du `rev_hash` + Propositions IA dans `.routeloom/local/proposals/` par défaut (`proposal stage` pour PR).
- `[x]` **Budget de contexte pour les agents IA (voir ADR-0011)** : Chargement progressif en 3 niveaux (*Vue macro ~1–2k tokens → Pack de contexte ciblé excluant toute décision remplacée → Détail à la demande*).
- `[x]` **Stack technique (Rust + TypeScript/React, voir ADR-0010)** : Moteur Rust complet (parsing AST `oxc_parser`, graphe `petgraph`, serveur local `axum`, MCP `stdio`, connecteur Linear) générant les types TS/JSON Schema pour `apps/studio` (React Flow).
- `[x]` **Packaging & installation utilisateur (voir ADR-0010)** : Studio embarqué dans le binaire release précompilé (`npx routeloom`, Homebrew, `cargo`) — zéro prérequis Rust côté utilisateur final.
- `[x]` **Sécurité open source & Threat Model (voir `SECURITY.md`)** : Threat Model formalisé sur 5 surfaces (proxy `axum` loopback, profils auth hors dépôt, scanner statique, MCP en quarantaine, CLI `env_clear()`), zéro télémétrie, mode `--offline` / `--no-ai` et CI d'hygiène/secrets en place.
- `[x]` **Gouvernance, V0.1 & Workflow Release (voir ADR-0013, ADR-0014, `OPEN_CORE_PLEDGE.md`, `ROADMAP.md`)** : Licence **Apache-2.0**, workflow entreprise `feat/* → staging → main`, SemVer 2.0.0 avec canaux séparés (`canary` vs `stable`), engagement anti-rug-pull et paliers V0.1 → V1.0 actés. *(Choix du premier projet Next.js de dogfooding à confirmer au démarrage de la V0.1.)*

---

## Parking à idées (en vrac)

_Ajoute ici n'importe quelle idée brute, frustration ou inspiration qui surgit en cours de route._

- _(vide pour l'instant)_
