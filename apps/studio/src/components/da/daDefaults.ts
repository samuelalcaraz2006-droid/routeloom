import type {
  ApprovedRegistryEntry,
  ArtDirectionBrief,
  DesignContract,
  ExpressivenessLevel,
  MotionProfile,
} from "../../generated";

export type DaDoor = "guided" | "refs" | "free";
export type DaLayerVariant = "A" | "B" | "C";

export interface DirectionPreset {
  id: string;
  label: string;
  tagline: string;
  tension: string;
  calm_to_spectacular: number;
  warm_to_surgical: number;
  editorial_to_app: number;
  layer_layout: DaLayerVariant;
  layer_palette: DaLayerVariant;
  layer_motion: DaLayerVariant;
}

export const DIRECTION_PRESETS: readonly DirectionPreset[] = [
  {
    id: "atelier_editorial",
    label: "Atelier Éditorial",
    tagline: "Chaleureux, respirant, hiérarchie typographique assumée.",
    tension: "Récit posé sans surcharge ni bruit visuel.",
    calm_to_spectacular: 28,
    warm_to_surgical: 22,
    editorial_to_app: 20,
    layer_layout: "A",
    layer_palette: "A",
    layer_motion: "A",
  },
  {
    id: "console_chirurgicale",
    label: "Console Chirurgicale",
    tagline: "Dense, lisible, raccourcis francs, zéro distraction.",
    tension: "Vitesse opérationnelle avant tout effet décoratif.",
    calm_to_spectacular: 18,
    warm_to_surgical: 88,
    editorial_to_app: 90,
    layer_layout: "B",
    layer_palette: "B",
    layer_motion: "A",
  },
  {
    id: "terrain_tactile",
    label: "Terrain Tactile",
    tagline: "Cibles franches, contrastes AAA, retours physiques rassurants.",
    tension: "Clarté terrain même pressé, mobile ou forte lumière.",
    calm_to_spectacular: 46,
    warm_to_surgical: 42,
    editorial_to_app: 72,
    layer_layout: "C",
    layer_palette: "C",
    layer_motion: "B",
  },
  {
    id: "vitrine_cinetique",
    label: "Vitrine Cinétique",
    tagline: "Expressif, rythme chorégraphié, profondeur maîtrisée.",
    tension: "Effet mémorable réservé aux zones à fort enjeu.",
    calm_to_spectacular: 84,
    warm_to_surgical: 54,
    editorial_to_app: 34,
    layer_layout: "A",
    layer_palette: "B",
    layer_motion: "C",
  },
];

export const DEFAULT_ART_DIRECTION: ArtDirectionBrief = {
  door: "guided",
  selected_direction: "terrain_tactile",
  rejected_directions: [],
  calm_to_spectacular: 46,
  warm_to_surgical: 42,
  editorial_to_app: 72,
  reference_urls: [],
  layer_layout: "C",
  layer_palette: "C",
  layer_motion: "B",
};

export const DEFAULT_MOTION_PROFILE: MotionProfile = {
  style: "tactile",
  duration_ms_min: 120,
  duration_ms_max: 260,
  prefers_reduced_motion_fallback: true,
  allow_3d_depth: false,
};

export const EXPRESSIVENESS_OPTIONS: readonly {
  value: ExpressivenessLevel;
  label: string;
  hint: string;
}[] = [
  { value: "expressive", label: "Expressive", hint: "Vitrine, hero, onboarding" },
  { value: "tactile_fast", label: "TactileFast", hint: "Produit quotidien, flux rapides" },
  { value: "surgical", label: "Surgical", hint: "Admin, tables denses, réglages" },
];

