---
status: accepted
---

# Fédération d'audits open source (SARIF/JSON) et moteurs AST embarqués

Plutôt que de réinventer des analyseurs statiques spécialisés qui existent et mûrissent depuis des années dans l'écosystème open source, RouteLoom assume son rôle de **compilateur de vérité produit et corrélateur cross-couches** via une architecture en deux niveaux, sous licence Apache-2.0 et sans gonfler le binaire :

- **Niveau 1 — Moteurs embarqués (licences compatibles MIT / Apache-2.0)** : `oxc` (AST TS/JS), `petgraph` (graphe sémantique) et **`sqlparser`** (Apache-2.0) pour analyser les migrations PostgreSQL à partir d'un véritable AST SQL (`ALTER TABLE`, `DROP TABLE`, `CREATE INDEX` non-concurrent, `ADD CONSTRAINT` sans `NOT VALID`, identifiants quotés et multi-lignes). Un repli par instruction protège la couverture des blocs PL/pgSQL (`DO $$ ... $$`).
- **Niveau 2 — Fédération de CLI open source externes et ingestion universelle** : sans liaison de licence ni dépendance obligatoire, RouteLoom ingère les formats standards produits par les outils spécialisés (même GPL/LGPL comme `squawk` ou `semgrep`) :
  - **SARIF 2.1.0 universel** (`semgrep`, `gitleaks`, `osv-scanner`, `trivy`, `oxlint`, `biome`, `eslint`, `squawk`, `codeql`) ;
  - **Connecteurs JSON spécialisés** (`lighthouse`, `knip`, `axe-core`) ;
  - **Injection optionnelle d'`axe-core`** dans la sonde headless Chrome CDP lorsqu'un script `axe.min.js` local est présent (`ROUTELOOM_AXE_CORE_PATH`, `node_modules/axe-core/axe.min.js` ou cache hors-Git) ;
  - **Détection et exécution opt-in lecture seule** (`routeloom tools`, `routeloom audit --with-tools`, `POST /api/audit/run-tools`) sans shell (`Command::new` direct, timeout borné, URL strictement loopback pour Lighthouse) ;
  - **Stockage hors-Git** (`$XDG_DATA_HOME/routeloom/<repo>/external-findings.json`) pour éviter tout bruit dans le dépôt cible tout en partageant les findings corrélés entre la CLI, le Studio et le serveur MCP.
- **Corrélation cross-couches** : chaque finding externe est projeté sur les `Surface`, `DomainObject` et zones impactés, reflété dans les scores d'audit (`AuditReport`), dans les Contrats de Page exposés aux agents MCP, et dans le cliquet anti-triche (`routeloom diff --ci --ratchet`).

## Options écartées

- Embarquer des binaires GPL/LGPL ou des runtimes Python/Node dans le binaire Rust distribué.
- Réimplémenter un moteur SAST complet, un scanner de secrets ou un audit WCAG complet à la main au lieu de réutiliser `semgrep`, `gitleaks`, `osv-scanner` et `axe-core`.
- Commiter des rapports bruts d'outils externes dans `.routeloom/`.

## Conséquences

- RouteLoom reste léger, offline-first, Apache-2.0 et immédiatement utilisable sans aucun outil externe installé.
- Dès qu'un projet dispose déjà d'outils open source (en local ou en CI), RouteLoom transforme leurs rapports isolés en décisions, tâches priorisées et garde-fous reliés aux écrans, règles métier et permissions RLS.
