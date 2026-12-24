//! Curated living catalog of approved UI, motion, and 3D registries for RouteLoom projects,
//! enriched with read-only `package.json` installation detection and optional live `shadcn`
//! registry search with 24-hour off-repo caching.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Query, State};
use axum::Json;
use chrono::{DateTime, Utc};
use routeloom_model::ApprovedRegistryEntry;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ai_providers::{build_http_client, read_bounded_body};
use crate::state::AppState;

/// Default live `shadcn/ui` component registry index endpoint.
pub const DEFAULT_SHADCN_REGISTRY_INDEX_URL: &str = "https://ui.shadcn.com/r/index.json";

/// Off-repo cache filename inside `preview_profiles.repo_dir()`.
pub const REGISTRY_CACHE_FILENAME: &str = "registry-cache.json";

/// Cache TTL for live registry index (`24 h`).
pub const REGISTRY_CACHE_TTL_SECS: i64 = 24 * 60 * 60;

/// HTTP timeout for live registry index fetches (`10 s`).
const LIVE_FETCH_TIMEOUT: Duration = Duration::from_secs(10);

struct RegistryCatalogSpec {
    entry: ApprovedRegistryEntry,
    package_names: &'static [&'static str],
}

/// Backward-compatible enriched registry entry returned by `GET /api/design/registries`.
///
/// Flattens [`ApprovedRegistryEntry`] so all existing fields remain at the top level while adding
/// real `package.json` installation detection metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnrichedRegistryEntry {
    #[serde(flatten)]
    pub entry: ApprovedRegistryEntry,
    pub package_names: Vec<String>,
    pub installed: bool,
    pub installed_version: Option<String>,
    #[serde(default)]
    pub detected_in: Vec<String>,
}

/// Single item returned by `GET /api/design/registries/live`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveRegistryItem {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub registry_dependencies: Vec<String>,
    #[serde(default)]
    pub install_cmd: String,
    #[serde(default)]
    pub url: Option<String>,
}

/// Response returned by `GET /api/design/registries/live?q=<query>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveRegistrySearchResponse {
    pub query: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub total: usize,
    pub items: Vec<LiveRegistryItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RegistryCacheFile {
    fetched_at: DateTime<Utc>,
    items: Vec<LiveRegistryItem>,
}

/// Query parameters for `GET /api/design/registries/live`.
#[derive(Debug, Default, Deserialize)]
pub struct LiveRegistryQuery {
    #[serde(default)]
    pub q: String,
}

