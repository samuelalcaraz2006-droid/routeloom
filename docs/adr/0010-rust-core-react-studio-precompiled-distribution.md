---
status: accepted
---

# Cœur Rust, Studio 2D React/TypeScript et distribution par binaire précompilé

L'ensemble du moteur système (CLI `routeloom`, scanner AST statique `oxc_parser`, moteur de graphe `petgraph`, serveur local `axum` sur `127.0.0.1`, serveur MCP `stdio`, connecteur Linear) est développé en Rust dans un workspace Cargo unique, qui génère automatiquement le JSON Schema et les types TypeScript. L'interface visuelle 2D (`apps/studio`) est développée en TypeScript/React (`@xyflow/react`) et embarquée dans le binaire release, distribué via binaire précompilé (`npx routeloom`, Homebrew, `cargo`) afin d'offrir une installation en une commande sans exiger Rust chez l'utilisateur final.

## Options écartées

- Tout développer en Node/TypeScript (parsing AST et algorithmes de graphe moins performants, runtime plus lourd).
- Empiler Rust et Go dans le moteur.
- Exiger une compilation locale `cargo` pour utiliser l'outil.

## Conséquences

- Binaire rapide, sûr en mémoire et source de vérité unique des types.
- Demande une CI multi-plateforme pour publier les binaires précompilés à chaque release.