export const DEFAULT_REGISTRIES: readonly ApprovedRegistryEntry[] = [
  {
    name: "shadcn/ui",
    url: "https://ui.shadcn.com",
    category: "primitives",
    install_cmd: "npx shadcn@latest add button dialog table",
    js_weight_note: "0 KB runtime propre (copy-paste Radix/Base UI, ~5-15 KB par primitive importée)",
    when_to_use: "Socle universel pour tous les formulaires, tableaux, dialogues, menus et contrôles métier accessibles.",
    when_to_avoid: "Pour des effets hero narratifs ou des animations 3D spécialisées.",
  },
  {
    name: "Magic UI",
    url: "https://magicui.design",
    category: "marketing_ui",
    install_cmd: "npx shadcn@latest add https://magicui.design/r/bento-grid.json",
    js_weight_note: "Léger à moyen (~4-18 KB gzip selon le bloc; dépend souvent de Motion)",
    when_to_use: "Pages marketing, hero expressifs, preuves sociales, bento grids et compteurs animés.",
    when_to_avoid: "Sur les écrans opérationnels `surgical` ou sous pression temporelle terrain.",
  },
  {
    name: "Aceternity UI",
    url: "https://ui.aceternity.com",
    category: "showcase_ui",
    install_cmd: "npx shadcn@latest add https://ui.aceternity.com/registry/spotlight.json",
    js_weight_note: "Moyen à lourd (~10-40 KB gzip; shaders/SVG/Motion selon composant)",
    when_to_use: "Démonstrations produit à fort impact visuel, pages de lancement et vitrines `expressive`.",
    when_to_avoid: "Dans les listes denses, back-offices, formulaires critiques ou mobiles bas de gamme.",
  },
  {
    name: "Motion Primitives",
    url: "https://motion-primitives.com",
    category: "micro_motion",
    install_cmd: "npx motion-primitives@latest add morphing-dialog",
    js_weight_note: "Léger (~2-8 KB par primitive au-dessus de Motion)",
    when_to_use: "Micro-interactions sobres (transitions de texte, accordéons, dialogues fluides, onglets `tactile_fast`).",
    when_to_avoid: "Lorsque `prefers-reduced-motion` est ignoré ou sur des KPI temps réel à rafraîchissement continu.",
  },
  {
    name: "Cult UI",
    url: "https://www.cult-ui.com",
    category: "editorial_ui",
    install_cmd: "npx shadcn@latest add https://www.cult-ui.com/r/family-drawer.json",
    js_weight_note: "Léger à moyen (~4-15 KB gzip; repose sur Tailwind et Motion)",
    when_to_use: "Composants tactiles éditoriaux (tiroirs fluides, cartes empilées, sélecteurs soignés).",
    when_to_avoid: "Pour des grilles de données massives (1 000+ lignes) ou des formulaires réglementaires stricts.",
  },
  {
    name: "Motion (Framer Motion)",
    url: "https://motion.dev",
    category: "motion_engine",
    install_cmd: "npm install motion",
    js_weight_note: "Moyen (~32 KB gzip; ~6 KB avec LazyMotion + domAnimation)",
    when_to_use: "Orchestration d'états React, transitions de layout, gestes et respect natif de `MotionConfig reducedMotion=\"user\"`.",
    when_to_avoid: "En remplacement de simples transitions CSS `opacity`/`transform` sur des hover basiques.",
  },
  {
    name: "GSAP",
    url: "https://gsap.com",
    category: "motion_engine",
    install_cmd: "npm install gsap",
    js_weight_note: "Moyen (~23 KB gzip core, +14 KB ScrollTrigger)",
    when_to_use: "Timelines complexes, storytelling scrollytelling et chorégraphies SVG précises en zone `expressive`.",
    when_to_avoid: "Pour de simples transitions d'état React ou des écrans métier `surgical`.",
  },
  {
    name: "Lenis",
    url: "https://lenis.darkroom.engineering",
    category: "scroll",
    install_cmd: "npm install lenis",
    js_weight_note: "Très léger (~4 KB gzip)",
    when_to_use: "Défilement inertiel maîtrisé sur landing pages éditoriales ou vitrines narratives.",
    when_to_avoid: "Dans les tableaux de bord, listes virtualisées, modales internes ou apps terrain sur mobile.",
  },
  {
    name: "React Three Fiber",
    url: "https://r3f.docs.pmnd.rs",
    category: "3d",
    install_cmd: "npm install three @react-three/fiber @react-three/drei",
    js_weight_note: "Lourd (~160-220 KB gzip avec Three.js; lazy-load obligatoire)",
    when_to_use: "Scènes 3D interactives à valeur métier (jumeau numérique, configurateur, visualisation spatiale) si `allow_3d_depth = true`.",
    when_to_avoid: "Comme décoration pure sur un SaaS quotidien ou sur réseau 3G/batterie contrainte.",
  },
  {
    name: "Spline",
    url: "https://spline.design",
    category: "3d",
    install_cmd: "npm install @splinetool/react-spline",
    js_weight_note: "Lourd (~180+ KB gzip runtime + scène .splinecode; lazy-load & fallback image obligatoires)",
    when_to_use: "Objets 3D hero conçus par un designer avec fallback statique pour `prefers-reduced-motion` et mobile.",
    when_to_avoid: "Si la page doit rester instantanée (`LCP < 1.5s`), hors-ligne ou sans GPU dédié.",
  },
];

