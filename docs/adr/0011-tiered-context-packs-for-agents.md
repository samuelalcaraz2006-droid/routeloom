---
status: accepted
---

# Chargement progressif par Packs de contexte ciblés pour les agents

Pour éviter de saturer la fenêtre de contexte des agents IA et limiter la consommation de tokens sur des projets de grande taille, l'exposition du graphe (via MCP, CLI ou export) suit trois niveaux :

1. **Vue macro ultra-légère** (~1–2k tokens) : index des surfaces, rôles, objets métier et alertes « À réconcilier ».
2. **Pack de contexte ciblé** : assemblé autour d'une Surface, d'un Scénario ou d'un ticket (surface visée, voisinage direct, règles métier actives liées, extrait utile du Contrat Design System et décisions actives, en excluant systématiquement tout élément remplacé).
3. **Détail à la demande** : lecture unitaire si l'agent demande explicitement une autre fiche.

## Options écartées

- Export complet monolithique de toute la documentation du projet à chaque session d'agent.

## Conséquences

- Meilleure précision des agents, forte baisse de la consommation de tokens et élimination du bruit contradictoire.
- Impose des primitives de lecture granulaire côté moteur et serveur MCP.
