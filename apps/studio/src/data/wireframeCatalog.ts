import type {
  Fidelity,
  ReadingPriority,
  SurfaceArchetype,
  WireframeBlock,
} from "../generated";

export interface WireframeBlockTemplate {
  type: string;
  label: string;
  description: string;
  defaultIntent: string;
  defaultPriority: ReadingPriority;
}

export const WIREFRAME_BLOCK_CATALOG: readonly WireframeBlockTemplate[] = [
  {
    type: "header",
    label: "En-tête de page",
    description: "Titre clair, contexte immédiat et fil d'Ariane.",
    defaultIntent: "Situer immédiatement l'utilisateur et nommer l'objet courant.",
    defaultPriority: "P1",
  },
  {
    type: "toolbar",
    label: "Barre d'actions & filtres",
    description: "Recherche, filtres métier et tris conservés en URL.",
    defaultIntent: "Permettre de filtrer rapidement sans perdre le contexte.",
    defaultPriority: "P1",
  },
  {
    type: "primary_action",
    label: "Action principale",
    description: "Bouton principal unique et sans ambiguïté.",
    defaultIntent: "Rendre l'action la plus fréquente évidente dès le premier regard.",
    defaultPriority: "P1",
  },
  {
    type: "kpi_strip",
    label: "Bandeau d'indicateurs",
    description: "3 à 4 métriques actionnables avec comparaison.",
    defaultIntent: "Donner une lecture instantanée de l'état de l'activité.",
    defaultPriority: "P2",
  },
  {
    type: "data_table",
    label: "Tableau / Liste structurée",
    description: "Colonnes scannables, statuts clairs et actions au survol.",
    defaultIntent: "Comparer et sélectionner rapidement plusieurs entrées.",
    defaultPriority: "P1",
  },
  {
    type: "form_section",
    label: "Formulaire / Éditeur métier",
    description: "Champs groupés par logique métier avec validation inline.",
    defaultIntent: "Saisir sans friction et prévenir les erreurs avant envoi.",
    defaultPriority: "P1",
  },
  {
    type: "detail_panel",
    label: "Panneau de détail",
    description: "Synthèse structurée d'un enregistrement sélectionné.",
    defaultIntent: "Consulter les informations clés sans changer d'écran.",
    defaultPriority: "P2",
  },
  {
    type: "drawer",
    label: "Tiroir latéral",
    description: "Édition ou aperçu contextuel superposé à la liste.",
    defaultIntent: "Conserver le contexte de travail pendant une édition rapide.",
    defaultPriority: "P2",
  },
  {
    type: "empty_state",
    label: "État vide guidé",
    description: "Explication courte et action de démarrage directe.",
    defaultIntent: "Accompagner la première création au lieu d'afficher une page vide.",
    defaultPriority: "P2",
  },
  {
    type: "alert_banner",
    label: "Bannière garde-fou",
    description: "Avertissement contextuel sur un état bloqué ou critique.",
    defaultIntent: "Prévenir une erreur coûteuse avant validation.",
    defaultPriority: "P3",
  },
] as const;

export const FIDELITY_OPTIONS: readonly { value: Fidelity; label: string }[] = [
  { value: "intention", label: "Intention" },
  { value: "wireframe", label: "Wireframe" },
  { value: "live_mockup", label: "Maquette vivante" },
  { value: "shipped", label: "Livrée" },
] as const;

export const ARCHETYPE_OPTIONS: readonly { value: SurfaceArchetype; label: string }[] = [
  { value: "editor", label: "Éditeur métier" },
  { value: "dashboard", label: "Dashboard" },
  { value: "bulk_list", label: "Liste en masse" },
  { value: "confirm_modal", label: "Modale de confirmation" },
  { value: "settings", label: "Paramètres" },
] as const;