#[allow(clippy::too_many_lines)]
fn catalog_specs() -> Vec<RegistryCatalogSpec> {
    let mk = |name: &str,
              url: &str,
              category: &str,
              install_cmd: &str,
              js_weight_note: &str,
              when_to_use: &str,
              when_to_avoid: &str,
              package_names: &'static [&'static str]| RegistryCatalogSpec {
        entry: ApprovedRegistryEntry {
            name: name.to_owned(),
            url: url.to_owned(),
            category: category.to_owned(),
            install_cmd: install_cmd.to_owned(),
            js_weight_note: js_weight_note.to_owned(),
            when_to_use: when_to_use.to_owned(),
            when_to_avoid: when_to_avoid.to_owned(),
        },
        package_names,
    };

    vec![
        // --- Core 10 original registries (names kept verbatim for compatibility) ---
        mk(
            "shadcn/ui",
            "https://ui.shadcn.com",
            "primitives",
            "npx shadcn@latest add button dialog table",
            "0 KB runtime propre (copy-paste Radix/Base UI, ~5-15 KB par primitive importée)",
            "Socle universel pour tous les formulaires, tableaux, dialogues, menus et contrôles métier accessibles.",
            "Pour des effets hero narratifs ou des animations 3D spécialisées.",
            &["shadcn", "shadcn-ui", "class-variance-authority"],
        ),
        mk(
            "Magic UI",
            "https://magicui.design",
            "marketing_ui",
            "npx shadcn@latest add https://magicui.design/r/bento-grid.json",
            "Léger à moyen (~4-18 KB gzip selon le bloc; dépend souvent de Motion)",
            "Pages marketing, hero expressifs, preuves sociales, bento grids et compteurs animés.",
            "Sur les écrans opérationnels `surgical` ou sous pression temporelle terrain.",
            &["magic-ui", "magicui"],
        ),
        mk(
            "Aceternity UI",
            "https://ui.aceternity.com",
            "showcase_ui",
            "npx shadcn@latest add https://ui.aceternity.com/registry/spotlight.json",
            "Moyen à lourd (~10-40 KB gzip; shaders/SVG/Motion selon composant)",
            "Démonstrations produit à fort impact visuel, pages de lancement et vitrines `expressive`.",
            "Dans les listes denses, back-offices, formulaires critiques ou mobiles bas de gamme.",
            &["aceternity-ui", "@tabler/icons-react"],
        ),
        mk(
            "Motion Primitives",
            "https://motion-primitives.com",
            "micro_motion",
            "npx motion-primitives@latest add morphing-dialog",
            "Léger (~2-8 KB par primitive au-dessus de Motion)",
            "Micro-interactions sobres (transitions de texte, accordéons, dialogues fluides, onglets `tactile_fast`).",
            "Lorsque `prefers-reduced-motion` est ignoré ou sur des KPI temps réel à rafraîchissement continu.",
            &["motion-primitives"],
        ),
        mk(
            "Cult UI",
            "https://www.cult-ui.com",
            "editorial_ui",
            "npx shadcn@latest add https://www.cult-ui.com/r/family-drawer.json",
            "Léger à moyen (~4-15 KB gzip; repose sur Tailwind et Motion)",
            "Composants tactiles éditoriaux (tiroirs fluides, cartes empilées, sélecteurs soignés).",
            "Pour des grilles de données massives (1 000+ lignes) ou des formulaires réglementaires stricts.",
            &["cult-ui"],
        ),
        mk(
            "Motion (Framer Motion)",
            "https://motion.dev",
            "motion_engine",
            "npm install motion",
            "Moyen (~32 KB gzip; ~6 KB avec LazyMotion + domAnimation)",
            "Orchestration d'états React, transitions de layout, gestes et respect natif de `MotionConfig reducedMotion=\"user\"`.",
            "En remplacement de simples transitions CSS `opacity`/`transform` sur des hover basiques.",
            &["motion", "framer-motion"],
        ),
        mk(
            "GSAP",
            "https://gsap.com",
            "motion_engine",
            "npm install gsap",
            "Moyen (~23 KB gzip core, +14 KB ScrollTrigger)",
            "Timelines complexes, storytelling scrollytelling et chorégraphies SVG précises en zone `expressive`.",
            "Pour de simples transitions d'état React ou des écrans métier `surgical`.",
            &["gsap"],
        ),
        mk(
            "Lenis",
            "https://lenis.darkroom.engineering",
            "scroll",
            "npm install lenis",
            "Très léger (~4 KB gzip)",
            "Défilement inertiel maîtrisé sur landing pages éditoriales ou vitrines narratives.",
            "Dans les tableaux de bord, listes virtualisées, modales internes ou apps terrain sur mobile.",
            &["lenis", "@studio-freight/lenis"],
        ),
        mk(
            "React Three Fiber",
            "https://r3f.docs.pmnd.rs",
            "3d",
            "npm install three @react-three/fiber @react-three/drei",
            "Lourd (~160-220 KB gzip avec Three.js; lazy-load obligatoire)",
            "Scènes 3D interactives à valeur métier (jumeau numérique, configurateur, visualisation spatiale) si `allow_3d_depth = true`.",
            "Comme décoration pure sur un SaaS quotidien ou sur réseau 3G/batterie contrainte.",
            &["@react-three/fiber", "three"],
        ),
        mk(
            "Spline",
            "https://spline.design",
            "3d",
            "npm install @splinetool/react-spline",
            "Lourd (~180+ KB gzip runtime + scène .splinecode; lazy-load & fallback image obligatoires)",
            "Objets 3D hero conçus par un designer avec fallback statique pour `prefers-reduced-motion` et mobile.",
            "Si la page doit rester instantanée (`LCP < 1.5s`), hors-ligne ou sans GPU dédié.",
            &["@splinetool/react-spline", "@splinetool/runtime"],
        ),
        // --- Extended curated catalog (25+ additional real UI/motion/data/form libraries) ---
        mk(
            "Animate UI",
            "https://animate-ui.com",
            "micro_motion",
            "npm install @animate-ui/react",
            "Léger (~5-16 KB gzip tree-shaken selon primitives animées)",
            "Primitives animées clés-en-main compatibles Radix/Base UI et Motion.",
            "Quand de simples classes CSS suffisent sur un flux critique ultra-dense.",
            &["@animate-ui/react"],
        ),
        mk(
            "ElevenLabs UI",
            "https://ui.elevenlabs.io",
            "voice_ai_ui",
            "npm install @elevenlabs/react",
            "Moyen (~18-35 KB gzip selon composants audio/waveform)",
            "Orbes vocaux, lecteurs audio, waveforms et interfaces conversationnelles temps réel.",
            "Sur les écrans sans fonctionnalité audio ou voix.",
            &["@elevenlabs/react", "@elevenlabs/client"],
        ),
        mk(
            "Base UI",
            "https://base-ui.com",
            "primitives",
            "npm install @base-ui/react",
            "Léger (~6-20 KB gzip tree-shaken par primitive)",
            "Primitives headless modernes sans style imposé, excellente accessibilité ARIA.",
            "Si l'équipe standardise exclusivement sur Radix UI sans couche d'abstraction.",
            &["@base-ui/react"],
        ),
        mk(
            "Radix UI",
            "https://www.radix-ui.com",
            "primitives",
            "npm install @radix-ui/react-dialog",
            "Léger (~4-14 KB gzip par package indépendant)",
            "Composants accessibles robustes (dialog, popover, tabs, dropdown, tooltip).",
            "Pour de la logique métier spécifique qui n'implique pas de contrôle interactif ARIA.",
            &[
                "@radix-ui/react-dialog",
                "@radix-ui/react-popover",
                "@radix-ui/react-dropdown-menu",
                "@radix-ui/react-tabs",
                "@radix-ui/react-tooltip",
                "@radix-ui/react-select",
            ],
        ),
        mk(
            "Headless UI",
            "https://headlessui.com",
            "primitives",
            "npm install @headlessui/react",
            "Léger (~10-18 KB gzip)",
            "Primitives accessibles conçues pour Tailwind CSS (combobox, listbox, modal, switch).",
            "Si Radix UI ou Base UI couvre déjà toutes les primitives du design system.",
            &["@headlessui/react"],
        ),
        mk(
            "React Aria",
            "https://react-spectrum.adobe.com/react-aria",
            "primitives",
            "npm install react-aria-components",
            "Moyen (~15-35 KB gzip selon composants)",
            "Exigences d'accessibilité internationales strictes, date pickers et claviers complexes.",
            "Sur des micro-sites marketing sans formulaires riches.",
            &["react-aria-components", "react-aria"],
        ),
        mk(
            "Drei",
            "https://drei.docs.pmnd.rs",
            "3d",
            "npm install @react-three/drei",
            "Moyen à lourd (utilitaires au-dessus de Three.js / R3F; lazy-load obligatoire)",
            "Helpers caméra, contrôles orbite, environnement HDR et loaders glTF pour R3F.",
            "Sans scène React Three Fiber déjà justifiée.",
            &["@react-three/drei"],
        ),
        mk(
            "TanStack Table",
            "https://tanstack.com/table",
            "data_grid",
            "npm install @tanstack/react-table",
            "Léger (~15 KB gzip headless)",
            "Tableaux métier triables, filtrables, paginés, groupés avec colonnes épinglées.",
            "Pour un simple tableau statique de moins de 10 lignes.",
            &["@tanstack/react-table"],
        ),
        mk(
            "TanStack Virtual",
            "https://tanstack.com/virtual",
            "data_grid",
            "npm install @tanstack/react-virtual",
            "Très léger (~4 KB gzip)",
            "Virtualisation fluide de listes ou grilles dépassant 500 lignes.",
            "Pour des listes courtes où la pagination serveur ou le rendu direct suffit.",
            &["@tanstack/react-virtual"],
        ),
        mk(
            "Recharts",
            "https://recharts.org",
            "charts",
            "npm install recharts",
            "Moyen à lourd (~85-110 KB gzip; code-split recommandé)",
            "Graphiques analytiques React déclaratifs (courbes, barres, aires, répartitions).",
            "Pour des visualisations temps réel 60 fps massives (préférer Canvas/WebGL).",
            &["recharts"],
        ),
        mk(
            "Tremor",
            "https://tremor.so",
            "charts",
            "npm install @tremor/react",
            "Moyen (~40-90 KB gzip selon composants importés)",
            "Tableaux de bord KPI prêts à l'emploi alignés Tailwind CSS.",
            "Si le design system interdit les cartes pré-stylées externes.",
            &["@tremor/react"],
        ),
        mk(
            "cmdk",
            "https://cmdk.paco.me",
            "navigation",
            "npm install cmdk",
            "Très léger (~4 KB gzip)",
            "Palettes de commandes `Cmd+K`, recherche globale rapide et menus filtrables.",
            "Pour un simple champ de recherche texte sans actions clavier.",
            &["cmdk"],
        ),
        mk(
            "Sonner",
            "https://sonner.emilkowal.ski",
            "feedback",
            "npm install sonner",
            "Très léger (~5 KB gzip)",
            "Toasts empilables sobres avec support promesses et actions d'annulation.",
            "Pour des erreurs bloquantes qui exigent un bandeau inline persistant.",
            &["sonner"],
        ),
        mk(
            "Vaul",
            "https://vaul.emilkowal.ski",
            "overlay",
            "npm install vaul",
            "Léger (~7 KB gzip)",
            "Tiroirs tactiles mobile-first (bottom sheets) avec gestes de glissement naturels.",
            "Sur desktop large où un dialog centré ou un panneau latéral fixe est plus rapide.",
            &["vaul"],
        ),
        mk(
            "React Hook Form",
            "https://react-hook-form.com",
            "forms",
            "npm install react-hook-form",
            "Léger (~9 KB gzip)",
            "Formulaires multi-champs performants avec validation découplée et re-rendus minimaux.",
            "Pour un formulaire trivial à un seul champ contrôlé.",
            &["react-hook-form"],
        ),
        mk(
            "Zod",
            "https://zod.dev",
            "validation",
            "npm install zod",
            "Léger (~13 KB gzip)",
            "Validation de schémas partagée client/serveur avec inférence TypeScript stricte.",
            "En duplication d'une validation serveur déjà exposée sans besoin côté client.",
            &["zod"],
        ),
        mk(
            "Lucide",
            "https://lucide.dev",
            "icons",
            "npm install lucide-react",
            "Très léger (~0.5 KB par icône tree-shaken)",
            "Jeu d'icônes vectorielles cohérent, sobre et accessible pour UI métier.",
            "À la place d'illustrations de marque ou de schémas techniques complexes.",
            &["lucide-react"],
        ),
        mk(
            "Phosphor Icons",
            "https://phosphoricons.com",
            "icons",
            "npm install @phosphor-icons/react",
            "Léger (tree-shaken par icône; plusieurs graisses disponibles)",
            "Interfaces nécessitant plusieurs poids d'icônes (duotone, fill, bold, thin).",
            "En mélange anarchique avec un autre pack d'icônes déjà majoritaire.",
            &["@phosphor-icons/react"],
        ),
        mk(
            "Tailwind CSS",
            "https://tailwindcss.com",
            "styling",
            "npm install tailwindcss",
            "~5-25 KB CSS final purgé (0 KB runtime JS)",
            "Système de tokens utilitaires déterministe, thèmes CSS variables et responsive rapide.",
            "En imbriquant des chaînes `className` non factorisées au lieu de primitives réutilisables.",
            &["tailwindcss"],
        ),
        mk(
            "Class Variance Authority",
            "https://cva.style",
            "styling",
            "npm install class-variance-authority",
            "Minuscule (~1 KB gzip)",
            "Variantes typées de composants UI (taille, intention, densité, état).",
            "Sur un composant unique sans variante visuelle.",
            &["class-variance-authority"],
        ),
        mk(
            "dnd-kit",
            "https://dndkit.com",
            "interaction",
            "npm install @dnd-kit/core @dnd-kit/sortable",
            "Léger à moyen (~15-25 KB gzip)",
            "Glisser-déposer accessible clavier/souris/tactile (kanban, réordonnancement).",
            "Quand de simples boutons Monter/Descendre sont plus sûrs sur terrain mobile.",
            &["@dnd-kit/core", "@dnd-kit/sortable"],
        ),
        mk(
            "Embla Carousel",
            "https://www.embla-carousel.com",
            "navigation",
            "npm install embla-carousel-react",
            "Léger (~7 KB gzip)",
            "Carrousels fluides sans dépendance, galeries média et onboarding horizontal.",
            "Pour cacher des données métier critiques hors du flux de lecture principal.",
            &["embla-carousel-react"],
        ),
        mk(
            "React Day Picker",
            "https://daypicker.dev",
            "forms",
            "npm install react-day-picker",
            "Léger à moyen (~12-22 KB gzip)",
            "Sélecteurs de dates et plages calendrier localisés (planning, filtres).",
            "Si un champ `<input type=\"date\">` natif suffit sur mobile.",
            &["react-day-picker"],
        ),
        mk(
            "Input OTP",
            "https://input-otp.rodz.dev",
            "forms",
            "npm install input-otp",
            "Très léger (~3 KB gzip)",
            "Saisie de codes MFA, OTP SMS ou codes de confirmation à 6 chiffres.",
            "Pour des champs texte ou codes alphanumériques libres.",
            &["input-otp"],
        ),
        mk(
            "date-fns",
            "https://date-fns.org",
            "utility",
            "npm install date-fns",
            "Léger (tree-shaken par fonction importée)",
            "Formatage et calcul de dates localisés sans mutation.",
            "Si `Intl.DateTimeFormat` couvre déjà le besoin sans dépendance.",
            &["date-fns"],
        ),
        mk(
            "tw-animate-css",
            "https://github.com/Wombosvideo/tw-animate-css",
            "micro_motion",
            "npm install tw-animate-css",
            "0 KB JS (CSS pur léger)",
            "Animations CSS d'entrée/sortie sobres pour Tailwind v4 (overlays, popovers).",
            "Pour de la chorégraphie gestuelle ou scroll-linked complexe.",
            &["tw-animate-css"],
        ),
        mk(
            "clsx + tailwind-merge",
            "https://github.com/dcastil/tailwind-merge",
            "styling",
            "npm install clsx tailwind-merge",
            "Léger (~6 KB gzip combinés)",
            "Composition sûre des classes Tailwind via helper `cn()` sans conflits utilitaires.",
            "Sur un projet sans Tailwind CSS.",
            &["tailwind-merge", "clsx"],
        ),
    ]
}

