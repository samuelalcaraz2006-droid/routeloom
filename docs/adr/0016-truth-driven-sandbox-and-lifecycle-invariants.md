---
status: accepted
---

# Zones `sandbox`, boucle Truth-Driven, machines à états et invariants opérationnels

Pour éviter à la fois le blocage prématuré des prototypes (POC, refontes visuelles) et les régressions silencieuses en production, RouteLoom formalise trois mécanismes complémentaires :

- **Statut `sandbox` informatif pur** : les surfaces marquées `sandbox` (prototypes, kits de refonte) restent visibles sur le Canvas et dans les métriques mais ne génèrent aucun diagnostic bloquant en CI ni d'exigence E2E tant qu'elles ne sont pas promues en `existing`.
- **Boucle Truth-Driven & Digests de Vague** : chaque zone calcule sa complétude prouvée (`readiness_score`) ainsi qu'une double jauge **Incertitude Produit** (`product_uncertainty`) × **Blast Radius** (`blast_radius_score`). Les **Digests de Vague** regroupent l'état par zone et trient la revue par niveau de risque plutôt que par volume de fichiers.
- **Machines à états (`lifecycle`), linter SQL `Expand/Contract` et invariants automatiques** :
  - Chaque `DomainObject` peut déclarer un `lifecycle` optionnel (`initial_state`, `states`, `terminal_states`, `transitions`, rôles autorisés, règles `RM-XXX`, effets de bord), validé statiquement.
  - Les migrations SQL sont analysées en lecture seule pour signaler les opérations destructives (`DROP TABLE/COLUMN`, `RENAME`, `ADD COLUMN ... NOT NULL` sans `DEFAULT`, `ALTER COLUMN TYPE`) croisées avec les surfaces actives impactées.
  - Les Contrats de Page et de Feature injectent automatiquement les invariants opérationnels pertinents (idempotence, verrou optimiste, centimes/UTC) et les 4 profils de stress (*Vide*, *Nominal*, *Extrême*, *Volume 1 000+*).

## Options écartées

- Bloquer la CI sur les écrans prototypes (`kit-v2` ou POC), ce qui pousse les équipes à désactiver les gates.
- Exiger une rédaction manuelle systématique des invariants d'idempotence ou des profils de stress sur chaque écran.

## Conséquences

- Les prototypes avancent librement tandis que la promotion en production exige une parité et une sécurité prouvées.
- Les agents de code reçoivent des contrats directement armés contre les bugs de concurrence, d'idempotence et de migration destructive.
