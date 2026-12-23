---
status: accepted
---

# Previews authentifiées hors dépôt, reverse-proxy isolé et réalisme RSC

Pour prévisualiser des surfaces authentifiées sans faire transiter d'identifiants par les agents IA ni risquer un commit accidentel (`git add -f`), RouteLoom stocke les **Profils de preview** et leurs sessions chiffrées **physiquement hors du dépôt Git cible**, sous `$XDG_DATA_HOME/routeloom/repos/<repo_id>/` (secrets chiffrés via l'OS `keyring`, fallback `0600` sur headless/WSL). Le processus `routeloom mcp` n'a **aucun accès** à ce répertoire.

## Architecture du reverse-proxy et réalisme Next.js RSC (amendement issu du brainstorm)

- **Reverse-proxy `axum` hybride** : chaque Profil de preview est servi sur son origine loopback isolée (`http://<profile_id>.localhost:<proxy_port>`), avec Cookie Jar serveur chiffré côté Rust pour les cookies `HttpOnly`, strip de `Domain=` et `X-Frame-Options`, réécriture `Host`/`Origin` (Server Actions), `Location:` (3xx) et `x-nextjs-redirect`, et garde-fou dur interdisant tout ciblage hors origines loopback allowlistées.
- **Alimentation universelle** : login assisté dans une popup proxyée (compatible NextAuth, BetterAuth, Supabase, Magic Link ; note : les IdP OAuth à `redirect_uri` strict nécessitent d'autoriser `*.localhost` en dev ou un endpoint de session dev).
- **États transitoires réalistes** : le proxy simule `Chargement` et `Erreur` zéro-code ; l'état **`Vide` sur les React Server Components (RSC)** passe par un **Profil de preview de jeu de données dédié** (ou un adaptateur dev opt-in).
- **Audits DOM live** : zéro injection de script dans les iframes proxifiées (protection de l'hydratation React 19 / CSP). Contraste WCAG/APCA vérifié statiquement sur `contract.toml` en V1.0 ; audits DOM (overflow mobile / Axe) reportés en opt-in Chrome CDP ou CI Playwright en **V1.5**.

## Options écartées

- Stocker les profils/sessions dans `.routeloom/local/` (risque d'accès accidentel ou de `git add -f`).
- Passage d'identifiants de connexion via les prompts ou le serveur MCP des agents.
- Injection de scripts d'audit ou mock magique de données RSC sans instrumentation.

## Conséquences

- Zéro fuite d'identifiants vers Git ou les LLM, isolation multi-rôles fiable en local.
- Limites connues sur OAuth strict et états `Vide` RSC documentées explicitement.