/// Returns the default curated catalog of UI, motion, scroll, and 3D registries with install
/// commands, bundle-weight notes, and explicit usage guardrails.
#[must_use]
pub fn default_registries() -> Vec<ApprovedRegistryEntry> {
    catalog_specs().into_iter().map(|s| s.entry).collect()
}

/// Collects candidate `package.json` paths (`package.json`, `apps/*/package.json`,
/// `packages/*/package.json`) without descending into `node_modules`.
fn discover_package_jsons(repo_root: &Path) -> Vec<(String, std::path::PathBuf)> {
    let mut found = Vec::new();
    let root_pkg = repo_root.join("package.json");
    if root_pkg.is_file() {
        found.push(("package.json".to_owned(), root_pkg));
    }

    for subdir in ["apps", "packages"] {
        let dir = repo_root.join(subdir);
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut children: Vec<_> = entries.flatten().collect();
        children.sort_by_key(std::fs::DirEntry::file_name);
        for child in children {
            let file_name = child.file_name();
            let name = file_name.to_string_lossy();
            if name == "node_modules" || name.starts_with('.') {
                continue;
            }
            let pkg_path = child.path().join("package.json");
            if pkg_path.is_file() {
                found.push((format!("{subdir}/{name}/package.json"), pkg_path));
            }
        }
    }
    found
}

