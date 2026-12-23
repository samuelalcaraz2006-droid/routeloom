# Contribuer à RouteLoom

Merci de votre intérêt pour RouteLoom ! Ce dépôt est régi par la licence [Apache-2.0](./LICENSE) et l'engagement [OPEN_CORE_PLEDGE.md](./OPEN_CORE_PLEDGE.md).

## Workflow Git collaboratif (`ADR-0014`)

Nous travaillons comme une équipe en entreprise avec un environnement de pré-production :

1. **Branche courte** depuis `staging` :
   - `feat/<scope>-<description>` — nouvelle fonctionnalité
   - `fix/<scope>-<description>` — correctif
   - `docs/<scope>-<description>` — documentation, Glossaire, ADR
   - `chore/<scope>-<description>` — CI, outillage, maintenance
2. **Pull Request vers `staging`** *(pré-production)* : toute modification passe par une PR avec CI verte. Les commits directs sur `main` sont interdits.
3. **Promotion `staging → main`** *(production stable)* : via une PR de release dédiée, avec mise à jour de `CHANGELOG.md` et tag SemVer `vX.Y.Z`. Les pré-releases (`-alpha.N`, `-rc.N`) sont publiées depuis `staging` sur le canal `canary` (opt-in) afin d'éviter de bombarder les utilisateurs de mises à jour.

## Commits & DCO

- Format **Conventional Commits** (`feat:`, `fix:`, `docs:`, `chore:`, `security:`, `refactor:`, `test:`).
- Chaque commit doit être signé avec le **Developer Certificate of Origin (DCO)** :

```bash
git commit -s -m "feat(scanner): extract loading and error boundaries"
```

## Documentation & Décisions

- Si vous introduisez ou clarifiez un concept métier du domaine RouteLoom, mettez à jour [`GLOSSARY.md`](./GLOSSARY.md) *(zéro détail d'implémentation dans le glossaire)*.
- Pour tout choix structurant difficile à réverser, créez un ADR numéroté dans [`docs/adr/`](./docs/adr/) (`NNNN-slug.md` avec frontmatter `status: proposed | accepted | deprecated | superseded by ADR-NNNN`).

## Hygiène & Sécurité obligatoires

- **Zéro secret**, **zéro donnée client réelle** et **zéro chemin absolu machine** (`/home/...`, `/Users/...`) dans les fichiers, tests ou exemples.
- Respectez la séparation **extensions déclaratives** (Archétypes, Grilles d'empathie, *Loom Packs* TOML/JSON validés par schéma, zéro code exécutable) vs **connecteurs exécutables** (out-of-process via JSON-RPC stdio).
- Signalez toute vulnérabilité en privé conformément à [`SECURITY.md`](./SECURITY.md).
