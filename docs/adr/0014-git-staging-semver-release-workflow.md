---
status: accepted
---

# Workflow collaboratif feat → staging → main, SemVer et canaux de diffusion

Le développement de RouteLoom adopte dès le premier commit une gouvernance collaborative d'entreprise :

- **Flux de branches** :
  - `main` : branche de production **stable** (protégée, uniquement alimentée par des PR de release depuis `staging`).
  - `staging` : branche de **pré-production** (intégration continue des branches courtes `feat/*`, `fix/*`, `docs/*`, `chore/*` via Pull Request).
  - Aucun commit direct sur `main` ni fusion non vérifiée en CI.
- **Historique & conformité** : **Conventional Commits** (`feat:`, `fix:`, `docs:`, `chore:`, `security:`) et signature **DCO (`Signed-off-by`)** sur chaque commit.
- **Versionnement & canaux de diffusion** : **SemVer 2.0.0** (`MAJOR.MINOR.PATCH`) avec deux canaux strictement séparés afin que les utilisateurs ne subissent jamais des mises à jour incessantes :
  - **Canal `canary` / pré-release (opt-in)** : tags `-alpha.N` / `-rc.N` publiés depuis `staging` pour les tests terrain.
  - **Canal `stable` (défaut public)** : tags `vX.Y.Z` promus depuis `main` à cadence calme et groupée, accompagnés d'un `CHANGELOG.md` lisible.

## Options écartées

- Commits directs sur `main` sans environnement de pré-production.
- Publication automatique sur le canal stable à chaque merge (fatigue de mise à jour pour les utilisateurs).

## Conséquences

- Qualité vérifiée en pré-production avant toute release publique et traçabilité complète de chaque version.
- Discipline légère de promotion `staging → main` pour toute évolution publique.
