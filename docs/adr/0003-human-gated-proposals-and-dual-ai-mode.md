---
status: accepted
---

# Propositions IA en quarantaine et trois modes officiels d'intégration IA

Les agents IA disposent d'une autonomie complète en lecture et en proposition, mais toute modification de la vérité officielle du projet ou tout export externe exige une validation humaine explicite. L'intégration IA fonctionne selon trois modes officiels, sans aucun contournement d'authentification :

1. **Compagnon live (MCP)** : RouteLoom reste ouvert dans le navigateur (ou en double écran) et se met à jour en direct pendant que l'utilisateur échange avec son agent habituel connecté en MCP.
2. **CLI officiels locaux** : RouteLoom invoque localement les CLI déjà installés et authentifiés par l'utilisateur (`claude`, `codex`, `agy` / Antigravity, etc.) via un runner CLI générique sans shell (`env_clear()` + allowlist d'environnement stricte).
3. **Clé API directe (BYOK)** : connexion directe optionnelle via un connecteur HTTP OpenAI-compatible couvrant OpenRouter, Ollama, vLLM ou toute passerelle compatible.

## Séquençage pragmatique (amendement issu du brainstorm)

- **V0.1** : Compagnon live MCP + bouton « Copier le Pack de contexte » + **Grill déterministe** (5 cartes locales, utilisable 100 % sans LLM).
- **V1.0** : Ajout de `AiProviderPort` structuré (1 connecteur OpenAI-compatible + 1 runner CLI générique) produisant uniquement des sorties structurées (JSON Schema) vers la quarantaine — **jamais de chatbot libre ni de terminal maison**.

## Options écartées

- Écriture directe par les agents dans le graphe officiel.
- Contournement ou réutilisation non officielle de sessions OAuth tierces.
- Embarquer un chatbot libre et 5 SDK LLM propriétaires dès la V0.1.

## Conséquences

- Garantit la confiance et la sécurité face aux erreurs ou injections de prompt.
- Évite la duplication avec les IDE agentiques tout en offrant une utilisation 100 % autonome dès la V1.0.