/// Scans `package.json`, `apps/*/package.json`, and `packages/*/package.json` read-only and
/// returns the curated registry catalog enriched with `installed`, `installed_version`, and
/// `detected_in`.
#[must_use]
pub fn scan_installed_packages(repo_root: &Path) -> Vec<EnrichedRegistryEntry> {
    // Map: package_name -> (first_version, sorted set of relative package.json paths)
    let mut installed_map: BTreeMap<String, (String, BTreeSet<String>)> = BTreeMap::new();

    for (rel_path, full_path) in discover_package_jsons(repo_root) {
        let Ok(raw) = fs::read_to_string(&full_path) else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        for section in ["dependencies", "devDependencies"] {
            let Some(obj) = parsed.get(section).and_then(Value::as_object) else {
                continue;
            };
            for (pkg_name, version_val) in obj {
                let version = version_val.as_str().unwrap_or("*").to_owned();
                let entry = installed_map
                    .entry(pkg_name.clone())
                    .or_insert_with(|| (version.clone(), BTreeSet::new()));
                entry.1.insert(rel_path.clone());
            }
        }
    }

    catalog_specs()
        .into_iter()
        .map(|spec| {
            let mut installed_version: Option<String> = None;
            let mut detected_in: BTreeSet<String> = BTreeSet::new();

            for &pkg in spec.package_names {
                if let Some((ver, locations)) = installed_map.get(pkg) {
                    if installed_version.is_none() {
                        installed_version = Some(ver.clone());
                    }
                    detected_in.extend(locations.iter().cloned());
                }
            }

            EnrichedRegistryEntry {
                entry: spec.entry,
                package_names: spec.package_names.iter().map(|p| (*p).to_owned()).collect(),
                installed: installed_version.is_some(),
                installed_version,
                detected_in: detected_in.into_iter().collect(),
            }
        })
        .collect()
}

