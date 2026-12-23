---
status: accepted
---

# Modélisation conceptuelle Backend et RLS en V1 avant synchronisation de schéma

En V1, RouteLoom modélise la dimension Backend au niveau conceptuel structuré : Objets métier (champs clés et relations), matrice de permissions / RLS par rôle (`lecture`, `création`, `modification`, `suppression`) et actions/endpoints principaux reliés aux surfaces. La lecture en lecture seule d'un schéma de base de données existant (Prisma, Drizzle, migrations SQL Supabase) pour détecter la dérive Back est reportée en V1.5/V2.

## Options écartées

- Ignorer la dimension Backend et ne modéliser que les écrans.
- Générer ou piloter directement les migrations de base de données depuis RouteLoom dès la V1.

## Conséquences

- Assure la cohérence Front/Back et la sécurité fonctionnelle dès la conception sans coupler la V1 à un ORM spécifique.
