# Open Core Pledge — Engagement Apache-2.0

RouteLoom est conçu pour durer comme standard ouvert. Cet engagement documente notre frontière claire entre le cœur open source et d'éventuels services commerciaux futurs.

## Ce qui restera à jamais Apache-2.0

1. **Le cœur local-first complet** : format `.routeloom/` (TOML canonique, schémas, migrations), identifiants ULID et calcul `rev_hash`.
2. **Le moteur et la CLI** : scanner statique, moteur de graphe `petgraph`, simulateur *Blast Radius*, **Packs de contexte**, serveur local `axum`, **Studio 2D**, serveur MCP et mode **air-gapped / `--no-ai`**.
3. **Les contrôles CI & sécurité** : `routeloom check`, exports SARIF, `routeloom diff`, `pr-guard` et les adaptateurs ouverts (`ScannerPort`, `TrackerPort` Markdown/Linear, `AssetIngestPort`, `AiProviderPort`).
4. **Aucune limitation artificielle** : zéro re-licensing vers BSL/SSPL, zéro télémétrie cachée, zéro bannière d'upsell dans la CLI ou les sorties CI.

## Frontière commerciale légitime (services séparés)

Si une offre commerciale est construite autour de RouteLoom dans le futur, elle reposera exclusivement sur des **services managés et fonctionnalités d'infrastructure séparées** (par exemple : collaboration temps réel hébergée, hébergement managé d'assets lourds et de Walkthroughs partageables avec SSO/SCIM pour les parties prenantes non techniques, tableaux de bord portfolio multi-dépôts, support et SLA entreprise).

Les utilisateurs du cœur Apache-2.0 conserveront à tout moment la propriété totale et la réversibilité de leurs fichiers `.routeloom/`.