fn filter_live_items(items: &[LiveRegistryItem], query: &str) -> Vec<LiveRegistryItem> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return items.to_vec();
    }
    items
        .iter()
        .filter(|item| {
            item.name.to_ascii_lowercase().contains(&q)
                || item.kind.to_ascii_lowercase().contains(&q)
                || item
                    .description
                    .as_deref()
                    .is_some_and(|d| d.to_ascii_lowercase().contains(&q))
                || item
                    .dependencies
                    .iter()
                    .any(|d| d.to_ascii_lowercase().contains(&q))
                || item
                    .registry_dependencies
                    .iter()
                    .any(|d| d.to_ascii_lowercase().contains(&q))
        })
        .cloned()
        .collect()
}

fn local_catalog_as_live_items() -> Vec<LiveRegistryItem> {
    catalog_specs()
        .into_iter()
        .map(|spec| LiveRegistryItem {
            name: spec.entry.name,
            kind: format!("catalog:{}", spec.entry.category),
            description: Some(spec.entry.when_to_use),
            dependencies: spec.package_names.iter().map(|p| (*p).to_owned()).collect(),
            registry_dependencies: Vec::new(),
            install_cmd: spec.entry.install_cmd,
            url: Some(spec.entry.url),
        })
        .collect()
}

fn parse_shadcn_index(raw: &str) -> Option<Vec<LiveRegistryItem>> {
    let val: Value = serde_json::from_str(raw).ok()?;
    let arr = val.as_array()?;
    let mut items = Vec::with_capacity(arr.len());
    for entry in arr {
        let Some(name) = entry.get("name").and_then(Value::as_str) else {
            continue;
        };
        let kind = entry
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("registry:ui")
            .to_owned();
        let description = entry
            .get("description")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        let dependencies = entry
            .get("dependencies")
            .and_then(Value::as_array)
            .map_or_default(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            });
        let registry_dependencies = entry
            .get("registryDependencies")
            .and_then(Value::as_array)
            .map_or_default(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            });
        items.push(LiveRegistryItem {
            name: name.to_owned(),
            kind,
            description,
            dependencies,
            registry_dependencies,
            install_cmd: format!("npx shadcn@latest add {name}"),
            url: Some(format!(
                "https://ui.shadcn.com/r/styles/default/{name}.json"
            )),
        });
    }
    Some(items)
}

