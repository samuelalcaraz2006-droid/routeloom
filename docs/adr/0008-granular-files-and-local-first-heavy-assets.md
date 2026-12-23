---
status: accepted
---

# Stockage granulaire TOML canonique, géométrie séparée et assets légers en V1

L'état versionné dans `.routeloom/` est découpé en fichiers atomiques par objet, sérialisés en **TOML canonique** (clés triées via `BTreeMap`, fins de ligne LF, économe en tokens, lisible en Pull Request Git et validé par un JSON Schema généré). Les données de travail non sensibles (verrou `repo.lock`, `daemon.json`, cache AST, Propositions IA locales par défaut) vivent dans `.routeloom/local/` (gitignoré).

## Géométrie du canvas et séquençage des assets lourds (amendement issu du brainstorm)

- **Géométrie versionnée mais isolée** : les coordonnées `x/y` et états repliés/dépliés des cartes vivent dans un fichier dédié `.routeloom/canvas/layout.toml` (trié par ID), **exclu du `rev_hash`** afin que déplacer une carte ne déclenche jamais de faux statut « À réconcilier ».
- **Assets en V0.5 / V1.0** : priorité au **Contrat Design System** lean et aux assets légers (images, liens, snippets, miniatures WebP `< 200 Ko`).
- **Médias lourds reportés en V1.5 / V2** : le stockage externe/équipe pour fichiers lourds (`.blend`, `.glb`, vidéos brutes, Git LFS, S3/R2) est reporté après la V1.0 tout en gardant un modèle de pointeur léger (métadonnées, provenance, hash `blake3`).

## Options écartées

- Fichier monolithique unique `graph.json`.
- JSON pour tous les fichiers versionnés (plus verbeux en diff Git et moins lisible en revue humaine).
- Stocker les coordonnées visuelles dans chaque fiche Surface (bruit constant dans les diffs métier).
- Imposer un stockage cloud/CDN ou Git LFS dès la V1 (contraire à `ADR-0001`).

## Conséquences

- Réduction drastique des conflits de merge sur branches et worktrees parallèles, diffs PR lisibles et dépôt Git léger.
