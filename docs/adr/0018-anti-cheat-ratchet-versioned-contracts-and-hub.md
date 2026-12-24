---
status: accepted
---

# Cliquet anti-triche, contrats versionnés, BYO-AI et hub optionnel

Pour passer d'un solo fondateur à des équipes multi-agents (10–15 développeurs, 100+ agents parallèles) sans sacrifier l'architecture local-first ni l'indépendance vis-à-vis des fournisseurs d'IA :

- **Contrats versionnés & cliquet CI** : chaque Contrat expose un `contract_hash` (`blake3`) vérifiable (`routeloom verify-contract --base-hash`) pour renvoyer le delta exact si une ADR ou RM évolue en cours de tâche. Un cliquet (`routeloom diff --ci --ratchet`) bloque toute PR qui affaiblit une RLS, retire un guard API, ajoute `.skip()` ou dégrade le score d'audit.
- **Découpage parallèle (`routeloom slice`) & Duel de Propositions** : décomposition topologique d'une Feature en vagues sans collision de fichiers/tables, et gouvernance par paliers (0 auto, 1 dédupliqué, 2 gate humaine).
- **BYO-AI (`AiProviderPort`) & `TaskTier`** : mode `--offline --no-ai` toujours complet. L'adaptateur HTTP OpenAI-compatible et le runner CLI sécurisé (`env_clear()`, sans shell) restent optionnels ; chaque Contrat porte un `TaskTier` (`Tier 1/2/3`) pour orienter le choix du modèle.
- **`routeloom-hub` optionnel (V1.5)** : service self-hosted/Docker éphémère (0 code source stocké, vérité officielle toujours 100 % Git) gérant `Semantic Leases` (`claim_scope` + TTL), détection de collisions inter-agents, Radar Live, ordre de merge des PR et provenance signée.
- **Ligne Rouge** : RouteLoom ne devient ni un IDE, ni un Figma pixel-par-pixel, ni un outil RH, ni un SaaS cloud obligatoire.

## Options écartées

- Imposer un serveur central hébergé pour utiliser RouteLoom en équipe.
- Conserver du code source ou des secrets utilisateurs dans un hub de coordination.

## Conséquences

- Sécurité et qualité suivent un cliquet monotone à mesure que le volume d'agents augmente.
- Les organisations gardent la souveraineté totale sur leur dépôt Git, leurs modèles d'IA et leurs données de télémétrie.