fn read_registry_cache(cache_path: &Path) -> Option<RegistryCacheFile> {
    let raw = fs::read_to_string(cache_path).ok()?;
    serde_json::from_str::<RegistryCacheFile>(&raw).ok()
}

fn is_cache_fresh(cache: &RegistryCacheFile) -> bool {
    let age = Utc::now()
        .signed_duration_since(cache.fetched_at)
        .num_seconds();
    (0..REGISTRY_CACHE_TTL_SECS).contains(&age)
}

fn write_registry_cache(cache_path: &Path, items: &[LiveRegistryItem]) -> Option<DateTime<Utc>> {
    let fetched_at = Utc::now();
    let payload = RegistryCacheFile {
        fetched_at,
        items: items.to_vec(),
    };
    if let Some(parent) = cache_path.parent() {
        fs::create_dir_all(parent).ok()?;
    }
    let body = serde_json::to_string(&payload).ok()?;
    let tmp = cache_path.with_extension("json.tmp");
    fs::write(&tmp, body).ok()?;
    fs::rename(&tmp, cache_path).ok()?;
    Some(fetched_at)
}

/// Fetches the live `shadcn` registry index (with 24h off-repo cache) and filters by `query`.
/// Falls back cleanly to the curated local catalog when `offline` or network fails.
pub async fn fetch_live_registries_from_url(
    url: &str,
    cache_path: &Path,
    offline: bool,
    query: &str,
) -> LiveRegistrySearchResponse {
    let cached = read_registry_cache(cache_path);
    if let Some(ref c) = cached {
        if is_cache_fresh(c) {
            let filtered = filter_live_items(&c.items, query);
            return LiveRegistrySearchResponse {
                query: query.to_owned(),
                source: "cache".to_owned(),
                cached_at: Some(c.fetched_at),
                note: None,
                total: filtered.len(),
                items: filtered,
            };
        }
    }

    if offline {
        let local = local_catalog_as_live_items();
        let filtered = filter_live_items(&local, query);
        return LiveRegistrySearchResponse {
            query: query.to_owned(),
            source: "local".to_owned(),
            cached_at: cached.map(|c| c.fetched_at),
            note: Some(
                "Daemon is running in --offline mode; serving local curated catalog.".to_owned(),
            ),
            total: filtered.len(),
            items: filtered,
        };
    }

    let fetch_result = async {
        let client = build_http_client(LIVE_FETCH_TIMEOUT).map_err(|e| e.to_string())?;
        let resp = client
            .get(url)
            .send()
            .await
            .map_err(|err| err.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status().as_u16()));
        }
        let body = read_bounded_body(resp).await.map_err(|e| e.to_string())?;
        parse_shadcn_index(&body).ok_or_else(|| "invalid shadcn registry index JSON".to_owned())
    }
    .await;

    match fetch_result {
        Ok(items) => {
            let cached_at = write_registry_cache(cache_path, &items);
            let filtered = filter_live_items(&items, query);
            LiveRegistrySearchResponse {
                query: query.to_owned(),
                source: "live".to_owned(),
                cached_at,
                note: None,
                total: filtered.len(),
                items: filtered,
            }
        }
        Err(err) => {
            if let Some(c) = cached {
                let filtered = filter_live_items(&c.items, query);
                return LiveRegistrySearchResponse {
                    query: query.to_owned(),
                    source: "cache".to_owned(),
                    cached_at: Some(c.fetched_at),
                    note: Some(format!("Live fetch failed ({err}); serving stale cache.")),
                    total: filtered.len(),
                    items: filtered,
                };
            }
            let local = local_catalog_as_live_items();
            let filtered = filter_live_items(&local, query);
            LiveRegistrySearchResponse {
                query: query.to_owned(),
                source: "local".to_owned(),
                cached_at: None,
                note: Some(format!(
                    "Live registry unreachable ({err}); serving local curated catalog."
                )),
                total: filtered.len(),
                items: filtered,
            }
        }
    }
}