export async function fetchRegistriesWithFallback(): Promise<{
  entries: ApprovedRegistryEntry[];
  offline: boolean;
}> {
  if (typeof fetch !== "function") {
    return { entries: [...DEFAULT_REGISTRIES], offline: true };
  }
  try {
    const res = await fetch("/api/design/registries");
    if (!res.ok) {
      return { entries: [...DEFAULT_REGISTRIES], offline: true };
    }
    const data: unknown = await res.json();
    if (!Array.isArray(data) || data.length === 0) {
      return { entries: [...DEFAULT_REGISTRIES], offline: true };
    }
    return { entries: data as ApprovedRegistryEntry[], offline: false };
  } catch {
    return { entries: [...DEFAULT_REGISTRIES], offline: true };
  }
}

export function ensureDesignContract(design: DesignContract | null): DesignContract {
  if (design) {
    return design;
  }
  return {
    theme_summary: "",
    source_files: [],
    canonical_glossary: [],
    anti_patterns: [],
    updated_at: new Date().toISOString(),
    rev_hash: "00000000",
    tokens: [],
    components: [],
    approved_registries: [],
    expressiveness_by_zone: {},
    motion_profile: { ...DEFAULT_MOTION_PROFILE },
    art_direction: { ...DEFAULT_ART_DIRECTION },
  };
}

const PATTERN_RULES: readonly { keywords: string[]; label: string }[] = [
  { keywords: ["linear", "vercel", "raycast", "stripe", "github"], label: "Console dense & contrastes nets" },
  { keywords: ["notion", "craft", "are.na", "read.cv", "substack", "editorial"], label: "Grille éditoriale aérée" },
  { keywords: ["apple", "framer", "awwwards", "lusion", "scroll"], label: "Rythme cinétique au scroll" },
  { keywords: ["docs", "mintlify", "docusaurus", "mdn"], label: "Navigation latérale de référence" },
  { keywords: ["mobile", "app", "terrain", "touch", "field"], label: "Cibles tactiles généreuses" },
  { keywords: ["dark", "sombre", "noir", "oled"], label: "Surfaces sombres calibrées" },
  { keywords: ["light", "clair", "papier", "warm", "sable"], label: "Base claire chaleureuse" },
  { keywords: ["bento", "card", "carte", "grille", "grid"], label: "Composition modulaire en cartes" },
];

export function extractRefPatterns(refs: readonly string[]): string[] {
  if (refs.length === 0) {
    return [];
  }
  const blob = refs.join(" ").toLowerCase();
  const hits = new Set<string>();
  for (const rule of PATTERN_RULES) {
    if (rule.keywords.some((kw) => blob.includes(kw))) {
      hits.add(rule.label);
    }
  }
  if (hits.size === 0) {
    hits.add("Structure de référence à affiner via les 3 axes");
  }
  if (refs.length >= 2) {
    hits.add(`Synthèse croisée de ${refs.length} références`);
  }
  return Array.from(hits);
}
