---
status: accepted
---

# RouteLoom comme hub ouvert MCP/CLI d'ingestion d'Assets

Plutôt que de développer et maintenir des plugins spécifiques pour chaque outil de création externe (Blender, Figma, outils de motion, etc.), RouteLoom expose un contrat universel MCP et CLI permettant à l'agent de l'utilisateur d'ingérer des Assets typés (avec leur provenance et leur référence source) et de rafraîchir le canvas en direct.

## Options écartées

- Intégrations propriétaires dédiées maintenues pour chaque outil de design externe.

## Conséquences

- Interopérabilité maximale dès la V1 et charge de maintenance réduite.
- Nécessite un contrat clair pour gérer le poids des fichiers sources lourds (ex. `.blend`, vidéos) vis-à-vis du dépôt Git cible.