export const ARCHETYPE_WIREFRAME_PRESETS: Record<SurfaceArchetype, readonly WireframeBlock[]> = {
  bulk_list: [
    {
      block_type: "header",
      label: "En-tête & compteur",
      intent: "Afficher le titre, le total actif et le rôle courant.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "toolbar",
      label: "Recherche & filtres",
      intent: "Filtrer par statut et période sans perdre le scroll.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "primary_action",
      label: "Créer un élément",
      intent: "Ouvrir la création rapide sans quitter la liste.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "data_table",
      label: "Liste scannable",
      intent: "Exposer les colonnes critiques, le statut et l'action directe.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "empty_state",
      label: "État vide guidé",
      intent: "Proposer la première création ou réinitialiser les filtres.",
      priority: "P2",
      graph_refs: [],
      hidden_for_personas: [],
    },
  ],
  editor: [
    {
      block_type: "header",
      label: "Titre & statut de brouillon",
      intent: "Afficher l'objet édité et son état d'enregistrement.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "alert_banner",
      label: "Garde-fou modifications",
      intent: "Avertir en cas de champ critique incomplet ou de conflit.",
      priority: "P2",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "form_section",
      label: "Blocs de saisie métier",
      intent: "Structurer la saisie du général au spécifique avec calcul en direct.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "detail_panel",
      label: "Résumé latéral",
      intent: "Garder visibles les totaux et impacts pendant la frappe.",
      priority: "P2",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "primary_action",
      label: "Enregistrer / Valider",
      intent: "Confirmer avec feedback immédiat et réversibilité si possible.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
  ],
  dashboard: [
    {
      block_type: "header",
      label: "En-tête & sélecteur de période",
      intent: "Cadrer la période analysée et le périmètre équipe.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "kpi_strip",
      label: "Indicateurs prioritaires",
      intent: "Résumer 3 à 4 signaux actionnables sans surcharge visuelle.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "data_table",
      label: "Éléments à traiter",
      intent: "Lister les alertes ou tâches demandant une action immédiate.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "empty_state",
      label: "Démarrage guidé",
      intent: "Expliquer quoi connecter quand aucune métrique n'est disponible.",
      priority: "P2",
      graph_refs: [],
      hidden_for_personas: [],
    },
  ],
  confirm_modal: [
    {
      block_type: "header",
      label: "Intitulé explicite",
      intent: "Nommer exactement l'action et l'objet impacté.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "alert_banner",
      label: "Conséquence irréversible",
      intent: "Décrire clairement ce qui change ou ne peut pas être annulé.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "detail_panel",
      label: "Éléments affectés",
      intent: "Afficher le nombre et le nom des ressources concernées.",
      priority: "P2",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "primary_action",
      label: "Confirmer l'action",
      intent: "Distinguer visuellement l'annulation calme de la confirmation.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
  ],
  settings: [
    {
      block_type: "header",
      label: "Section de réglages",
      intent: "Clarifier la portée (compte, équipe ou projet).",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "form_section",
      label: "Paramètres groupés",
      intent: "Présenter les options avec valeurs par défaut explicites.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "alert_banner",
      label: "Zone sensible",
      intent: "Isoler les actions critiques ou de sécurité.",
      priority: "P3",
      graph_refs: [],
      hidden_for_personas: [],
    },
    {
      block_type: "primary_action",
      label: "Appliquer les changements",
      intent: "Sauvegarder explicitement avec confirmation claire.",
      priority: "P1",
      graph_refs: [],
      hidden_for_personas: [],
    },
  ],
};

export function createBlockFromTemplate(blockType: string): WireframeBlock {
  const tpl =
    WIREFRAME_BLOCK_CATALOG.find((item) => item.type === blockType) ??
    WIREFRAME_BLOCK_CATALOG[0];
  return {
    block_type: tpl.type,
    label: tpl.label,
    intent: tpl.defaultIntent,
    priority: tpl.defaultPriority,
    graph_refs: [],
    hidden_for_personas: [],
  };
}

export function blockTypeLabel(blockType: string): string {
  return (
    WIREFRAME_BLOCK_CATALOG.find((item) => item.type === blockType)?.label ??
    blockType
  );
}

export function fidelityLabel(fidelity: Fidelity): string {
  return FIDELITY_OPTIONS.find((opt) => opt.value === fidelity)?.label ?? fidelity;
}

export function archetypeLabel(archetype: SurfaceArchetype): string {
  return ARCHETYPE_OPTIONS.find((opt) => opt.value === archetype)?.label ?? archetype;
}

export function validateLoopbackPreviewOrigin(
  raw: string,
): { ok: true; origin: string } | { ok: false; error: string } {
  const trimmed = raw.trim();
  if (!trimmed) {
    return { ok: true, origin: "" };
  }

  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return {
      ok: false,
      error: "URL invalide. Utilisez par exemple http://127.0.0.1:3000.",
    };
  }

  if (parsed.protocol !== "http:") {
    return {
      ok: false,
      error: "Seul le protocole http:// local est autorisé pour l'aperçu loopback.",
    };
  }

  if (parsed.username || parsed.password) {
    return {
      ok: false,
      error: "Les identifiants dans l'URL de prévisualisation sont interdits.",
    };
  }

  if (parsed.hostname !== "127.0.0.1" && parsed.hostname !== "localhost") {
    return {
      ok: false,
      error:
        "Origine refusée : seul le loopback local (127.0.0.1 ou localhost) est autorisé.",
    };
  }

  return { ok: true, origin: parsed.origin };
}

export function resolvePreviewRoute(routePattern: string, paramValue: string): string {
  const safeParam = encodeURIComponent(paramValue.trim() || "demo-1");
  return routePattern.replace(/\[\.\.\.[^\]]+\]|\[[^\]]+\]/g, safeParam);
}
