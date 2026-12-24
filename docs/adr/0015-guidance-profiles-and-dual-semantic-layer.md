---
status: accepted
---

# Profils d'accompagnement hors-Git et double couche sémantique

RouteLoom doit rester aussi fluide pour un fondateur ou produit non-expert que pour un ingénieur senior ayant 20 ans d'expérience, sans polluer le dépôt Git partagé avec une préférence personnelle.

- **Profils hors-Git (`GuidanceProfile`)** : préférence locale **`guided` / `standard` / `expert`** stockée hors du dépôt cible sous `$XDG_DATA_HOME/routeloom/` (`preferences.json`), modifiable à chaud depuis la `TopBar`.
- **Double couche sémantique** : les fichiers TOML canoniques, la CLI et le serveur MCP conservent toujours les identifiants techniques exacts. En mode `guided`, l'interface affiche des libellés en français courant et des blocs **« Comprendre en 15s »** (*risque concret, exemple, action*). Le mode `expert` masque toute pédagogie superflue.
- **Garde-fou socratique ciblé** : en mode `guided`, une question concrète précède toute action destructive ou l'ignorance d'un risque de sécurité ; en mode `expert`, zéro friction.
- **Archétypes Jour-0 opt-in** : quatre modèles de départ (*SaaS B2B multi-tenant*, *E-commerce*, *Outil interne*, *Marketplace*) permettent de créer une base structurée en un clic sans jamais bloquer l'escape hatch CLI/TOML direct.

## Options écartées

- Stocker le niveau d'expérience dans `.routeloom/manifest.toml` (génère du bruit Git en équipe).
- Créer deux interfaces distinctes « débutant » et « expert » (dette de maintenance et divergence fonctionnelle).

## Conséquences

- Une seule vérité technique Git, adaptée à chaque lecteur localement.
- Courbe d'adoption immédiate au Jour 1 sans ralentir les équipes expérimentées.
