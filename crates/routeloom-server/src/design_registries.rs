//! Curated living catalog of approved UI, motion, and 3D registries for RouteLoom projects.

use routeloom_model::ApprovedRegistryEntry;

/// Returns the default curated catalog of UI, motion, scroll, and 3D registries with install
/// commands, bundle-weight notes, and explicit usage guardrails.
#[must_use]
pub fn default_registries() -> Vec<ApprovedRegistryEntry> {
    vec![
        ApprovedRegistryEntry {
            name: "shadcn/ui".to_owned(),
            url: "https://ui.shadcn.com".to_owned(),
            category: "primitives".to_owned(),
            install_cmd: "npx shadcn@latest add button dialog table".to_owned(),
            js_weight_note: "0 KB runtime propre (copy-paste Radix/Base UI, ~5-15 KB par primitive importée)".to_owned(),
            when_to_use: "Socle universel pour tous les formulaires, tableaux, dialogues, menus et contrôles métier accessibles.".to_owned(),
            when_to_avoid: "Pour des effets hero narratifs ou des animations 3D spécialisées.".to_owned(),
        },
        ApprovedRegistryEntry {
            name: "Magic UI".to_owned(),
            url: "https://magicui.design".to_owned(),
            category: "marketing_ui".to_owned(),
            install_cmd: "npx shadcn@latest add https://magicui.design/r/bento-grid.json".to_owned(),
            js_weight_note: "Léger à moyen (~4-18 KB gzip selon le bloc; dépend souvent de Motion)".to_owned(),
            when_to_use: "Pages marketing, hero expressifs, preuves sociales, bento grids et compteurs animés.".to_owned(),
            when_to_avoid: "Sur les écrans opérationnels `surgical` ou sous pression temporelle terrain.".to_owned(),
        },
        ApprovedRegistryEntry {
            name: "Aceternity UI".to_owned(),
            url: "https://ui.aceternity.com".to_owned(),
            category: "showcase_ui".to_owned(),
            install_cmd: "npx shadcn@latest add https://ui.aceternity.com/registry/spotlight.json".to_owned(),
            js_weight_note: "Moyen à lourd (~10-40 KB gzip; shaders/SVG/Motion selon composant)".to_owned(),
            when_to_use: "Démonstrations produit à fort impact visuel, pages de lancement et vitrines `expressive`.".to_owned(),
            when_to_avoid: "Dans les listes denses, back-offices, formulaires critiques ou mobiles bas de gamme.".to_owned(),
        },
        ApprovedRegistryEntry {
            name: "Motion Primitives".to_owned(),
            url: "https://motion-primitives.com".to_owned(),
            category: "micro_motion".to_owned(),
            install_cmd: "npx motion-primitives@latest add morphing-dialog".to_owned(),
            js_weight_note: "Léger (~2-8 KB par primitive au-dessus de Motion)".to_owned(),
            when_to_use: "Micro-interactions sobres (transitions de texte, accordéons, dialogues fluides, onglets `tactile_fast`).".to_owned(),
            when_to_avoid: "Lorsque `prefers-reduced-motion` est ignoré ou sur des KPI temps réel à rafraîchissement continu.".to_owned(),
        },
        ApprovedRegistryEntry {
            name: "Cult UI".to_owned(),
            url: "https://www.cult-ui.com".to_owned(),
            category: "editorial_ui".to_owned(),
            install_cmd: "npx shadcn@latest add https://www.cult-ui.com/r/family-drawer.json".to_owned(),
            js_weight_note: "Léger à moyen (~4-15 KB gzip; repose sur Tailwind et Motion)".to_owned(),
            when_to_use: "Composants tactiles éditoriaux (tiroirs fluides, cartes empilées, sélecteurs soignés).".to_owned(),
            when_to_avoid: "Pour des grilles de données massives (1 000+ lignes) ou des formulaires réglementaires stricts.".to_owned(),
        },
        ApprovedRegistryEntry {
            name: "Motion (Framer Motion)".to_owned(),
            url: "https://motion.dev".to_owned(),
            category: "motion_engine".to_owned(),
            install_cmd: "npm install motion".to_owned(),
            js_weight_note: "Moyen (~32 KB gzip; ~6 KB avec LazyMotion + domAnimation)".to_owned(),
            when_to_use: "Orchestration d'états React, transitions de layout, gestes et respect natif de `MotionConfig reducedMotion=\"user\"`.".to_owned(),
            when_to_avoid: "En remplacement de simples transitions CSS `opacity`/`transform` sur des hover basiques.".to_owned(),
        },
        ApprovedRegistryEntry {
            name: "GSAP".to_owned(),
            url: "https://gsap.com".to_owned(),
            category: "motion_engine".to_owned(),
            install_cmd: "npm install gsap".to_owned(),
            js_weight_note: "Moyen (~23 KB gzip core, +14 KB ScrollTrigger)".to_owned(),
            when_to_use: "Timelines complexes, storytelling scrollytelling et chorégraphies SVG précises en zone `expressive`.".to_owned(),
            when_to_avoid: "Pour de simples transitions d'état React ou des écrans métier `surgical`.".to_owned(),
        },
        ApprovedRegistryEntry {
            name: "Lenis".to_owned(),
            url: "https://lenis.darkroom.engineering".to_owned(),
            category: "scroll".to_owned(),
            install_cmd: "npm install lenis".to_owned(),
            js_weight_note: "Très léger (~4 KB gzip)".to_owned(),
            when_to_use: "Défilement inertiel maîtrisé sur landing pages éditoriales ou vitrines narratives.".to_owned(),
            when_to_avoid: "Dans les tableaux de bord, listes virtualisées, modales internes ou apps terrain sur mobile.".to_owned(),
        },
        ApprovedRegistryEntry {
            name: "React Three Fiber".to_owned(),
            url: "https://r3f.docs.pmnd.rs".to_owned(),
            category: "3d".to_owned(),
            install_cmd: "npm install three @react-three/fiber @react-three/drei".to_owned(),
            js_weight_note: "Lourd (~160-220 KB gzip avec Three.js; lazy-load obligatoire)".to_owned(),
            when_to_use: "Scènes 3D interactives à valeur métier (jumeau numérique, configurateur, visualisation spatiale) si `allow_3d_depth = true`.".to_owned(),
            when_to_avoid: "Comme décoration pure sur un SaaS quotidien ou sur réseau 3G/batterie contrainte.".to_owned(),
        },
        ApprovedRegistryEntry {
            name: "Spline".to_owned(),
            url: "https://spline.design".to_owned(),
            category: "3d".to_owned(),
            install_cmd: "npm install @splinetool/react-spline".to_owned(),
            js_weight_note: "Lourd (~180+ KB gzip runtime + scène .splinecode; lazy-load & fallback image obligatoires)".to_owned(),
            when_to_use: "Objets 3D hero conçus par un designer avec fallback statique pour `prefers-reduced-motion` et mobile.".to_owned(),
            when_to_avoid: "Si la page doit rester instantanée (`LCP < 1.5s`), hors-ligne ou sans GPU dédié.".to_owned(),
        },
    ]
}
