---
status: accepted
---

# Décisions à source unique et invalidation en cascade

Chaque décision et chaque règle métier n'existent qu'à un seul endroit et sont référencées par les écrans, scénarios et spécifications au lieu d'être copiées-collées. Lorsqu'une décision est remplacée, l'ancienne est archivée hors du contexte actif des agents et tous les éléments dépendants passent automatiquement au statut **« À réconcilier »**.

## Mécanisme technique sans avalanche de conflits Git (amendement issu du brainstorm)

- Identifiants techniques **ULID opaques et immuables** (`dec_<ulid>`, `rm_<ulid>`, `surf_<ulid>`, etc.) utilisés pour les noms de fichiers et les arêtes du graphe, découplés du `code` humain lisible (`DEC-014`, `RM-018`) dont l'unicité est vérifiée et réparable en CI (`routeloom check --fix-codes`).
- Statut **« À réconcilier »** **100 % calculé en mémoire** à partir d'un `rev_hash` (`blake3`, 8 hex sur les champs sémantiques) : chaque élément dépendant enregistre uniquement `validated_refs = { "<ulid>": "<rev_hash>" }`.
- Modifier une Décision ne réécrit donc **qu'un seul fichier Git** tout en permettant au moteur `petgraph` de calculer instantanément la cascade et le simulateur *Blast Radius* en dry-run.

## Options écartées

- Documentation libre répartie dans plusieurs fichiers Markdown indépendants.
- Écriture en masse du statut « À réconcilier » dans des dizaines de fichiers à chaque changement de Décision (source majeure de conflits Git).

## Conséquences

- Élimine les consignes contradictoires qui font dérailler les agents IA tout en conservant des diffs Git minimaux.
- Impose une discipline de référencement par ID immuable et la séparation entre champs sémantiques (hachés) et présentation visuelle (ex. `canvas/layout.toml`).
