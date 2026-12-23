# RouteLoom — Synthèse du Brainstorm Multi-Spécialistes (Archive de cadrage)

> **Archive** : Document de synthèse issu de la phase de découverte, conservé à titre historique. Les décisions normatives, schémas et spécifications vivent désormais dans [`docs/adr/`](../adr/) et [`docs/specs/`](../specs/).  
> **Statut d'origine** : Synthèse critique issue de 4 analyses spécialisées (*Produit & Innovation*, *UX & Ergonomie*, *Entreprise, Sécurité & Open Source*, *Architecture Systèmes Rust/TS*) suivies d'une revue croisée.  
> **Règle de gouvernance** : Aucun fichier officiel ([`GLOSSARY.md`](../../GLOSSARY.md), [`BRAINSTORM.md`](./BRAINSTORM.md), [`docs/adr/`](../adr/)) n'a été modifié lors de la rédaction initiale. Les propositions et légers amendements d'ADR identifiés ici sont soumis à validation explicite en [section 7](#7-arbitrages-clés-à-soumettre-à-lutilisateur).

---

## 1. Positionnement Produit & Garde-fous Anti-Usine à Gaz

### Thèse centrale (marché 2026)

RouteLoom ne doit pas se positionner comme « un outil de design de plus », un whiteboard, un chatbot IA ni un *Spec-Kit* Markdown enjolivé, mais comme **le premier Compilateur de Vérité Produit (*Product Truth Compiler*) Git-natif et spatial pour l'ère agentique** — l'équivalent d'un *type-checker* qui relie Décisions, Règles métier, Passe Sécurité Fonctionnelle et code vivant.

| Catégorie 2026 | Force | Angle mort structurel comblé par RouteLoom |
|---|---|---|
| **Cursor / Claude Code / Codex / Antigravity** | Exécution multi-fichiers rapide | Amnésie décisionnelle & myopie locale : empilent des Markdown contradictoires, optimisent le *happy path* d'une route isolée. |
| **v0 / Lovable / Bolt** | UI *Day 0* en 2 minutes | Effondrement à J+30 : aucun graphe produit persistant, chaque prompt réécrit l'UI et casse règles métier et permissions. |
| **Spec-Kit / SDD Markdown** | Specs dans Git, zéro friction | Texte plat non compilable : éditer une ligne n'invalide rien ailleurs ; 1 500 lignes ne révèlent ni un cul-de-sac 403 ni un parcours à 7 clics. |
| **Figma + Figma MCP** | Craft visuel pixel-perfect | Silo cloud centré pixels, aveugle aux Règles métier, aux matrices RLS et à la dérive réelle d'une branche Git. |
| **Miro / FigJam / Excalidraw** | Exploration spatiale rapide | Schémas morts dès le sprint 1 : zéro typage, zéro ancrage code, zéro compilation de contexte. |
| **Linear (+ Agents)** | Excellence du flux de livraison | Modélise le *travail* (tickets/cycles), jamais l'*état vivant du produit*. |

**Les 3 piliers indissociables du moat :**
1. **Compilation des Décisions (`ADR-0002` + `petgraph`)** : modifier une **Décision** ou une **Règle métier** produit des « erreurs de compilation produit » exactes (**À réconcilier**) sur les **Surfaces**, **Scénarios d'usage** et tickets impactés.
2. **Pont vivant Intention ↔ Code réel** : sur la même toile cohabitent **Surfaces fantômes** (**Fidélité progressive**) et vraies routes scannées du dépôt (previews authentifiées par rôle), supprimant le divorce entre spec initiale et app à J+90.
3. **Pare-feu anti-entropie IA (`ADR-0003` + `ADR-0011`)** : **Packs de contexte** chirurgicaux purgés de toute Décision remplacée + **Propositions** IA en quarantaine humaine.

**Les 3 risques mortels à conjurer :**
- **Syndrome « Spec-Kit + joli canvas »** : la V0.1 doit démontrer en < 3 min une valeur impossible en Markdown (radiographie de dérive code↔produit, états manquants, onde de choc d'une Décision).
- **Écrasement par les IDE agentiques** : le moat n'est jamais un chat IA ni un éditeur UI, mais le **Graphe Sémantique Produit versionné dans Git**, agnostique à l'agent du trimestre.
- **Taxe de maintien** : si maintenir le canvas coûte plus cher que corriger un agent mal briefé, l'outil meurt au sprint 3. Le graphe doit s'auto-vérifier contre le code (`routeloom check`).

### Ce qu'il faut couper ou recadrer dans `BRAINSTORM.md` pour la V1

| Sujet actuel dans `BRAINSTORM.md` | Risque identifié | Décision recommandée |
|---|---|---|
| **Direction Artistique autonome + assets lourds** (`.blend`, `.glb`, vidéos, S3/R2, Git LFS — Thème 3) | Hors cœur de valeur en V1 ; surcharge d'ingestion média | **Recadrer en V0.5/V1** : **Contrat Design System** lean + espace d'exploration léger (images, liens, snippets `< 200 Ko`). Reporter `.blend`/vidéos/LFS/S3 en **V1.5/V2**. |
| **Triple empilement Diagnostics + Mesures DOM en iframe** (Thème 2) | Surcharge cognitive ; injecter un script dans une iframe Next.js casse l'hydratation React 19 / CSP | **Fusionner & couper** : une seule vue « Diagnostics de Surface » (*États & Droits · Empathie · Sécurité*) sans moteur d'héritage complexe en V1. Contraste WCAG/APCA statique sur tokens en V1.0 ; mesures DOM (overflow/Axe) reportées en **opt-in Chrome CDP / CI Playwright (V1.5)**. |
| **Mocks d'états `Vide` sans instrumentation sur RSC** (`ADR-0007`) | Techniquement illusoire sur React Server Components (accès DB serveur) sans instrumenter le code cible | **Acter le réalisme technique** : `Vide` sur RSC passe par un **Profil de preview** de jeu de données dédié ; le proxy assure `Chargement` / `Erreur` zéro-code ; le **Wireframe sémantique** couvre les états avant implémentation. |
| **Grill comme chatbot autonome + 5 SDK LLM dès le Jour 1** (`ADR-0003`) | Doublon avec les IDE agentiques + dette de maintenance | **Séquencer & structurer** : Grill = cartes de questions structurées (jamais de chat libre ni de terminal maison). **V0.1** = MCP + Copier le Pack + Grill déterministe ; **V1.0** = +1 connecteur OpenAI-compatible (OpenRouter/Ollama) + 1 runner CLI générique. |
| **Linear 3 couches rigides (`Front / Back / Tests`)** (`ADR-0006`) | Chaque organisation structure Linear différemment (labels, sous-tickets, équipes) | **Assouplir en V0.5** : lien `Élément ↔ 1..N tickets` avec remontée du statut natif + mapping de couches **configurable** par labels/sous-tickets. |
| **Moteur dédié pour Surfaces hors-app** (Thème 2) | Complexité inutile du modèle de données | **Unifier** : une **Surface hors-app** est une **Surface** standard avec `channel` (`email | notification | webhook | billing`) et un **Wireframe sémantique** minimal (déclencheur, message clé, CTA de retour). |

### Relais d'adoption au-delà du solo-dev

1. **Agences digitales, studios produit & freelances** : vendre une *Phase 0* livrée en `.routeloom/` + **Walkthrough** cliquable, puis utiliser le simulateur *Blast Radius* en rendez-vous client pour objectiver le coût d'un changement de périmètre.
2. **Reprise de legacy, Due Diligence (M&A) & Onboarding** : `routeloom scan` cartographie 50–200 routes en quelques secondes et quantifie la dette d'états/sécurité ; le Walkthrough + historique des **Décisions** remplace les wikis obsolètes dès le jour 1.
3. **Audits sécurité fonctionnelle & conformité (FinTech / HealthTech / SOC 2 / AI Act)** : livrer des constats d'audit sous forme de Pull Request contenant des **Propositions** en quarantaine, consommables en **Packs de contexte**.
4. **Alignement PM / Design / Engineering** : commentaires de PR lisibles (`routeloom diff --format md`) et, en V1.5, aperçus statiques de Walkthrough par PR.
5. **Distribution écosystème via *Loom Packs* d'éditeurs infra** : Stripe, Clerk, WorkOS, Supabase ou Resend peuvent publier des *Loom Packs* Apache-2.0 prêts à importer (Auth B2B + Invitations + emails + Passe Sécurité Fonctionnelle).

---

## 2. Synthèse des Meilleures Idées Novatrices (Impact / Effort)

| # | Idée novatrice | Impact | Effort | Palier | Valeur concrète & garde-fous |
|---|---|---|---|---|---|
| 1 | **Simulateur de rayon d'explosion (*Blast Radius* / « What-If »)** | Très fort | Faible | **V0.1** | Convergence unanime (Produit, UX, Entreprise, Archi). Exécute le BFS `petgraph` en *dry-run* avant de remplacer une **Décision** ou règle RLS : illumine sur le Canvas et chiffre exactement les **Surfaces**, **Scénarios d'usage**, tickets et contrôles sécurité impactés *avant* arbitrage. |
| 2 | **Archéologie Inversée (`routeloom scan` — Instant X-Ray)** | Très fort | Faible–Moyen | **V0.1** | Cheval de Troie sur projet Next.js existant : en < 5 s (lecture seule, zéro LLM), cartographie les routes `app/`, leurs fichiers d'états (`loading`/`error`/`not-found`/`forbidden`/`unauthorized`) et affiche une radiographie immédiate des trous ergonomiques. |
| 3 | **Product CI & Drift Gate (`routeloom check` + `diff` + `pr-guard`)** | Très fort | Faible–Moyen | **V0.1 → V0.5** | Le `tsc --noEmit` du produit (binaire Rust hors-ligne, export SARIF, commentaire Markdown PR). Détecte les routes code non déclarées, les éléments **À réconcilier** touchés par la PR, les trous de **Passe Sécurité Fonctionnelle** et, en `pr-guard` opt-in strictement syntaxique, les hex hardcodés / imports UI hors Contrat Design System. |
| 4 | **Linter d'Ergonomie Produit & Asymétrie UI/RLS déterministe** | Fort | Faible | **V0.2 → V0.5** | Règles `petgraph` temps réel à zéro token : **Surfaces** orphelines, culs-de-sac sur états `Vide`/`Erreur`, profondeur de friction excessive pour un Persona quotidien, et **contradiction UI/RLS** (action exposée à un rôle interdit par la matrice RLS de l'**Objet métier**). |
| 5 | ***Loom Packs* & Packs de conformité déclaratifs** | Très fort | Moyen | **V0.5 → V1.5** | Sous-graphes complets purement déclaratifs (TOML/JSON, zéro code exécutable) injectés en quarantaine (*Propositions*) : parcours métier (Auth B2B, Billing/Dunning) puis packs conformité (RGPD PII/rétention, SOC 2, EAA, AI Act) qui alimentent Grill et **Matrice des trous**. |
| 6 | **Chronologie Produit & Diff Visuel de Branche (*Git Time-Travel*)** | Fort | Moyen | **V0.5 → V1.0** | Reconstruit le graphe entre `main` et la branche courante : surligne ajouts (vert), modifications/**À réconcilier** (ambre) et suppressions (rouge) directement sur le Canvas, plus `git blame` produit jusqu'à la **Décision** d'origine. |
| 7 | **Boucle de preuve Tests existants → Canvas (read-only)** | Fort | Moyen | **V1.5** | *Recadrée après contre-expertise* : ne génère pas de squelettes E2E fragiles couplés au DOM. Le **Pack de contexte** demande à l'agent de code de taguer ses tests (`@RM-XXX`, `@SC-XXX`, `@SEC-XXX`), et RouteLoom réingère en lecture seule les rapports (Playwright JSON / JUnit) pour allumer la preuve vert/rouge sur le Canvas. |
| 8 | **Manifeste vérifiable de conformité PR & Export Dossier d'Architecture** | Fort (Ent.) | Faible–Moyen | **V1.0 → V1.5** | *Recadré honnêtement* : manifeste vérifiable par la CI (hash `.routeloom/`, Décisions et Règles actives, origine déclarative `human | ai-proposal`, approbations CODEOWNERS sur auth/RLS) — jamais vendu comme preuve cryptographique du prompt LLM local — + export statique HTML/MD/PDF pour comités et clients. |

---

## 3. Blueprint UX Calme & Différenciant

**Principe directeur** : calcul puissant sous le capot (`petgraph`, `oxc_parser`, RLS, cascades), mais **rendu esthétique, aéré et à rythme humain** (esprit Linear × Zed × Canva) — zéro « cockpit à 200 km/h ».

### A. Les 5 premières minutes (Double accueil sans configuration bloquante)

- **0:00 → 0:15 — Ouverture sobre** : fond mat neutre, 2 cartes généreuses : **« Partir d'une feuille blanche »** ou **« Brancher un projet existant »**. En marge discrète en bas : projets récents + une pastille d'état IA détecté (`MCP actif · CLI détecté · Mode autonome`).
- **Parcours A — Projet vierge (effet waouh à ~3 min, même en V0.1 zéro-IA)** :
  1. Phrase d'ancrage courte (ou sélection d'un Template / *Loom Pack*).
  2. **Grill déterministe local (5 cartes séquentielles max, bouton « Plus tard »)** : *multi-tenant ? rôles ? billing/paywall ? actions sensibles ? surfaces hors-app ?*
  3. **Révélation calme (< 100 ms)** : 4 à 6 **Surfaces fantômes**, 2 **Objets métier** (avec ébauche RLS) et un premier **Scénario d'usage** se dessinent en fondu maîtrisé.
  4. **Première victoire** : bouton **« Rejouer le parcours »** (Walkthrough immédiat) + bouton **« Copier le Pack / Brancher en MCP »** pour passer la main à l'agent habituel de l'utilisateur.
- **Parcours B — Projet Next.js existant (effet waouh en < 30 s)** :
  1. Scan lecture seule Rust (`< 1 s`), badge rassurant *« Lecture seule · `.env` ignoré »*.
  2. Les routes `page.tsx` apparaissent regroupées par domaine (`Auth`, `App`, `Settings`) en **Surfaces** compactes. Les routes `route.ts` / Server Actions **ne polluent pas la toile** : elles peuplent la vue **Objets métier / RLS** et apparaissent en discrets liens d'actions sur les Surfaces appelantes (`ADR-0009`).
  3. Un seul bandeau calme en bas résume (*« 14 surfaces · 3 zones sans scénario · 5 états vides à vérifier »*), sans guirlande d'alertes rouges. Clic sur une Surface → preview locale authentifiée ou copie du premier **Pack de contexte**.

### B. Architecture visuelle calme (90 % de toile libre)

- **Barre supérieure fine (44 px)** : 3 espaces parallèles (**Décisions · Direction & System · Canvas**) + à droite 3 contrôles sobres : **Lentille Persona / Rôle / Plan**, compteur calme de la file de **Propositions**, et `⌘K`.
- **Rails non-bloquants** : une pilule unique en bas à gauche résume la progression globale (*Intention → Wireframe → Maquette → Livrée*) ; le détail des zones incomplètes ne s'ouvre qu'au clic.
- **Inspecteur droit éphémère** : fermé par défaut ; s'ouvre à la sélection avec **3 onglets max** (*Essentiel · Diagnostics [États, Empathie, Sécu] · Liens / Tracker*).
- **Discipline chromatique sémantique** : neutre mat + dot-grid discret ; la couleur ne porte que du sens — **ambre doux** = **À réconcilier**, **bleu-violet discret** = **Proposition** en quarantaine, **vert sauge** = validé/livré, **gris voilé** = hors rôle/contexte.
- **Zoom sémantique à 3 paliers sur le Canvas 2D** :
  - *Macro (≤ 50 %)* : quartiers de domaine, liens pondérés par importance de parcours, halos ambre **À réconcilier**, zéro micro-texte.
  - *Atelier (50–110 %)* : **Surfaces** compactes (titre, palier de **Fidélité progressive**, 5 pastilles d'états, max 3 badges `RM-XXX` + `+N`, mini-badge Tracker).
  - *Focus (> 110 % ou « Déplier »)* : la Surface se déplie en place pour exposer son **Wireframe sémantique** ou sa **Maquette vivante** et ses 5 états câblables, en estompant doucement le reste de la toile.
- **Arbre de Décisions éditorial** : outliner horizontal structuré (jamais un fil de chat) montrant formulation ferme, alternatives écartées repliées sous un chevron et rayon d'impact exact.
- **Rythme adaptatif du Grill (3 modes)** : *Fondation* (séries courtes de 3–5 cartes), *Croisière* (silence par défaut, pastille en marge sur angle mort critique), *Zen / Off* (uniquement à la demande via `⌘K`).
- **File calme de Propositions IA** : zéro mutation silencieuse ni clignotement pendant les sessions MCP live (`ADR-0003`). Regroupement discret (*« +3 propositions · Voir »*), calque optionnel *« Fantômes IA »* en pointillés sur la toile, triage clavier façon Linear (`A` Accepter, `E` Ajuster, `R` Rejeter avec motif).

### C. Combler les angles morts humains des agents IA

1. **Wireframe sémantique (< 120 tokens pour l'agent)** : grille 12 colonnes Desktop / empilement Mobile bâtie sur **~10 blocs métier nommés** (*En-tête d'action, Filtres, Résumé/KPI, Liste en volume, Éditeur/Formulaire, Tiroir latéral, État vide, Preuve/Confiance, Action principale, Bloc secondaire*). Chaque bloc porte 3 attributs légers : **Intention**, **Priorité de lecture (`P1/P2/P3`)**, **Contrainte terrain** (ex. `> 500 lignes : virtualisation`, `mobile 375 px : sous le pli`). Croquis papier ou Excalidraw épinglable à côté comme **Asset**.
2. **Grille d'empathie par Archétypes (unifiée dans « Diagnostics de Surface »)** : chaque **Persona** porte 4 curseurs concrets (*Fréquence, Interruptions, Aisance numérique, Coût d'erreur*). L'archétype de Surface (*Éditeur/Devis, Dashboard, Liste en volume, Modale de validation, Paramètres*) n'affiche que **4 à 6 questions ciblées** (divulgation progressive) couplées dans le même langage calme aux contrôles de **Passe Sécurité Fonctionnelle** (compilés en critères d'acceptation).
3. **Walkthrough interactif (`W`) dès l'Intention / Wireframe** : toile estompée à 20 %, étape centrée avec un ruban humain à 4 repères (*Contexte Persona · Vérité active `RM-XXX`/RLS avec bascule « Et si Invité ? » · Score de friction cumulé · Bouton « Signaler une friction »*) et bifurcation à chaud vers les états limites (`Vide`, `Erreur`, `Non autorisé`).

### D. Cinq interactions signatures (validées techniquement)

1. **Diff spatial de réconciliation (*Blast Radius*)** : prévisualisation en ambre de l'onde de choc avant confirmation d'une **Décision**, suivie d'une file guidée (`→`) avec diff avant/après sur chaque élément **À réconcilier**.
2. **Lentille Persona / Rôle / Plan en 2 temps** : capsule magnétique en bas basculant instantanément (~200 ms CSS/Zustand) le graphe (voile *Non autorisé*, paywalls, champs RLS masqués) + **refresh asynchrone non-bloquant** uniquement sur les 1–2 iframes en focus.
3. **Glisser-déposer à anneau radial** : déposer PNG, croquis ou lien ouvre un anneau à 3 cibles conformes au glossaire (**Référence de Wireframe · Direction Artistique · Contrat Design System**), avec provenance et miniature `< 200 Ko` automatiques (`ADR-0005`/`0008`).
4. **Palette `⌘K` vitesse Zed** : `règle` (capture `RM-XXX` + alerte contradiction), `pack` (copie du **Pack de contexte** avec budget tokens exact `~1 420 tokens · 0 décision remplacée`), `grill`, `reconcile`.
5. **Split côte à côte Wireframe ↔ Maquette vivante** *(préféré au swipe superposé pour éviter tout désalignement de hauteur/scroll sur iframe)* : blocs sémantiques `P1/P2/P3` à gauche face à la vraie page Next.js à droite pour repérer en 2 secondes tout écart entre intention validée et implémentation.

---

## 4. Stratégie Intégration Entreprise, Sécurité & Apache-2.0

### A. Intégration Git-native (10 à 500 ingénieurs sans trahir `ADR-0001`)

- **Mono-repo & multi-squads** : un `manifest.toml` par application (`apps/web/.routeloom/`, `apps/admin/.routeloom/`) + dossier fédérateur optionnel `.routeloom/shared/` (Décisions transverses, Contrat Design System, Objets métier partagés). **Packs de contexte** scopés au package cible + ses dépendances explicites. Multi-dépôts via référence versionnée/hashée en lecture seule.
- **Anti-collision inter-branches** : identifiants techniques **ULID opaques immuables** (`dec_<ulid>`, `rm_<ulid>`, `surf_<ulid>`) pour noms de fichiers et arêtes + champ `code` humain découplé (`DEC-014`, `RM-018`) dont l'unicité est vérifiée/réparable en CI (`routeloom check --fix-codes`) sans casser aucun lien.
- **Revue PR lisible & CODEOWNERS natif** :
  - `routeloom diff --base origin/main --format md` commente automatiquement la PR avec le delta métier exact (Décisions remplacées, Surfaces passées **À réconcilier**, changements RLS, exigences de Passe Sécurité Fonctionnelle).
  - Le découpage granulaire (`ADR-0008`) permet d'exploiter nativement `CODEOWNERS` : `.routeloom/decisions/` → Staff/PM, `.routeloom/objects/` → AppSec/RSSI, `.routeloom/design/` → Design Ops.
- **Gates CI déterministes & hors-ligne (`routeloom check --ci`)** : binaire Rust sans LLM, modes `--warn` / `--baseline` / `--strict`, export **SARIF** (GitHub Code Scanning / GitLab Security) :
  - Intégrité référentielle (`MissingRef`, doublons de `code`, cycles de décisions).
  - **Gate « À réconcilier »** ciblé (bloque si la PR modifie le code d'une Surface encore **À réconcilier**, ou en gate pré-release — sans bloquer les hotfixes non liés).
  - **Gate Passe Sécurité Fonctionnelle** (bloque toute Surface *Maquette vivante / Livrée* exposant une mutation sensible ou un Objet multi-tenant sans matrice RLS ni critères sécurité validés).
  - **Gate Quarantaine & Hygiène** (aucune **Proposition** non tranchée dans la vérité officielle, miniatures `< 200 Ko`, absence de `.routeloom/local/` suivi par Git).
  - **`pr-guard` opt-in (100 % syntaxique)** : nouvelles routes `page.tsx`/`route.ts` sans fiche Surface/action, hex/rgb littéraux ou classes Tailwind arbitraires `[#...]` hors tokens, imports UI bannis/hors registre. Tout jugement sémantique reste humain, jamais bloquant en CI.
- **Auditabilité (SOC 2 / ISO 27001 / DORA)** : commits Git signés + CODEOWNERS + métadonnées concises à la validation (`origin: human | ai-proposal:<provider>`, `reviewed_by`, `supersedes`, `rationale`) sans jamais committer de prompts bruts sensibles.

### B. Threat Model interne & Mode Air-Gapped

| Surface d'attaque | Menaces clés | Contrôles obligatoires (design-by-default) |
|---|---|---|
| **Serveur & proxy local `axum` (`127.0.0.1`)** | DNS rebinding, CSRF cross-origin, SSRF (preview / fetch registres), XSS SVG | Bind strict loopback ; jeton CSPRNG éphémère (`HttpOnly; SameSite=Strict` + header anti-CSRF) ; validation stricte `Host` + `Origin` + `Sec-Fetch-Site` ; anti-SSRF (résolution DNS pré-connexion, blocage `169.254.169.254` et RFC1918 hors `localhost:<port-dev>` allowlisté, re-validation de chaque redirection, quotas taille/timeout) ; CSP stricte et sanitization SVG. |
| **Profils de preview auth (`ADR-0007`)** | Fuite d'identifiants dans Git, MCP ou prompts ; ciblage accidentel de la prod | **Stockage physique hors dépôt** (`$XDG_DATA_HOME/routeloom/repos/<repo_id>/` + OS `keyring`, fallback chiffré `0600` en headless/WSL) — immunité totale contre `git add -f` et **zéro accès FS depuis `routeloom mcp`** ; garde-fou dur bloquant les previews/mocks hors loopback allowlisté. |
| **Scanner statique (`oxc_parser`)** | Path traversal, symlinks hors repo, exécution de code cible, DoS AST, lecture `.env` | Canonicalisation + ancrage strict `starts_with(repo_root)`, rejet des symlinks sortants ; denylist hardcodée inamovible (`.env*`, `*.pem`, `*.key`, `.git/`, `.routeloom/local/`) ; limites taille/profondeur/timeout ; **zéro exécution** (jamais d'eval `next.config.*` ni de scripts npm). |
| **Serveur MCP (`ADR-0003/0005/0011`)** | Prompt injection indirecte (code, Linear, Asset), *confused deputy*, flood | Quarantaine garantie par le typage Rust (`ReadOnlyGraph + ProposalWriter + AssetIngestor`, zéro API d'écriture officielle, zéro écriture `TrackerPort`) ; validation JSON Schema + bornes taille/débit ; balisage `untrusted: true` + provenance sur tout contenu externe inclus dans un Pack ; mode `--mcp-mode read-only` disponible. |
| **CLI locaux & clés BYOK/Linear** | Injection shell, fuite de clés vers un CLI tiers | `Command::new(bin).args(...)` sans jamais invoquer de shell (`sh -c`) ; `env_clear()` + allowlist stricte avant d'exécuter `claude`/`codex`/`agy` (la clé Linear et les sessions ne sont jamais transmises) ; clés API en OS `keyring` ou env éphémère. |

**Mode Air-Gapped & Zéro-IA (argument n°1 RSSI)** :
- Flags `--offline` / `network_policy = "air-gapped"` coupant toute sortie HTTP hors loopback au niveau moteur, et `--no-ai` garantissant un outil 100 % fonctionnel sans aucun LLM.
- **Zéro télémétrie par construction** (aucun beacon ni crash-reporter).
- Compatibilité native **Ollama / vLLM** + support des **proxys corporate (`HTTPS_PROXY`)** et **CA privées d'entreprise** (`rustls` configuré avec les magasins de certificats natifs OS / `SSL_CERT_FILE`).

### C. Modèle Open-Core éthique & Supply Chain (`ADR-0013`)

- **Anti-rug-pull (`OPEN_CORE_PLEDGE.md`)** : cœur local-first, format `.routeloom/` (`schema_version` + migrations), scanner, moteur `petgraph`, CLI, MCP, mode air-gapped et gates CI/SARIF restent **à jamais Apache-2.0** (zéro re-licensing BSL/SSPL, zéro upsell en CLI/CI, réversibilité totale).
- **Frontière commerciale légitime (future, hors cœur)** : ne pas taxer SSO/RBAC sur Git (déjà fournis par GitHub/GitLab). Monétiser uniquement des services séparés à valeur ajoutée : collaboration temps réel hébergée (hors V1 selon `ADR-0001`), hébergement managé d'assets lourds/walkthroughs partageables avec SSO/SCIM pour parties prenantes non-techniques, dashboards portfolio CTO multi-dépôts, support/SLA entreprise.
- **Gouvernance & extensions** : contributions sous **DCO (`Signed-off-by`)** ; séparation stricte entre **extensions déclaratives** (Archétypes, Grilles d'empathie, Packs conformité, *Loom Packs* — TOML/JSON validés par schéma, zéro code exécutable) et **connecteurs exécutables** (`ScannerPort`/`TrackerPort` **out-of-process** via JSON-RPC stdio + manifeste de permissions, épinglés par hash dans `.routeloom/extensions.lock`).
- **Supply Chain dès V0.x / V1.0** : `cargo audit`, `cargo deny` (blocage de toute dépendance GPL/AGPL contaminante), `pnpm audit --frozen-lockfile`, **SBOM double** (CycloneDX/SPDX couvrant les crates Rust **et** le bundle Studio JS), signatures **Sigstore Cosign** + **npm Trusted Publishing (OIDC)**, `SECURITY.md` avec divulgation coordonnée.

---

## 5. Architecture Systèmes : Pièges Critiques & Solutions

### Les 5 pièges techniques majeurs (et leurs solutions validées)

1. **Piège A — Scanner AST Next.js App Router (`oxc_parser` sans `tsc`)**
   - *Piège* : un scan naïf rate Route Groups `(app)`, Parallel/Intercepting Routes (`@modal`, `(.)photo`), alias `tsconfig.json`, `<AppLink>` wrappés, barrels `index.ts`, et casse tous les liens dès qu'un dossier est renommé.
   - *Solution (scanner 3 couches)* : **(1) Couche FS déterministe** (`ignore` crate) mappant directement `page.tsx` et les états `loading.tsx`, `error.tsx`, `not-found.tsx`, `forbidden.tsx`, `unauthorized.tsx` (fiable à 100 % dès V0.1) + extraction séparée des `route.ts` comme endpoints d'Objets métier ; **(2) Couche AST + Imports (`oxc_parser` + `oxc_resolver`)** résolvant `tsconfig` sur profondeur bornée (3–4 niveaux hors `node_modules`), constantes littérales/templates, primitives Next.js + primitives projet configurables (`Dialog`, `Sheet`, `AppLink`) ; **(3) Identité ULID immuable (`surf_<ulid>`) + `code_binding { route_pattern, entry_file, fingerprint }` + `origin/confidence`**. Renommage = rattachement proposé à l'humain, jamais suppression destructive. En V1, lecture opportuniste de `.next/types/routes.d.ts`.

2. **Piège B — Previews authentifiées isolées en `<iframe>` sur `localhost` (`ADR-0007`)**
   - *Piège* : le navigateur partage un unique cookie jar sur `localhost` (RFC 6265), `X-Frame-Options` / `CSP` bloquent l'iframe, `SameSite` et `Origin == Host` cassent les Server Actions Next.js, les redirections 302 éjectent vers `localhost:3000`, et `Vide` sur un RSC serveur ne se mocke pas sans instrumenter la cible.
   - *Solution (Reverse-Proxy `axum` hybride + `*.localhost`)* :
     - Chaque **Profil de preview** est servi sur un sous-domaine loopback RFC 6761 (`http://<profile_id>.localhost:<proxy_port>` — résolu nativement en `127.0.0.1` et *Secure Context* sans toucher `/etc/hosts`, fallback `127.0.0.1:<port_dedie>`).
     - **Modèle hybride propre** : les cookies `HttpOnly` sont interceptés et conservés dans un **Cookie Jar serveur chiffré par profil** côté Rust (hors dépôt : `$XDG_DATA_HOME/routeloom/repos/<repo_id>/` + OS `keyring`, jamais exposés au navigateur ni au MCP), tandis que les cookies non-`HttpOnly` et `localStorage`/`IndexedDB` sont isolés par origine `<profile_id>.localhost` (strip systématique de `Domain=` sur `Set-Cookie`).
     - Le proxy strippe `X-Frame-Options`, réécrit `frame-ancestors`, `Host`/`Origin` (Server Actions), **`Location:` (3xx) et `x-nextjs-redirect`** (anti-éjection), et proxifie les WebSockets HMR.
     - Alimentation universelle par **Login assisté** dans une popup proxyée (compatible NextAuth, BetterAuth, Supabase, Magic Link ; limite assumée : les IdP OAuth à `redirect_uri` strict nécessitent soit `*.localhost` en callback dev, soit un endpoint/token dev).
     - **États transitoires réalistes** : `Chargement` (throttling ciblé) et `Erreur` (HTTP 500) zéro-code au proxy ; `Vide` sur RSC via un Profil de preview dédié (ou adaptateur dev opt-in).

3. **Piège C — Intégrité référentielle & anti-conflits Git multi-fichiers (`ADR-0002`, `ADR-0008`)**
   - *Piège* : écrire le statut **À réconcilier** dans 40 fichiers sur disque lors d'un changement de **Décision** recrée l'avalanche de conflits Git qu'`ADR-0008` voulait éviter ; les merges parallèles peuvent laisser des références pendantes ou des collisions `DEC-015`.
   - *Solution* : **statut « À réconcilier » 100 % calculé en RAM par `rev_hash` (`blake3` 8 hex sur champs sémantiques)** — chaque élément dépendant stocke uniquement `validated_refs = { "<ulid>": "<rev_hash>" }`. Modifier une Décision ne touche **qu'un seul fichier Git** ; `petgraph` calcule instantanément la cascade (et le *Blast Radius* en dry-run) en `< 0,2 ms`. Identité sur ULID immuable + `code` lisible découplé ; loader résilient générant des nœuds `MissingRef` réparables (bloquants en CI) ; écritures atomiques (`temp + rename`) ; debounce FS 120 ms respectant `.git/index.lock` ; sérialisation canonique (`BTreeMap` triées, LF).

4. **Piège D — Performance `@xyflow/react` & audits visuels (`ADR-0004`, `ADR-0010`)**
   - *Piège* : 15–30 iframes montées = `> 1 Go` RAM et zoom saccadé ; démonter les `<Handle>` au repliage détache les arêtes ; injecter un script d'audit DOM dans l'iframe proxifiée provoque des erreurs d'hydratation React 19 / CSP.
   - *Solution* : **max 1–2 iframes actives simultanément** (au focus / Walkthrough uniquement), toutes les autres Surfaces affichant leur **Wireframe sémantique** DOM/SVG léger (ou dernière capture passive) ; `pointer-events: none` sur l'iframe pendant `onMoveStart..onMoveEnd` ; 5 `<Handle id="state:*">` permanents + `useUpdateNodeInternals(id)` ; LOD zoom quantifié en 3 seuils discrets + `onlyRenderVisibleElements={true}` + store Zustand normalisé ; **zéro injection script dans l'iframe** (contraste WCAG/APCA statique sur `contract.toml` en V1.0, audits DOM overflow/Axe via Chrome CDP opt-in ou CI Playwright en V1.5).

5. **Piège E — Synchro live MCP `stdio` ↔ Studio `axum` multi-processus (`ADR-0003`, `ADR-0005`, `ADR-0010`)**
   - *Piège* : `routeloom mcp` (spawé par l'IDE en `stdio`) et `routeloom dev` (Studio `axum`) sont deux processus OS distincts, avec risque de double graphe, accès concurrents et pollution `stdout` JSON-RPC.
   - *Solution (Daemon unique par dépôt + Thin Bridge)* : `routeloom dev` démarre le Daemon (`127.0.0.1:<port>`) et écrit `.routeloom/local/daemon.json` (`0600`). `routeloom mcp` se branche en **pont léger `stdio ↔ HTTP/SSE`** (`< 2 ms`, 1 seul graphe en RAM, push temps réel au Studio via SSE `/api/events` avec `Last-Event-ID`), ou tourne en standalone avec verrou `fs2` (`.routeloom/local/repo.lock`) si le Studio est fermé. Logs strictement sur `stderr`/fichier. Séparation physique totale : `routeloom mcp` ne reçoit que `ReadOnlyGraph + ProposalWriter + AssetIngestor` et n'accède jamais au dossier externe `$XDG_DATA_HOME/routeloom/` des sessions auth.

- **Piège bonus packaging (`ADR-0010`)** : proscrire tout téléchargement binaire en `postinstall` npm (bloqué par `--ignore-scripts` en entreprise). Utiliser le pattern **Biome / oxc / esbuild** (`optionalDependencies` binaires précompilés par OS/arch via `cargo-dist`) + Studio embarqué `rust-embed` (brotli/gzip) + types Rust → TS générés (`ts-rs` + `schemars`) vérifiés en CI.

### Architecture concrète (Workspace, 4 Ports, `petgraph` & `.routeloom/`)

- **Workspace Cargo (`crates/`) + `apps/studio/`** : `routeloom-model` (ULID, `blake3`, `schemars`, `ts-rs`) · `routeloom-store` (TOML canonique, atomique, watcher, lock) · `routeloom-graph` (`petgraph`, cascades, *Blast Radius*, Packs N1/N2/N3, frictions) · `routeloom-ports` (4 traits neutres) · adaptateurs (`scanner-nextjs`, `tracker-md`, `tracker-linear`, `assets`, `ai`) · `routeloom-server` (`axum` + SSE + proxy isolé + `rust-embed`) · `routeloom-mcp` · `routeloom-cli`.
- **Les 4 Ports (`ADR-0012`)** :
  - `ScannerPort` (stateless, read-only) : `detect` / `scan` → `DiscoveredSurface` + `DiscoveredLink` + `DiscoveredEndpoint`, réconciliés dans `routeloom-graph`.
  - `TrackerPort` (miroir unidirectionnel, `ADR-0006`) : `pull_status` (couches configurables) + `create_ticket` (uniquement post-validation humaine, y compris ticket d'évolution sur **À réconcilier**).
  - `AssetIngestPort` (`ADR-0005`/`0008`) : validation MIME/taille → `blake3` → source lourde hors Git → miniature WebP `< 200 Ko` committée + événement SSE.
  - `AiProviderPort` (`ADR-0003`) : `generate_proposals(AiTask, &ContextPack)` → sortie structurée JSON Schema vers quarantaine uniquement.
- **Moteur `petgraph` (`StableDiGraph`)** : arêtes **normatives** (`Governs`, `Constrains`, `Supersedes`, `DependsOn`, `TrackedBy` avec `validated_rev` — vérifiées acycliques) séparées des arêtes **topologiques** (`NavigatesTo`, `VisitsStep`, `Reads`, `Mutates { required_rls }`). Assembleur de **Packs de contexte** (`ADR-0011`) à 3 niveaux : N1 Macro (`≤ 2k` tokens), N2 Ciblé par priorité (P1 fiche + Décisions/Règles `Active` uniquement + RLS/Sécu ; P2 voisinage 1 saut ; P3 extrait Contrat Design System par archétype ; `estimated_tokens` + `truncated_ids`), N3 `get_entity(id)`.
- **Arborescence `.routeloom/` (TOML canonique recommandé) & séparation des domaines** :

```text
.routeloom/                          # VERSIONNÉ GIT (source unique)
├── .gitignore                       # Auto-généré : ignore `local/`
├── manifest.toml                    # schema_version = 1, projet, config adaptateurs
├── decisions/dec_<ulid>.toml
├── rules/rm_<ulid>.toml
├── objects/obj_<ulid>.toml          # Champs, relations, endpoints, matrice RLS, Sécu Fonctionnelle
├── personas/pers_<ulid>.toml
├── surfaces/surf_<ulid>.toml        # Fidélité, archétype, channel, code_binding, wireframe, validated_refs
├── scenarios/scen_<ulid>.toml
├── design/{direction.toml, contract.toml}
├── assets/{ast_<ulid>.toml, thumbs/<id>.webp}
├── canvas/layout.toml               # Coordonnées x/y/collapsed triées par ID (exclu du rev_hash)
├── backlog/BACKLOG.md               # TrackerPort Markdown zéro-config
└── local/                           # GITIGNORÉ — NON-SENSIBLE UNIQUEMENT (accessible Daemon/MCP)
    ├── daemon.json                  # PID, port, token éphémère (0600)
    ├── repo.lock                    # Verrou inter-processus fs2
    ├── proposals/                   # Quarantaine IA locale par défaut (`proposal stage` pour PR)
    ├── assets/                      # Sources lourdes locales hors Git
    ├── thumbs/                      # Vignettes locales de preview
    └── cache/                       # Cache AST incrémental (mtime + blake3)

$XDG_DATA_HOME/routeloom/repos/<repo_id>/   # HORS DÉPÔT — INVISIBLE AU MCP & IMMUNISÉ CONTRE GIT
├── profiles.toml                    # Métadonnées des Profils de preview (URLs dev loopback)
└── sessions/                        # Cookie jars chiffrés (secrets en OS keyring, fallback 0600)
```

---

## 6. Feuille de Route Concrète : Paliers V0.1 → V1.0 (et V1.5/V2)

| Palier | Durée cible | Périmètre livré (utilisable en conditions réelles) | Critère de validation terrain |
|---|---|---|---|
| **V0.1 — Cartographe vivant & Vérité unique** | **1–2 sem.** | Workspace Cargo (`model`, `store`, `graph`, `ports`, `scanner-nextjs` FS + `oxc_parser`/`oxc_resolver`, `server` `axum` + SSE, `mcp` bridge `stdio`). Studio React Flow : double accueil (feuille blanche avec Grill déterministe 5 cartes + Templates vs scan Next.js), Surfaces compactes↔dépliables 5 états, Surfaces fantômes, Arbre de Décisions + cascade **À réconcilier** (`rev_hash`) + *Blast Radius* dry-run. Packs N1/N2/N3 + bouton « Copier le Pack », `propose_change` en quarantaine locale, `routeloom check` de base. | Ouvrir un vrai SaaS Next.js (20+ routes) → carte + états manquants en `< 5 s`, simuler & valider un changement de Décision, voir la cascade live et livrer un Pack `< 3k` tokens à un agent MCP. |
| **V0.2 — Fidélité progressive, Previews auth & Walkthrough** | **+2–3 sem.** | **Wireframe sémantique** natif (~10 blocs typés) + paliers de fidélité + split côte à côte *Wireframe ↔ Maquette vivante*. Reverse-proxy `axum` durci (`*.localhost`, Cookie Jar serveur hybride, réécriture `Location:`, login assisté, stockage auth `$XDG_DATA_HOME` + `keyring`, max 1–2 iframes au focus, `Chargement`/`Erreur` zéro-code). **Personas/Rôles** + Lentille 2 temps, **Scénarios d'usage** + **Walkthrough (`W`)** + Linter ergonomie `petgraph`, **Matrice des trous** V1. | Rejouer un parcours complet en comparant *Admin* vs *Invité* sur de vraies pages Next.js authentifiées sans aucune fuite d'identifiants. |
| **V0.5 — Règles Métier, Backend/RLS, Design System & Trackers** | **+3–4 sem.** | Registre **Règles métier** (`RM-XXX`), **Objets métier + matrice RLS** (`ADR-0009`, incluant endpoints `route.ts`), **Passe Sécurité Fonctionnelle** + détection d'asymétrie UI/RLS. `routeloom check --ci` (SARIF, gates progressifs), `routeloom diff --format md`, `pr-guard` syntaxique opt-in, Diff visuel Git sur le Canvas. **Contrat Design System** lean + **Direction Artistique** légère + `AssetIngestPort` (images/liens/snippets `< 200 Ko`). `TrackerPort` : Backlog Markdown + **Linear** (couches configurables + ticket d'évolution sur **À réconcilier**). | Boucle complète sur un sprint réel : specs compilées sans contradiction, gate CI vert + diff lisible en PR, traçabilité Linear active. |
| **V1.0 — Distribution 1-commande, Modes IA complets & Durcissement** | **+3–4 sem.** | `AiProviderPort` structuré (zéro chatbot) : 1 connecteur HTTP OpenAI-compatible (OpenRouter / Ollama / vLLM) + 1 runner CLI générique (`claude`/`codex`/`agy`, `env_clear()`, sans shell) + questions de Grill générées depuis les trous du graphe. Modes `--offline` / `--no-ai`, CA privées `rustls`, contrastes WCAG/APCA statiques sur `contract.toml`, manifeste vérifiable PR. Packaging précompilé (`cargo-dist`, `npx routeloom` par `optionalDependencies` sans `postinstall`, Homebrew, `cargo`, `rust-embed`, SBOM double + Cosign). Scanner Next.js enrichi (Parallel/Intercepting routes, `.next/types/routes.d.ts`). Doc open source Apache-2.0 (`OPEN_CORE_PLEDGE.md`, DCO, extensions déclaratives & out-of-process). | Installation zéro-Rust en 1 commande sur macOS/Linux/Windows, fonctionnement 100 % validé en mode air-gapped et avec un agent MCP/CLI/Ollama. |

**Explicitement reporté en V1.5 / V2** : réingestion read-only de rapports de tests (`@RM-XXX`/`@SC-XXX`/`@SEC-XXX`), audits DOM live (overflow 375 px / Axe via opt-in Chrome CDP ou CI Playwright), lecture read-only de schémas DB (Prisma / Drizzle / SQL Supabase), export **Walkthrough** HTML statique & Dossier d'Architecture, Packs de conformité complets (RGPD / SOC 2 / EAA / AI Act) & écosystème *Loom Packs*, assets lourds d'équipe (`.blend`, `.glb`, vidéos, S3/R2/Git LFS), scanners Vite/Remix/SvelteKit, connecteurs GitHub Issues/Jira, collaboration temps réel hébergée.

---

## 7. Arbitrages Clés à Soumettre à l'Utilisateur (5 Décisions)

Avant de modifier les ADR ou d'écrire la première ligne de code, 5 choix structurants méritent validation explicite :

1. **Format des fichiers versionnés `.routeloom/`** : acter **TOML canonique** (recommandé : lisible en PR Git, multi-ligne propre, économe en tokens + JSON Schema généré) plutôt que JSON canonique ?
2. **Amendement de `ADR-0007` (Isolation auth & réalisme RSC)** :
   - Déplacer les profils/sessions de preview **hors du dépôt** (`$XDG_DATA_HOME/routeloom/repos/<repo_id>/` + OS `keyring`) pour garantir l'immunité contre `git add -f` et la séparation physique stricte vis-à-vis de `routeloom mcp` ?
   - Acter que l'état `Vide` sur Next.js RSC passe par un **Profil de preview** de données (proxy limité à `Chargement`/`Erreur` zéro-code) et décaler les mesures DOM en preview (overflow/Axe) en V1.5 ?
3. **Amendement de `ADR-0001` / `ADR-0008` (Propositions & géométrie Canvas dans Git)** :
   - Stocker les **Propositions** IA dans `.routeloom/local/proposals/` par défaut (pour garder un `git status` propre en session live MCP) avec commande explicite `routeloom proposal stage` pour les committer en PR d'équipe/audit ?
   - Versionner la géométrie du canvas dans un fichier dédié `.routeloom/canvas/layout.toml` (trié par ID, exclu du `rev_hash`) plutôt qu'en local-only ?
4. **Périmètre V1 de la Direction Artistique & des Assets lourds (`ADR-0005` / `ADR-0008`)** : confirmer la priorité au **Contrat Design System** lean + assets légers (images/liens/snippets `< 200 Ko`) en V0.5/V1.0 et le report des médias lourds (`.blend`, `.glb`, vidéos, S3/R2/Git LFS) en V1.5/V2 ?
5. **Séquençage des 3 modes IA (`ADR-0003`) & souplesse Linear (`ADR-0006`)** : valider **V0.1 = MCP + Copier le Pack (+ Grill déterministe sans LLM)** → **V1.0 = +1 connecteur OpenAI-compatible (OpenRouter/Ollama) + 1 runner CLI générique** (sortie structurée en quarantaine uniquement, sans chatbot maison), ainsi qu'un mapping configurable par labels pour les couches Linear (`Front / Back / Tests`) ?
