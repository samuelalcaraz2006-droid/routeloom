---
status: accepted
---

# Stockage local-first dans le dépôt Git du projet cible

L'état officiel RouteLoom (décisions, règles métier, objets métier, surfaces, scénarios, design system et géométrie du canvas) est stocké localement dans le dépôt Git du projet analysé sous `.routeloom/`, sans dépendance cloud obligatoire, avec un sélecteur multi-projets côté interface.

## Précision sur les Propositions IA (amendement issu du brainstorm)

- Les **Propositions** générées par les agents IA vivent par défaut dans `.routeloom/local/proposals/` (gitignoré) afin de garder un `git status` parfaitement propre pendant les sessions MCP live.
- Une commande explicite `routeloom proposal stage` permet de promouvoir un lot de Propositions vers une Pull Request d'équipe ou d'audit lorsque le partage Git est souhaité.

## Options écartées

- Base de données centrale propre à RouteLoom.
- Service cloud hébergé obligatoire.
- Pollution systématique de `git status` par les brouillons d'agents en session live.

## Conséquences

- Lisibilité native par tous les agents de code sur chaque branche et pull request, sans verrouillage fournisseur.
- La collaboration temps réel multi-utilisateurs est reportée hors V1.
