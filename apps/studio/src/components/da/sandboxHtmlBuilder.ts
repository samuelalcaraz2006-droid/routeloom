import type { DesignContract, DesignToken, DomainObject, MotionProfile, Surface } from "../../generated";

export type SandboxLayoutId = "split_editorial" | "bento_dense" | "app_sidebar" | "field_tactile";
export type SandboxFontPairingId = "editorial" | "technical_mono" | "warm_geometric" | "swiss_clean";
export type SandboxMotionId = "calm_120" | "spring_220" | "kinetic_380" | "reduced";
export type SandboxSurfaceState = "normal" | "empty" | "loading" | "error";
export type SandboxViewport = "desktop" | "mobile";

export interface SandboxPalette {
  id: string;
  name: string;
  bg: string;
  card: string;
  border: string;
  ink: string;
  muted: string;
  accent: string;
  accentInk: string;
}

export interface SandboxRenderInput {
  surface: Surface | null;
  objects: DomainObject[];
  layout: SandboxLayoutId;
  palette: SandboxPalette;
  fontPairing: SandboxFontPairingId;
  motion: SandboxMotionId;
  state: SandboxSurfaceState;
  viewport: SandboxViewport;
  reducedMotion: boolean;
  targetLabels?: Record<string, string>;
}

export const LAYOUT_OPTIONS: readonly { id: SandboxLayoutId; label: string; desc: string }[] = [
  { id: "split_editorial", label: "Split éditorial", desc: "Colonne récit + contexte latéral" },
  { id: "bento_dense", label: "Bento dense", desc: "Grille modulaire multi-signaux" },
  { id: "app_sidebar", label: "App sidebar", desc: "Rail navigation + workspace" },
  { id: "field_tactile", label: "Terrain tactile", desc: "Grandes cibles, hiérarchie franche" },
];

export const FONT_OPTIONS: readonly { id: SandboxFontPairingId; label: string; heading: string; body: string; mono: string }[] = [
  { id: "editorial", label: "Éditorial", heading: "Georgia, 'Iowan Old Style', serif", body: "system-ui, -apple-system, 'Segoe UI', sans-serif", mono: "ui-monospace, 'SFMono-Regular', Menlo, monospace" },
  { id: "technical_mono", label: "Tech Mono", heading: "ui-monospace, 'SFMono-Regular', Menlo, monospace", body: "system-ui, -apple-system, 'Segoe UI', sans-serif", mono: "ui-monospace, 'SFMono-Regular', Menlo, monospace" },
  { id: "warm_geometric", label: "Warm Geo", heading: "'Avenir Next', 'Trebuchet MS', system-ui, sans-serif", body: "'Avenir Next', system-ui, -apple-system, sans-serif", mono: "ui-monospace, 'SFMono-Regular', Menlo, monospace" },
  { id: "swiss_clean", label: "Swiss Clean", heading: "'Helvetica Neue', Arial, system-ui, sans-serif", body: "'Helvetica Neue', Arial, system-ui, sans-serif", mono: "ui-monospace, 'SFMono-Regular', Menlo, monospace" },
];

export const MOTION_OPTIONS: readonly { id: SandboxMotionId; label: string; minMs: number; maxMs: number; easing: string; style: string; liftPx: number }[] = [
  { id: "calm_120", label: "Calme (120ms)", minMs: 90, maxMs: 120, easing: "ease-out", style: "calm", liftPx: 1 },
  { id: "spring_220", label: "Ressort (220ms)", minMs: 140, maxMs: 220, easing: "cubic-bezier(0.22, 1, 0.36, 1)", style: "tactile", liftPx: 3 },
  { id: "kinetic_380", label: "Cinétique (380ms)", minMs: 220, maxMs: 380, easing: "cubic-bezier(0.16, 1, 0.3, 1)", style: "kinetic", liftPx: 5 },
  { id: "reduced", label: "Réduit (0ms)", minMs: 0, maxMs: 0, easing: "linear", style: "reduced", liftPx: 0 },
];

