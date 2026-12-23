---
status: accepted
---

# Cœur agnostique par ports et adaptateurs (scanners, trackers, assets, IA)

Le cœur de RouteLoom (`routeloom-core`) ne dépend d'aucun framework frontend, tracker de tâches ou outil externe spécifique. Toutes les intégrations externes passent par des interfaces explicites (ports) :

- **`ScannerPort`** : Next.js App Router en V1, extensible vers Vite, Remix, Astro, SvelteKit, etc.
- **`TrackerPort`** : backlog local Markdown zéro-config + Linear en V1, extensible vers GitHub Issues, Jira, etc.
- **`AssetIngestPort`** : ingestion universelle MCP/CLI (voir `ADR-0005`).
- **`AiProviderPort`** : compagnon MCP, CLI officiels locaux et clés API BYOK (voir `ADR-0003`).

## Options écartées

- Coupler directement le modèle de données central à Next.js ou à Linear.

## Conséquences

- Permet de brancher librement n'importe quel outil ou flux de travail sur RouteLoom sans réécrire le modèle métier et facilite les contributions open source.
- Impose une discipline légère d'abstraction aux frontières du cœur dès le premier jour.
