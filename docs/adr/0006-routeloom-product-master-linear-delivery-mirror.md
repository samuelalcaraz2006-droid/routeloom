---
status: accepted
---

# Primauté produit de RouteLoom et traçabilité multi-couches Linear

RouteLoom reste l'unique maître du produit (spécifications compilées, règles métier, parcours), tandis que n'importe quel élément (Surface, Règle métier, Scénario ou Spec) peut être rattaché à un ou plusieurs tickets Linear. Linear remonte uniquement l'avancement d'implémentation ; lorsqu'une décision change sur un élément déjà en ticket ou livré, RouteLoom propose un ticket d'évolution lié sans jamais casser l'historique Linear.

## Souplesse des couches de suivi (amendement issu du brainstorm)

- Liaison générique **`Élément ↔ 1..N tickets`** affichant les statuts natifs Linear par défaut.
- Mapping vers des couches de suivi (**Front / Back / Tests** ou couches personnalisées) **configurable** par labels ou sous-tickets afin de respecter les conventions propres à chaque organisation.

## Options écartées

- Synchronisation bidirectionnelle modifiant la vérité produit depuis Linear.
- Imposer un découpage rigide unique en trois couches non configurable.

## Conséquences

- Donne une visibilité exacte de ce qui est réellement implémenté dans le SaaS sans créer de double vérité produit ni forcer la réorganisation de Linear.