export const CURATED_PALETTES: readonly SandboxPalette[] = [
  { id: "paper_ink", name: "Papier & Encre", bg: "#faf7f2", card: "#ffffff", border: "#e2dacd", ink: "#1c1917", muted: "#57534e", accent: "#b45309", accentInk: "#ffffff" },
  { id: "obsidian_cobalt", name: "Obsidienne & Cobalt", bg: "#0f172a", card: "#1e293b", border: "#334155", ink: "#f8fafc", muted: "#94a3b8", accent: "#38bdf8", accentInk: "#082f49" },
  { id: "linen_emerald", name: "Lin & Émeraude", bg: "#f4f8f5", card: "#ffffff", border: "#c7dcd0", ink: "#102a1d", muted: "#3f6250", accent: "#0f766e", accentInk: "#ffffff" },
  { id: "slate_copper", name: "Ardoise & Cuivre", bg: "#14161a", card: "#1e2228", border: "#323842", ink: "#f3f4f6", muted: "#9ca3af", accent: "#e07a5f", accentInk: "#14161a" },
  { id: "chalk_indigo", name: "Craie & Indigo", bg: "#f6f7fb", card: "#ffffff", border: "#d8dced", ink: "#16192c", muted: "#4e5575", accent: "#4338ca", accentInk: "#ffffff" },
  { id: "sand_sage", name: "Sable & Sauge", bg: "#f3efe6", card: "#fdfbf6", border: "#d9d0be", ink: "#24211b", muted: "#5e5749", accent: "#3f6212", accentInk: "#ffffff" },
];

