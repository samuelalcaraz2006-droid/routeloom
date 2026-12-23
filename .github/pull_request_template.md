## Résumé

<!-- Décrivez brièvement l'intention et l'impact de ce changement. -->

## Type (Conventional Commit)

- [ ] `feat` (nouvelle fonctionnalité)
- [ ] `fix` (correctif)
- [ ] `docs` (documentation, Glossaire, ADR)
- [ ] `chore` / `refactor` / `test`
- [ ] `security` (durcissement ou correctif de sécurité)

## Branche cible (`ADR-0014`)

- [ ] PR de travail vers **`staging`** *(pré-production)*
- [ ] PR de release **`staging` → `main`** *(production stable, avec `CHANGELOG.md` mis à jour)*

## Checklist obligatoire

- [ ] Commits signés **DCO** (`git commit -s` — `Signed-off-by`)
- [ ] **Zéro secret**, zéro donnée réelle client et **zéro chemin absolu machine** (`/home/...`, `/Users/...`)
- [ ] Si un nouveau concept métier est introduit : [`GLOSSARY.md`](../GLOSSARY.md) mis à jour *(zéro détail technique)*
- [ ] Si un choix structurant est pris ou modifié : ADR ajouté ou mis à jour dans [`docs/adr/`](../docs/adr/)
- [ ] CI verte (hygiène, scan de secrets, et suites Rust/Studio dès leur activation)