/// `GET /api/design/registries` — returns the 30+ curated registry catalog enriched with
/// real read-only `package.json` installation detection.
#[allow(clippy::unused_async)]
pub async fn get_design_registries(
    State(state): State<Arc<AppState>>,
) -> Json<Vec<EnrichedRegistryEntry>> {
    Json(scan_installed_packages(state.store.repo_root()))
}

/// `GET /api/design/registries/live?q=<query>` — searches the live `shadcn/ui` index (cached 24h
/// off-repo) with clean fallback to the local curated catalog.
pub async fn get_design_registries_live(
    State(state): State<Arc<AppState>>,
    Query(query): Query<LiveRegistryQuery>,
) -> Json<LiveRegistrySearchResponse> {
    let cache_path = state
        .preview_profiles
        .repo_dir()
        .join(REGISTRY_CACHE_FILENAME);
    Json(
        fetch_live_registries_from_url(
            DEFAULT_SHADCN_REGISTRY_INDEX_URL,
            &cache_path,
            state.offline,
            &query.q,
        )
        .await,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_over_thirty_unique_entries_and_preserves_original_ten() {
        let list = default_registries();
        assert!(
            list.len() >= 30,
            "expected >= 30 entries, got {}",
            list.len()
        );
        let unique: BTreeSet<&str> = list.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(unique.len(), list.len(), "duplicate registry names found");
        for original in [
            "shadcn/ui",
            "Magic UI",
            "Aceternity UI",
            "Motion Primitives",
            "Cult UI",
            "Motion (Framer Motion)",
            "GSAP",
            "Lenis",
            "React Three Fiber",
            "Spline",
        ] {
            assert!(unique.contains(original), "missing original `{original}`");
        }
    }

    #[test]
    fn scan_installed_packages_detects_root_apps_and_packages_deps() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(
            dir.path().join("package.json"),
            r#"{"dependencies":{"zod":"^3.24.0"},"devDependencies":{"tailwindcss":"^4.0.0"}}"#,
        )
        .expect("root pkg");
        fs::create_dir_all(dir.path().join("apps/web")).expect("apps/web");
        fs::write(
            dir.path().join("apps/web/package.json"),
            r#"{"dependencies":{"recharts":"^2.15.0","@tanstack/react-table":"^8.20.0"}}"#,
        )
        .expect("web pkg");
        fs::create_dir_all(dir.path().join("packages/ui")).expect("packages/ui");
        fs::write(
            dir.path().join("packages/ui/package.json"),
            r#"{"dependencies":{"lucide-react":"^0.475.0","motion":"^12.0.0"}}"#,
        )
        .expect("ui pkg");

        let scanned = scan_installed_packages(dir.path());
        let by_name: BTreeMap<_, _> = scanned
            .into_iter()
            .map(|e| (e.entry.name.clone(), e))
            .collect();

        assert!(by_name["Zod"].installed);
        assert_eq!(by_name["Zod"].installed_version.as_deref(), Some("^3.24.0"));
        assert!(by_name["Tailwind CSS"].installed);
        assert!(by_name["Recharts"].installed);
        assert_eq!(
            by_name["Recharts"].detected_in,
            vec!["apps/web/package.json"]
        );
        assert!(by_name["TanStack Table"].installed);
        assert!(by_name["Lucide"].installed);
        assert!(by_name["Motion (Framer Motion)"].installed);
        assert!(!by_name["GSAP"].installed);
        assert!(by_name["GSAP"].installed_version.is_none());
    }
}