const SAFE_COLOR_RE = /^(#[0-9a-fA-F]{3,8}|(?:rgb|rgba|hsl|hsla|oklch|oklab)\([0-9.,%\s/\-+a-zA-Z]+\))$/;

export function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;")
    .replace(/`/g, "&#96;");
}

export function sanitizeCssColor(raw: string | undefined, fallback: string): string {
  const trimmed = (raw ?? "").trim();
  return trimmed && !trimmed.includes(";") && !trimmed.includes("url(") && SAFE_COLOR_RE.test(trimmed) ? trimmed : fallback;
}

function parseRgb(color: string): [number, number, number] | null {
  const c = color.trim().toLowerCase();
  if (c.startsWith("#")) {
    const hex = c.slice(1);
    if (hex.length === 3 || hex.length === 4) {
      return [parseInt(hex[0] + hex[0], 16), parseInt(hex[1] + hex[1], 16), parseInt(hex[2] + hex[2], 16)];
    }
    if (hex.length === 6 || hex.length === 8) {
      return [parseInt(hex.slice(0, 2), 16), parseInt(hex.slice(2, 4), 16), parseInt(hex.slice(4, 6), 16)];
    }
    return null;
  }
  const m = c.match(/^rgba?\(\s*(\d+(?:\.\d+)?)\s*[,\s]\s*(\d+(?:\.\d+)?)\s*[,\s]\s*(\d+(?:\.\d+)?)/);
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : null;
}

function relativeLuminance([r, g, b]: [number, number, number]): number {
  const [lr, lg, lb] = [r, g, b].map((v) => {
    const s = Math.max(0, Math.min(255, v)) / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * lr + 0.7152 * lg + 0.0722 * lb;
}

export function contrastRatio(fg: string, bg: string): number | null {
  const a = parseRgb(fg);
  const b = parseRgb(bg);
  if (!a || !b) return null;
  const l1 = relativeLuminance(a);
  const l2 = relativeLuminance(b);
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
}

export function wcagGrade(ratio: number | null): "AAA" | "AA" | "AA+" | "Fail" {
  if (ratio === null) return "Fail";
  return ratio >= 7 ? "AAA" : ratio >= 4.5 ? "AA" : ratio >= 3 ? "AA+" : "Fail";
}

function resolveTokenValue(raw: string, tokenMap: Map<string, string>, depth = 0): string | null {
  if (depth > 8) return null;
  const trimmed = raw.trim();
  const varMatch = trimmed.match(/^var\(\s*(--[a-zA-Z0-9_-]+)\s*(?:,\s*([^)]+))?\)$/);
  if (!varMatch) return SAFE_COLOR_RE.test(trimmed) ? trimmed : null;
  const target = tokenMap.get(varMatch[1]);
  if (target) {
    const resolved = resolveTokenValue(target, tokenMap, depth + 1);
    if (resolved) return resolved;
  }
  return varMatch[2] ? resolveTokenValue(varMatch[2], tokenMap, depth + 1) : null;
}

export function extractProjectPalette(design: DesignContract | null): SandboxPalette {
  const fallback = CURATED_PALETTES[0];
  if (!design || design.tokens.length === 0) return { ...fallback, id: "project", name: "Projet actuel" };
  const map = new Map<string, string>();
  for (const t of design.tokens) map.set(t.name, t.value);
  const pick = (names: string[], fb: string) => {
    for (const n of names) {
      const raw = map.get(n);
      if (raw) {
        const res = resolveTokenValue(raw, map);
        if (res) return res;
      }
    }
    return fb;
  };
  return {
    id: "project",
    name: "Projet actuel",
    bg: pick(["--background", "--surface-s0", "--surface-0", "--bg"], fallback.bg),
    card: pick(["--card", "--surface-s1", "--surface-1", "--background"], fallback.card),
    border: pick(["--border", "--outline-low", "--outline-med"], fallback.border),
    ink: pick(["--foreground", "--text-high", "--ink"], fallback.ink),
    muted: pick(["--muted-foreground", "--text-med", "--text-low"], fallback.muted),
    accent: pick(["--primary", "--action-primary-bg", "--brand-500", "--accent"], fallback.accent),
    accentInk: pick(["--primary-foreground", "--action-primary-fg", "--accent-foreground"], fallback.accentInk),
  };
}

export function paletteToDesignTokens(
  palette: SandboxPalette,
  existing: DesignToken[],
  sourceFile = ".routeloom/design/tokens.toml",
): DesignToken[] {
  const updates: Array<[string, string]> = [
    ["--background", palette.bg],
    ["--foreground", palette.ink],
    ["--card", palette.card],
    ["--border", palette.border],
    ["--muted-foreground", palette.muted],
    ["--primary", palette.accent],
    ["--primary-foreground", palette.accentInk],
  ];
  const updateMap = new Map(updates);
  const seen = new Set<string>();
  const next = existing.map((t) => {
    const replacement = updateMap.get(t.name);
    if (replacement === undefined) return t;
    seen.add(t.name);
    return { ...t, value: replacement, category: "color" as const };
  });
  for (const [name, value] of updates) {
    if (!seen.has(name)) next.push({ name, value, category: "color", source_file: sourceFile });
  }
  return next;
}

export function motionIdToProfile(motion: SandboxMotionId, reducedMotion: boolean): MotionProfile {
  const opt = MOTION_OPTIONS.find((m) => m.id === motion) ?? MOTION_OPTIONS[1];
  return {
    style: opt.style,
    duration_ms_min: opt.minMs,
    duration_ms_max: opt.maxMs,
    prefers_reduced_motion_fallback: reducedMotion || motion === "reduced",
    allow_3d_depth: motion === "kinetic_380",
  };
}

function renderBlocksHtml(surface: Surface | null, objects: DomainObject[]): string {
  const blocks = surface?.wireframe?.blocks ?? [];
  if (blocks.length > 0) {
    return blocks
      .map((b) => {
        const pr = escapeHtml(b.priority || "P2");
        const prCls = b.priority === "P1" ? "p1" : b.priority === "P3" ? "p3" : "p2";
        const meta = [b.block_type, b.placement, b.constraint].filter((v): v is string => Boolean(v)).map(escapeHtml).join(" · ");
        return `<article class="blk blk-${prCls}" tabindex="0"><div class="blk-head"><span class="badge badge-${prCls}">${pr}</span><span class="blk-type">${escapeHtml(b.block_type)}</span></div><h3>${escapeHtml(b.label)}</h3><p>${escapeHtml(b.intent || meta || "Bloc sémantique de la surface.")}</p></article>`;
      })
      .join("\n");
  }
  const primaryObj = objects[0]?.name ?? "Données métier";
  return [
    `<article class="blk blk-p1" tabindex="0"><div class="blk-head"><span class="badge badge-p1">P1</span><span class="blk-type">header_action</span></div><h3>${escapeHtml(surface?.title ?? "Surface active")}</h3><p>${escapeHtml(surface?.summary || "Action principale et statut courant de l'écran.")}</p></article>`,
    `<article class="blk blk-p2" tabindex="0"><div class="blk-head"><span class="badge badge-p2">P2</span><span class="blk-type">collection</span></div><h3>Vue ${escapeHtml(primaryObj)}</h3><p>Champs clés filtrables et accès direct aux enregistrements liés.</p></article>`,
    `<article class="blk blk-p3" tabindex="0"><div class="blk-head"><span class="badge badge-p3">P3</span><span class="blk-type">meta_panel</span></div><h3>Historique &amp; garde-fous</h3><p>Signaux contextuels, audit et raccourcis secondaires.</p></article>`,
  ].join("\n");
}

function renderObjectsHtml(objects: DomainObject[]): string {
  if (objects.length === 0) return `<div class="muted-box">Aucun objet métier lié à cette surface.</div>`;
  return objects
    .slice(0, 6)
    .map((obj) => {
      const fields = obj.fields.slice(0, 5).map((f) => `<span class="chip">${escapeHtml(f.name)} <em>${escapeHtml(f.field_type)}</em></span>`).join("");
      const extra = obj.fields.length > 5 ? `<span class="chip">+${obj.fields.length - 5}</span>` : "";
      return `<div class="obj-card"><strong>${escapeHtml(obj.name)}</strong><div class="chips">${fields}${extra || (obj.fields.length === 0 ? `<span class="chip">sans champ déclaré</span>` : "")}</div></div>`;
    })
    .join("\n");
}

function renderEdgesHtml(surface: Surface | null, targetLabels?: Record<string, string>): string {
  const edges = surface?.edges ?? [];
  if (edges.length === 0) return `<button type="button" class="btn btn-primary" data-toast="Action principale déclenchée">Action principale</button>`;
  return edges
    .slice(0, 4)
    .map((edge, idx) => {
      const target = targetLabels?.[edge.target_id] ?? edge.target_id;
      const label = edge.trigger?.trim() || `${edge.kind} → ${target}`;
      return `<button type="button" class="${idx === 0 ? "btn btn-primary" : "btn btn-ghost"}" data-toast="${escapeHtml(`Navigation simulée : ${label}`)}">${escapeHtml(label)}</button>`;
    })
    .join("\n");
}

export function buildSandboxHtml(input: SandboxRenderInput): string {
  const { surface, objects, layout, palette, fontPairing, motion, state, viewport, reducedMotion, targetLabels } = input;
  const font = FONT_OPTIONS.find((f) => f.id === fontPairing) ?? FONT_OPTIONS[0];
  const mot = MOTION_OPTIONS.find((m) => m.id === motion) ?? MOTION_OPTIONS[1];
  const isReduced = reducedMotion || motion === "reduced";
  const ms = isReduced ? 0 : mot.maxMs;
  const lift = isReduced ? 0 : mot.liftPx;

  const bg = sanitizeCssColor(palette.bg, "#faf7f2");
  const card = sanitizeCssColor(palette.card, "#ffffff");
  const border = sanitizeCssColor(palette.border, "#e2dacd");
  const ink = sanitizeCssColor(palette.ink, "#1c1917");
  const muted = sanitizeCssColor(palette.muted, "#57534e");
  const accent = sanitizeCssColor(palette.accent, "#b45309");
  const accentInk = sanitizeCssColor(palette.accentInk, "#ffffff");

  const title = escapeHtml(surface?.title ?? "Aucune surface sélectionnée");
  const route = escapeHtml(surface?.code_binding?.route_pattern ?? "/route");
  const summary = escapeHtml(surface?.summary || "Sélectionnez une surface réelle du projet pour tester son rendu.");
  const zone = escapeHtml(surface?.zone ?? "général");
  const ratio = contrastRatio(ink, bg);
  const ratioLabel = ratio ? `${ratio.toFixed(1)}:1 ${wcagGrade(ratio)}` : "n/a";
  const isMob = viewport === "mobile";

  const mainContent =
    state === "empty"
      ? `<div class="state-box"><h3>État vide — rien à afficher</h3><p>Aucun élément sur <code>${route}</code> pour le moment.</p><button type="button" class="btn btn-primary" data-toast="Création initialisée (état vide)">Créer le premier élément</button></div>`
      : state === "loading"
        ? `<div class="state-box" aria-busy="true"><div class="skel skel-lg"></div><div class="skel-grid"><div class="skel skel-card"></div><div class="skel skel-card"></div><div class="skel skel-card"></div></div><p>Chargement de <code>${route}</code>…</p></div>`
        : state === "error"
          ? `<div class="state-box state-error" role="alert"><h3>Erreur temporaire sur ${title}</h3><p>Impossible de charger ${objects.length > 0 ? escapeHtml(objects[0].name) : "les données métier"}.</p><button type="button" class="btn btn-primary" data-toast="Nouvelle tentative envoyée">Réessayer</button></div>`
          : `<div class="blocks">${renderBlocksHtml(surface, objects)}</div>`;

  return `<!doctype html>
<html lang="fr">
<head>
<meta charset="utf-8" />
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:;" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>${title}</title>
<style>
  :root{--bg:${bg};--card:${card};--border:${border};--ink:${ink};--muted:${muted};--accent:${accent};--accent-ink:${accentInk};--ms:${ms}ms;--ease:${mot.easing};--lift:${lift}px;--fh:${font.heading};--fb:${font.body};--fm:${font.mono};}
  *{box-sizing:border-box}body{margin:0;padding:16px;background:var(--bg);color:var(--ink);font-family:var(--fb);line-height:1.45}code,.mono{font-family:var(--fm);font-size:11px}
  .shell{max-width:${isMob ? "343px" : "1200px"};margin:0 auto;display:grid;gap:14px}
  .topbar{display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:10px;padding:12px 14px;background:var(--card);border:1px solid var(--border);border-radius:12px}
  .route{font-family:var(--fm);font-size:11px;color:var(--muted);background:color-mix(in srgb,var(--border) 35%,transparent);padding:2px 8px;border-radius:999px}
  .title-wrap h1{margin:0;font-family:var(--fh);font-size:${isMob ? "18px" : "22px"};letter-spacing:-.02em}.title-wrap p{margin:3px 0 0;font-size:12px;color:var(--muted)}
  .meta-pills,.chips,.actions{display:flex;flex-wrap:wrap;gap:6px;align-items:center}.actions{gap:8px;margin-top:8px}
  .pill,.chip{font-size:10px;font-family:var(--fm);border:1px solid var(--border);border-radius:999px;padding:2px 8px;color:var(--muted)}.chip{border-radius:6px;padding:1px 6px}.chip em{font-style:normal;opacity:.7}
  .layout{display:grid;gap:14px}.layout-split_editorial{grid-template-columns:${isMob ? "1fr" : "minmax(0,1.45fr) minmax(0,.85fr)"}}
  .layout-bento_dense .blocks{display:grid;grid-template-columns:${isMob ? "1fr" : "repeat(3,minmax(0,1fr))"};gap:10px}
  .layout-app_sidebar{grid-template-columns:${isMob ? "1fr" : "180px minmax(0,1fr)"}}
  .layout-field_tactile .blk{padding:18px;border-width:2px}.layout-field_tactile .btn{min-height:44px;font-size:13px;padding:10px 16px}
  .rail{background:var(--card);border:1px solid var(--border);border-radius:12px;padding:12px;display:flex;flex-direction:column;gap:8px}
  .rail-item{font-size:12px;padding:6px 8px;border-radius:8px;color:var(--muted)}.rail-item.active{background:color-mix(in srgb,var(--accent) 14%,transparent);color:var(--ink);font-weight:600}
  .blocks,.side{display:grid;gap:10px;align-content:start}
  .blk,.obj-card,.state-box,.panel{background:var(--card);border:1px solid var(--border);border-radius:12px;padding:14px;transition:transform var(--ms) var(--ease),border-color var(--ms) ease,opacity var(--ms) ease}
  .blk:hover,.obj-card:hover{transform:translateY(calc(-1 * var(--lift)));border-color:var(--accent)}.blk:focus-visible,.btn:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
  .blk-head{display:flex;justify-content:space-between;align-items:center;margin-bottom:6px}.blk-type{font-family:var(--fm);font-size:10px;color:var(--muted)}
  .blk h3,.state-box h3{margin:0 0 4px;font-family:var(--fh);font-size:14px}.blk p,.state-box p,.muted-box{margin:0;font-size:12px;color:var(--muted)}
  .badge{font-size:10px;font-family:var(--fm);font-weight:700;padding:1px 6px;border-radius:6px;border:1px solid var(--border)}.badge-p1{background:var(--accent);color:var(--accent-ink);border-color:transparent}.badge-p2{color:var(--ink)}.badge-p3{color:var(--muted)}
  .panel h2{margin:0 0 8px;font-size:11px;text-transform:uppercase;letter-spacing:.06em;color:var(--muted)}
  .obj-card{padding:10px;margin-bottom:8px}.obj-card:last-child{margin-bottom:0}.obj-card strong{font-size:12px;display:block;margin-bottom:6px}
  .btn{cursor:pointer;border-radius:9px;padding:7px 12px;font-family:var(--fb);font-size:12px;font-weight:600;border:1px solid var(--border);transition:transform var(--ms) var(--ease),opacity var(--ms) ease}
  .btn:hover{transform:translateY(calc(-1 * var(--lift)))}.btn:active{transform:scale(.98)}.btn-primary{background:var(--accent);color:var(--accent-ink);border-color:transparent}.btn-ghost{background:transparent;color:var(--ink)}
  .state-error{border-color:#dc2626}.state-error h3{color:#b91c1c}
  .skel-grid{display:grid;grid-template-columns:${isMob ? "1fr" : "repeat(3,1fr)"};gap:10px;margin:10px 0}.skel{background:color-mix(in srgb,var(--border) 55%,transparent);border-radius:8px;animation:pulse 1.4s ease-in-out infinite}.skel-lg{height:22px;width:55%}.skel-card{height:68px}
  @keyframes pulse{0%,100%{opacity:.5}50%{opacity:1}}
  .toast{position:fixed;bottom:12px;right:12px;background:var(--ink);color:var(--bg);font-size:11px;padding:7px 11px;border-radius:8px;opacity:0;pointer-events:none;transition:opacity var(--ms) ease}.toast.show{opacity:.95}
  @media (prefers-reduced-motion: reduce){*,*::before,*::after{animation-duration:0ms!important;transition-duration:0ms!important;transform:none!important}}
  ${isReduced ? "*,*::before,*::after{animation-duration:0ms!important;transition-duration:0ms!important;transform:none!important}" : ""}
</style>
</head>
<body data-state="${escapeHtml(state)}" data-viewport="${escapeHtml(viewport)}" data-layout="${escapeHtml(layout)}">
  <div class="shell">
    <header class="topbar">
      <div class="title-wrap">
        <div class="meta-pills"><span class="route">${route}</span><span class="pill">zone: ${zone}</span><span class="pill">${isMob ? "375px" : "1280px"}</span><span class="pill">WCAG ${escapeHtml(ratioLabel)}</span></div>
        <h1>${title}</h1>
        <p>${summary}</p>
      </div>
      <div class="actions">${renderEdgesHtml(surface, targetLabels)}</div>
    </header>
    <main class="layout layout-${escapeHtml(layout)}">
      ${layout === "app_sidebar" ? `<aside class="rail" aria-label="Navigation"><div class="rail-item active">${title}</div><div class="rail-item">Objets (${objects.length})</div><div class="rail-item">Liens (${surface?.edges.length ?? 0})</div><div class="rail-item">États (4)</div></aside>` : ""}
      <section aria-label="Contenu principal">${mainContent}</section>
      ${layout === "split_editorial" || layout === "field_tactile" ? `<aside class="side"><div class="panel"><h2>Objets liés (${objects.length})</h2>${renderObjectsHtml(objects)}</div></aside>` : ""}
    </main>
    ${layout === "bento_dense" || layout === "app_sidebar" ? `<section class="panel"><h2>Objets métier liés (${objects.length})</h2>${renderObjectsHtml(objects)}</section>` : ""}
  </div>
  <div id="toast" class="toast" role="status" aria-live="polite"></div>
  <script>(function(){var t=document.getElementById('toast'),tm=null;document.querySelectorAll('[data-toast]').forEach(function(el){el.addEventListener('click',function(){if(!t)return;t.textContent=el.getAttribute('data-toast')||'';t.classList.add('show');clearTimeout(tm);tm=setTimeout(function(){t.classList.remove('show');},1800);});});})();</script>
</body>
</html>`;
}
