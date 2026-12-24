---
status: accepted
---

# Atelier DA vivant, budget d'expressivité et contraintes terrain

Les outils de génération UI actuels figent la direction artistique dans des maquettes statiques génériques et ignorent la réalité matérielle de l'utilisateur final. RouteLoom oriente la conception visuelle vers un atelier maïeutique vivant et mesurable :

- **3 portes vers le même atelier** : *« Aiguille-moi »* (questionnement court → directions polarisées → rejet actif et curseurs humains), *« J'ai des refs »* (déconstruction en patterns structurels), et *« Studio libre »* (tokens, librairies et motion).
- **Variantes interactives sandboxées & index vivant** : les variantes sont remixables par couches (*layout*, *palette*, *motion*) dans un bac à sable léger, appuyées sur un index externe de librairies modernes hors poids du LLM (coût JS/LCP, commande d'installation, quand l'utiliser ou l'éviter).
- **Budget d'Expressivité par Zone** : chaque zone adopte un profil (`Expressif`, `Tactile & Rapide`, `Chirurgical`) respectant 60 fps et `prefers-reduced-motion`, consigné dans `.routeloom/design/` (`approved_registries`, `motion_profile`, `expressiveness_by_zone`, `canonical_glossary`, `anti_patterns`).
- **Contraintes terrain & sonde DOM opt-in** : les `Persona` porteront des `FieldConstraints` (`device`, `environment`, `network`, `time_pressure`) injectées dans les Contrats, complétées par une sonde DOM opt-in (Playwright/CDP) et des `SurfaceSignals` (support/analytics).

## Options écartées

- Intégrer un éditeur vectoriel pixel-par-pixel concurrent de Figma (hors périmètre, cf. `ADR-0004`).
- Figer une liste de librairies UI dans le prompt statique du binaire (obsolescence rapide).

## Conséquences

- Les Contrats livrés aux agents portent une intention esthétique et ergonomique précise, mesurable et adaptée au contexte terrain réel.
