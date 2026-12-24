import { useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  Building2,
  CheckCircle2,
  Compass,
  ScanSearch,
  ShoppingCart,
  Sparkles,
  Store,
  Terminal,
  Wrench,
} from "lucide-react";
import type { ObjectLifecycle, SurfaceStatus } from "../generated";
import { generateUlidId, useStudioStore } from "../store/useStudioStore";
import { Button, Chip, FeatureIcon, InfoNote } from "./ui";

interface DayZeroArchetype {
  id: "saas-b2b" | "ecommerce" | "internal-tool" | "marketplace";
  label: string;
  tagline: string;
  zone: string;
  decisionTitle: string;
  decisionStatement: string;
  decisionRationale: string;
  personaName: string;
  personaRole: string;
  personaPlan: string;
  personaContext: string;
  surfaces: Array<{
    title: string;
    summary: string;
    status: Extract<SurfaceStatus, "ghost" | "sandbox">;
    externalEntry?: boolean;
    edgeTrigger?: string;
    usePrimaryObject?: boolean;
  }>;
  objects: Array<{
    name: string;
    description: string;
    tableName: string;
    fields: Array<{ name: string; field_type: string; required: boolean; notes: string }>;
    lifecycle?: ObjectLifecycle;
  }>;
}

const ARCHETYPE_ICONS = {
  "saas-b2b": Building2,
  ecommerce: ShoppingCart,
  "internal-tool": Wrench,
  marketplace: Store,
} as const;

const DAY_ZERO_ARCHETYPES: DayZeroArchetype[] = [
  {
    id: "saas-b2b",
    label: "SaaS B2B multi-tenant",
    tagline: "Organisations isolées, gestion d'équipe et cycle d'abonnement.",
    zone: "workspace-b2b",
    decisionTitle: "Isolation multi-tenant stricte par organisation",
    decisionStatement:
      "Chaque donnée métier est rattachée à une organisation et protégée par RLS selon l'appartenance active.",
    decisionRationale:
      "Archétype Day-0 SaaS B2B multi-tenant avec surfaces ghost et sandbox prêtes à valider.",
    personaName: "Admin d'organisation",
    personaRole: "Owner",
    personaPlan: "Team",
    personaContext: "Pilote l'espace de travail, invite les membres et suit la facturation.",
    surfaces: [
      {
        title: "Connexion organisation",
        summary: "Point d'entrée sécurisé vers l'espace de l'organisation.",
        status: "ghost",
        externalEntry: true,
        edgeTrigger: "Ouvrir l'espace",
      },
      {
        title: "Tableau de bord",
        summary: "Vue synthétique des indicateurs et accès rapides de l'équipe.",
        status: "ghost",
        edgeTrigger: "Gérer l'équipe",
        usePrimaryObject: true,
      },
      {
        title: "Paramètres équipe",
        summary: "Invitation des collaborateurs et attribution des rôles.",
        status: "sandbox",
        edgeTrigger: "Consulter l'abonnement",
        usePrimaryObject: true,
      },
      {
        title: "Facturation & plan",
        summary: "Suivi du plan actif, factures et transitions d'abonnement.",
        status: "sandbox",
        usePrimaryObject: true,
      },
    ],
    objects: [
      {
        name: "Organisation",
        description: "Locataire racine isolant les utilisateurs, règles et ressources.",
        tableName: "organizations",
        fields: [
          { name: "name", field_type: "text", required: true, notes: "Nom affiché de l'espace" },
          { name: "slug", field_type: "text", required: true, notes: "Identifiant d'URL unique" },
        ],
      },
      {
        name: "Abonnement",
        description: "Contrat commercial régissant l'accès aux fonctionnalités de l'organisation.",
        tableName: "subscriptions",
        fields: [
          { name: "plan_code", field_type: "text", required: true, notes: "starter | team | scale" },
          { name: "status", field_type: "text", required: true, notes: "Synchronisé avec le cycle de vie" },
        ],
        lifecycle: {
          initial_state: "trial",
          states: ["trial", "active", "past_due", "canceled"],
          terminal_states: ["canceled"],
          transitions: [
            {
              from: "trial",
              to: "active",
              trigger: "Activer un moyen de paiement",
              allowed_roles: ["Owner"],
              rule_codes: [],
              side_effects: ["Débloquer les quotas du plan"],
            },
            {
              from: "active",
              to: "past_due",
              trigger: "Échec de prélèvement",
              allowed_roles: ["system"],
              rule_codes: [],
              side_effects: ["Notifier l'administrateur"],
            },
            {
              from: "past_due",
              to: "active",
              trigger: "Régulariser la facture",
              allowed_roles: ["Owner"],
              rule_codes: [],
              side_effects: ["Lever la bannière d'alerte"],
            },
            {
              from: "active",
              to: "canceled",
              trigger: "Résilier l'abonnement",
              allowed_roles: ["Owner"],
              rule_codes: [],
              side_effects: ["Planifier la fin d'accès"],
            },
          ],
        },
      },
    ],
  },
  {
    id: "ecommerce",
    label: "E-commerce",
    tagline: "Catalogue, fiche produit, panier et cycle complet de commande.",
    zone: "boutique",
    decisionTitle: "Parcours d'achat en 4 étapes sans compte obligatoire",
    decisionStatement:
      "Le client peut parcourir le catalogue, composer son panier et valider sa commande avant de créer un compte.",
    decisionRationale:
      "Archétype Day-0 E-commerce structuré autour de la conversion et du suivi de commande.",
    personaName: "Client acheteur",
    personaRole: "Customer",
    personaPlan: "Public",
    personaContext: "Compare les produits, valide le paiement et suit la livraison.",
    surfaces: [
      {
        title: "Catalogue produits",
        summary: "Liste filtrable des articles disponibles à la vente.",
        status: "ghost",
        externalEntry: true,
        edgeTrigger: "Ouvrir une fiche",
      },
      {
        title: "Fiche produit",
        summary: "Détail, prix, disponibilité et ajout au panier.",
        status: "ghost",
        edgeTrigger: "Aller au panier",
        usePrimaryObject: true,
      },
      {
        title: "Panier & checkout",
        summary: "Récapitulatif des lignes, adresse et confirmation de paiement.",
        status: "sandbox",
        edgeTrigger: "Confirmer la commande",
        usePrimaryObject: true,
      },
      {
        title: "Confirmation commande",
        summary: "Reçu de paiement et lien de suivi d'expédition.",
        status: "sandbox",
        usePrimaryObject: true,
      },
    ],
    objects: [
      {
        name: "Produit",
        description: "Article vendable avec tarif, stock et statut de publication.",
        tableName: "products",
        fields: [
          { name: "title", field_type: "text", required: true, notes: "Nom commercial" },
          { name: "price_cents", field_type: "integer", required: true, notes: "Prix TTC en centimes" },
        ],
      },
      {
        name: "Commande",
        description: "Transaction client suivie du brouillon jusqu'à la livraison ou au remboursement.",
        tableName: "orders",
        fields: [
          { name: "total_cents", field_type: "integer", required: true, notes: "Montant total figé" },
          { name: "status", field_type: "text", required: true, notes: "État courant du cycle de vie" },
        ],
        lifecycle: {
          initial_state: "draft",
          states: ["draft", "paid", "shipped", "delivered", "refunded"],
          terminal_states: ["delivered", "refunded"],
          transitions: [
            {
              from: "draft",
              to: "paid",
              trigger: "Valider le paiement",
              allowed_roles: ["Customer", "system"],
              rule_codes: [],
              side_effects: ["Réserver le stock", "Envoyer le reçu"],
            },
            {
              from: "paid",
              to: "shipped",
              trigger: "Expédier le colis",
              allowed_roles: ["Operator"],
              rule_codes: [],
              side_effects: ["Transmettre le numéro de suivi"],
            },
            {
              from: "shipped",
              to: "delivered",
              trigger: "Confirmer la réception",
              allowed_roles: ["system"],
              rule_codes: [],
              side_effects: ["Clôturer la commande"],
            },
            {
              from: "paid",
              to: "refunded",
              trigger: "Rembourser la commande",
              allowed_roles: ["Operator"],
              rule_codes: [],
              side_effects: ["Restaurer le stock"],
            },
          ],
        },
      },
    ],
  },
  {
    id: "internal-tool",
    label: "Outil interne",
    tagline: "File opérationnelle, instruction de dossier et circuit de validation.",
    zone: "operations",
    decisionTitle: "Traçabilité complète de chaque décision opérationnelle",
    decisionStatement:
      "Toute transition de dossier enregistre l'opérateur, l'horodatage et la justification.",
    decisionRationale:
      "Archétype Day-0 Outil interne axé sur le traitement rapide et sans erreur.",
    personaName: "Opérateur interne",
    personaRole: "Operator",
    personaPlan: "Interne",
    personaContext: "Traite la file quotidienne, instruit les pièces et escalade les cas douteux.",
    surfaces: [
      {
        title: "File de traitement",
        summary: "Priorisation des dossiers ouverts et filtres par statut.",
        status: "ghost",
        externalEntry: true,
        edgeTrigger: "Ouvrir un dossier",
        usePrimaryObject: true,
      },
      {
        title: "Détail du dossier",
        summary: "Pièces jointes, historique des actions et formulaire d'instruction.",
        status: "ghost",
        edgeTrigger: "Soumettre à validation",
        usePrimaryObject: true,
      },
      {
        title: "Validation superviseur",
        summary: "Double vérification des cas à fort impact avant clôture.",
        status: "sandbox",
        usePrimaryObject: true,
      },
    ],
    objects: [
      {
        name: "Dossier",
        description: "Unité de travail suivie de sa réception jusqu'à sa décision finale.",
        tableName: "cases",
        fields: [
          { name: "reference", field_type: "text", required: true, notes: "Numéro interne unique" },
          { name: "priority", field_type: "text", required: true, notes: "low | normal | urgent" },
        ],
        lifecycle: {
          initial_state: "open",
          states: ["open", "in_review", "approved", "rejected"],
          terminal_states: ["approved", "rejected"],
          transitions: [
            {
              from: "open",
              to: "in_review",
              trigger: "Prendre en charge le dossier",
              allowed_roles: ["Operator"],
              rule_codes: [],
              side_effects: ["Assigner l'opérateur actif"],
            },
            {
              from: "in_review",
              to: "approved",
              trigger: "Approuver la demande",
              allowed_roles: ["Supervisor"],
              rule_codes: [],
              side_effects: ["Clôturer et archiver la décision"],
            },
            {
              from: "in_review",
              to: "rejected",
              trigger: "Refuser avec motif",
              allowed_roles: ["Supervisor"],
              rule_codes: [],
              side_effects: ["Enregistrer la justification"],
            },
          ],
        },
      },
    ],
  },
  {
    id: "marketplace",
    label: "Marketplace",
    tagline: "Annonces multi-vendeurs, mise en relation et séquestre transactionnel.",
    zone: "marketplace",
    decisionTitle: "Paiement séquestré jusqu'à validation de la prestation",
    decisionStatement:
      "Les fonds d'une transaction ne sont versés au vendeur qu'après confirmation de bonne exécution.",
    decisionRationale:
      "Archétype Day-0 Marketplace couvrant publication, achat et gestion des litiges.",
    personaName: "Vendeur partenaire",
    personaRole: "Seller",
    personaPlan: "Partner",
    personaContext: "Publie des annonces, suit les ventes et vérifie ses versements.",
    surfaces: [
      {
        title: "Explorer les annonces",
        summary: "Découverte des offres vérifiées par catégorie.",
        status: "ghost",
        externalEntry: true,
        edgeTrigger: "Publier une offre",
      },
      {
        title: "Déposer une annonce",
        summary: "Création guidée d'une offre avec tarif et conditions.",
        status: "ghost",
        edgeTrigger: "Voir la transaction",
        usePrimaryObject: true,
      },
      {
        title: "Détail transaction",
        summary: "Statut du séquestre, échanges et signalement éventuel.",
        status: "sandbox",
        edgeTrigger: "Consulter les versements",
        usePrimaryObject: true,
      },
      {
        title: "Suivi versements",
        summary: "Calendrier des paiements libérés vers le compte vendeur.",
        status: "sandbox",
        usePrimaryObject: true,
      },
    ],
    objects: [
      {
        name: "Annonce",
        description: "Offre publiée par un vendeur partenaire sur la place de marché.",
        tableName: "listings",
        fields: [
          { name: "title", field_type: "text", required: true, notes: "Titre public de l'offre" },
          { name: "price_cents", field_type: "integer", required: true, notes: "Tarif unitaire" },
        ],
      },
      {
        name: "Transaction",
        description: "Accord acheteur/vendeur sécurisé par un cycle de séquestre.",
        tableName: "transactions",
        fields: [
          { name: "amount_cents", field_type: "integer", required: true, notes: "Montant brut séquestré" },
          { name: "status", field_type: "text", required: true, notes: "État courant du séquestre" },
        ],
        lifecycle: {
          initial_state: "pending",
          states: ["pending", "escrowed", "completed", "disputed"],
          terminal_states: ["completed"],
          transitions: [
            {
              from: "pending",
              to: "escrowed",
              trigger: "Encaisser sous séquestre",
              allowed_roles: ["Buyer", "system"],
              rule_codes: [],
              side_effects: ["Notifier le vendeur"],
            },
            {
              from: "escrowed",
              to: "completed",
              trigger: "Libérer les fonds",
              allowed_roles: ["Buyer", "system"],
              rule_codes: [],
              side_effects: ["Planifier le virement vendeur"],
            },
            {
              from: "escrowed",
              to: "disputed",
              trigger: "Ouvrir un litige",
              allowed_roles: ["Buyer", "Seller"],
              rule_codes: [],
              side_effects: ["Geler le versement"],
            },
          ],
        },
      },
    ],
  },
];

const GRILL_STEPS = [
  {
    key: "promise",
    label: "Promesse produit",
    hint: "Quel problème concret le produit résout-il en une phrase ?",
  },
  {
    key: "user",
    label: "Utilisateur principal",
    hint: "Qui ouvre cet écran en premier au quotidien ?",
  },
  {
    key: "surface",
    label: "Premier écran clé",
    hint: "Nom de la première Surface à cartographier (ex. Liste des devis).",
  },
  {
    key: "edge",
    label: "État limite critique",
    hint: "Que doit voir l'utilisateur si les données sont vides ou en erreur ?",
  },
  {
    key: "rule",
    label: "Règle fondatrice",
    hint: "Une décision non négociable pour garder le produit cohérent.",
  },
] as const;

export function WelcomeView() {
  const createDecision = useStudioStore((s) => s.createDecision);
  const createPersona = useStudioStore((s) => s.createPersona);
  const createSurface = useStudioStore((s) => s.createSurface);
  const createObject = useStudioStore((s) => s.createObject);
  const updateNodePosition = useStudioStore((s) => s.updateNodePosition);
  const runScan = useStudioStore((s) => s.runScan);
  const lastScanResult = useStudioStore((s) => s.lastScanResult);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
  const setToast = useStudioStore((s) => s.setToast);

  const [step, setStep] = useState(0);
  const [answers, setAnswers] = useState<Record<string, string>>({
    promise: "",
    user: "",
    surface: "",
    edge: "",
    rule: "",
  });
  const [submitting, setSubmitting] = useState(false);
  const [generatingStarter, setGeneratingStarter] = useState(false);
  const [generatingArchetypeId, setGeneratingArchetypeId] = useState<string | null>(null);

  const current = GRILL_STEPS[step];

  async function handleGenerateArchetype(archetype: DayZeroArchetype) {
    setGeneratingArchetypeId(archetype.id);
    try {
      const now = new Date().toISOString();
      const decision = await createDecision({
        id: generateUlidId("dec"),
        code: "DEC-001",
        title: archetype.decisionTitle,
        status: "active",
        statement: archetype.decisionStatement,
        rationale: archetype.decisionRationale,
        alternatives_rejected: [],
        depends_on: [],
        origin: "human",
        reviewed_by: "human",
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
        validated_refs: {},
      });

      const validated = { [decision.id]: decision.rev_hash };
      const createdObjects = [];
      for (const obj of archetype.objects) {
        const created = await createObject({
          id: generateUlidId("obj"),
          name: obj.name,
          description: obj.description,
          table_name: obj.tableName,
          rls_enabled: false,
          created_at: now,
          updated_at: now,
          rev_hash: "00000000",
          endpoints: [],
          fields: obj.fields,
          raw_policies: [],
          endpoint_audits: [],
          rls_matrix: {},
          validated_refs: validated,
          ...(obj.lifecycle ? { lifecycle: obj.lifecycle } : {}),
        });
        createdObjects.push(created);
      }

      const objectIds = createdObjects.map((o) => o.id);
      const surfaceIds = archetype.surfaces.map(() => generateUlidId("surf"));
      const baseStates = {
        normal: "draft" as const,
        empty: "missing" as const,
        loading: "missing" as const,
        error: "missing" as const,
        unauthorized: "missing" as const,
      };

      const createdSurfaces = [];
      for (let i = archetype.surfaces.length - 1; i >= 0; i -= 1) {
        const spec = archetype.surfaces[i];
        const nextId = surfaceIds[i + 1];
        const surf = await createSurface({
          id: surfaceIds[i],
          title: spec.title,
          summary: spec.summary,
          kind: "page",
          fidelity: "intention",
          status: spec.status,
          zone: archetype.zone,
          external_entry: Boolean(spec.externalEntry),
          object_refs: spec.usePrimaryObject ? objectIds : [],
          direct_object_refs: spec.usePrimaryObject ? objectIds : [],
          states: baseStates,
          edges:
            nextId && spec.edgeTrigger
              ? [
                  {
                    target_id: nextId,
                    kind: "navigation",
                    trigger: spec.edgeTrigger,
                    from_state: "normal",
                    to_state: "normal",
                    preserves_context: false,
                  },
                ]
              : [],
          signals: [],
          dom_probe_findings: [],
          validated_refs: validated,
          created_at: now,
          updated_at: now,
          rev_hash: "00000000",
        });
        createdSurfaces.unshift(surf);
      }

      const surfaceAccess: Record<string, "allowed"> = {};
      for (const s of createdSurfaces) {
        surfaceAccess[s.id] = "allowed";
      }

      await createPersona({
        id: generateUlidId("pers"),
        name: archetype.personaName,
        role: archetype.personaRole,
        plan: archetype.personaPlan,
        context: archetype.personaContext,
        frequency: "daily",
        tech_comfort: "medium",
        error_cost: "medium",
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
        surface_access: surfaceAccess,
        validated_refs: validated,
      });

      for (let i = 0; i < createdSurfaces.length; i += 1) {
        await updateNodePosition(createdSurfaces[i].id, 80 + i * 360, 140);
      }

      setToast(
        `Archétype « ${archetype.label} » généré (DEC-001, 1 persona, ${createdSurfaces.length} surfaces, ${createdObjects.length} objet${createdObjects.length > 1 ? "s" : ""}).`,
      );
      setActiveTab("canvas");
    } finally {
      setGeneratingArchetypeId(null);
    }
  }

  async function handleGenerateStarterFlow() {
    setGeneratingStarter(true);
    try {
      const now = new Date().toISOString();
      const decision = await createDecision({
        id: generateUlidId("dec"),
        code: "DEC-001",
        title: answers.promise.trim() || "Parcours initial en 3 étapes",
        status: "active",
        statement:
          answers.rule.trim() ||
          answers.promise.trim() ||
          "Guider l'utilisateur de l'entrée vers la liste puis le détail.",
        rationale:
          "Généré depuis l'onboarding Day-0 (3 écrans reliés gauche → droite).",
        alternatives_rejected: [],
        depends_on: [],
        origin: "human",
        reviewed_by: "human",
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
        validated_refs: {},
      });

      const entryId = generateUlidId("surf");
      const listId = generateUlidId("surf");
      const detailId = generateUlidId("surf");
      const validated = { [decision.id]: decision.rev_hash };

      const baseStates = {
        normal: "draft" as const,
        empty: "missing" as const,
        loading: "missing" as const,
        error: "missing" as const,
        unauthorized: "missing" as const,
      };

      const detail = await createSurface({
        id: detailId,
        title: "Détail",
        summary: "Vue détaillée d'un élément sélectionné depuis la liste.",
        kind: "page",
        fidelity: "intention",
        status: "ghost",
        zone: "parcours-initial",
        external_entry: false,
        object_refs: [],
        direct_object_refs: [],
        states: baseStates,
        edges: [],
        signals: [],
        dom_probe_findings: [],
        validated_refs: validated,
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
      });

      const list = await createSurface({
        id: listId,
        title: "Liste",
        summary: "Vue principale listant les éléments à parcourir et filtrer.",
        kind: "page",
        fidelity: "intention",
        status: "ghost",
        zone: "parcours-initial",
        external_entry: false,
        object_refs: [],
        direct_object_refs: [],
        states: baseStates,
        edges: [
          {
            target_id: detail.id,
            kind: "navigation",
            trigger: "Ouvrir un élément",
            from_state: "normal",
            to_state: "normal",
            preserves_context: false,
          },
        ],
        signals: [],
        dom_probe_findings: [],
        validated_refs: validated,
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
      });

      const entry = await createSurface({
        id: entryId,
        title: "Entrée",
        summary:
          answers.promise.trim() ||
          "Point d'entrée guidant l'utilisateur vers la liste principale.",
        kind: "page",
        fidelity: "intention",
        status: "ghost",
        zone: "parcours-initial",
        external_entry: true,
        object_refs: [],
        direct_object_refs: [],
        states: baseStates,
        edges: [
          {
            target_id: list.id,
            kind: "navigation",
            trigger: "Accéder à la liste",
            from_state: "normal",
            to_state: "normal",
            preserves_context: false,
          },
        ],
        signals: [],
        dom_probe_findings: [],
        validated_refs: validated,
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
      });

      await createPersona({
        id: generateUlidId("pers"),
        name: answers.user.trim() || "Utilisateur principal",
        role: "Membre",
        plan: "Standard",
        context: "Parcours quotidien depuis l'écran d'entrée jusqu'au détail.",
        frequency: "daily",
        tech_comfort: "medium",
        error_cost: "medium",
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
        surface_access: {
          [entry.id]: "allowed",
          [list.id]: "allowed",
          [detail.id]: "allowed",
        },
        validated_refs: validated,
      });

      await updateNodePosition(entry.id, 80, 140);
      await updateNodePosition(list.id, 440, 140);
      await updateNodePosition(detail.id, 800, 140);

      setToast("Parcours initial généré (DEC-001, 1 persona, 3 écrans reliés).");
      setActiveTab("canvas");
    } finally {
      setGeneratingStarter(false);
    }
  }

  async function handleFinishGrill(e: React.FormEvent) {
    e.preventDefault();
    if (step < GRILL_STEPS.length - 1) {
      setStep(step + 1);
      return;
    }
    setSubmitting(true);
    try {
      const now = new Date().toISOString();
      const decision = await createDecision({
        id: generateUlidId("dec"),
        code: "DEC-001",
        title: answers.promise.trim() || "Décision fondatrice",
        status: "active",
        statement:
          answers.rule.trim() || answers.promise.trim() || "Garder le flux calme et lisible.",
        rationale: answers.user.trim()
          ? `Conçu pour ${answers.user.trim()}. État limite clé : ${answers.edge.trim() || "à préciser"}.`
          : "Issu du cadrage initial 5 cartes.",
        alternatives_rejected: [],
        depends_on: [],
        origin: "human",
        reviewed_by: "human",
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
        validated_refs: {},
      });

      await createSurface({
        id: generateUlidId("surf"),
        title: answers.surface.trim() || "Écran principal",
        summary: answers.promise.trim() || "Première Surface créée depuis le Grill initial.",
        kind: "page",
        fidelity: "intention",
        status: "ghost",
        external_entry: false,
        object_refs: [],
        direct_object_refs: [],
        states: {
          normal: "draft",
          empty: answers.edge.trim() ? "draft" : "missing",
          loading: "missing",
          error: "missing",
          unauthorized: "missing",
        },
        edges: [],
        signals: [],
        dom_probe_findings: [],
        validated_refs: { [decision.id]: decision.rev_hash },
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
      });
      setActiveTab("canvas");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="mx-auto flex max-w-5xl flex-col gap-8 px-6 py-12">
      <div className="max-w-2xl">
        <Chip tone="brand" dot>
          Studio Local · Vérité Produit
        </Chip>
        <h1 className="font-display text-balance mt-3 text-[32px] font-semibold leading-[40px] tracking-[-0.5px]">
          Démarrer votre carte produit
        </h1>
        <p
          className="text-pretty mt-2.5 text-sm leading-relaxed"
          style={{ color: "var(--text-med)" }}
        >
          Deux points d&apos;entrée calmes : cadrer une feuille blanche en cinq réponses ou
          scanner un dépôt Next.js existant en lecture seule.
        </p>
      </div>

      <div className="grid gap-6 md:grid-cols-2">
        <section className="at-card flex flex-col rounded-[20px] p-7">
          <div className="flex items-start gap-3.5">
            <FeatureIcon tone="brand">
              <Compass className="h-5 w-5" />
            </FeatureIcon>
            <div>
              <h2 className="font-display text-base font-semibold tracking-[-0.01em]">
                Feuille blanche — Grill 5 cartes
              </h2>
              <p className="mt-0.5 text-xs" style={{ color: "var(--text-med)" }}>
                Déterministe, local et sans appel IA.
              </p>
            </div>
          </div>

          <div className="mt-5 flex items-center gap-2" aria-label="Progression du Grill">
            <div className="flex flex-1 gap-1.5">
              {GRILL_STEPS.map((gs, idx) => {
                const active = idx === step;
                const done = idx < step || answers[gs.key].trim().length > 0;
                return (
                  <button
                    key={gs.key}
                    type="button"
                    onClick={() => setStep(idx)}
                    aria-label={`Aller à l'étape ${idx + 1} : ${gs.label}`}
                    aria-current={active ? "step" : undefined}
                    className="h-2 flex-1 rounded-full transition-colors"
                    style={{
                      backgroundColor: active
                        ? "var(--p-brand-500)"
                        : done
                          ? "var(--brand-border)"
                          : "var(--surface-s3)",
                    }}
                  />
                );
              })}
            </div>
            <span
              className="tabular-nums font-mono-code text-[11px] font-medium"
              style={{ color: "var(--text-med)" }}
            >
              {step + 1}/5
            </span>
          </div>

          <form
            onSubmit={(e) => void handleFinishGrill(e)}
            className="mt-5 flex flex-1 flex-col gap-4"
          >
            <div>
              <label
                htmlFor={`grill-${current.key}`}
                className="block text-sm font-semibold"
                style={{ color: "var(--text-high)" }}
              >
                {step + 1}/5 — {current.label}
              </label>
              <p
                id={`grill-hint-${current.key}`}
                className="text-pretty mt-1 text-xs leading-relaxed"
                style={{ color: "var(--text-med)" }}
              >
                {current.hint}
              </p>
              <textarea
                id={`grill-${current.key}`}
                aria-describedby={`grill-hint-${current.key}`}
                rows={4}
                value={answers[current.key]}
                onChange={(e) =>
                  setAnswers((prev) => ({ ...prev, [current.key]: e.target.value }))
                }
                placeholder="Votre réponse concise..."
                className="at-input mt-3 w-full px-3.5 py-2.5 text-sm leading-relaxed"
              />
            </div>

            <div className="mt-auto flex items-center justify-between pt-2">
              <Button
                variant="secondary"
                size="sm"
                disabled={step === 0}
                onClick={() => setStep((s) => Math.max(0, s - 1))}
              >
                <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Précédent</span>
              </Button>
              <Button type="submit" variant="primary" size="sm" disabled={submitting}>
                <span>
                  {step === GRILL_STEPS.length - 1
                    ? submitting
                      ? "Création..."
                      : "Créer DEC-001 et la Surface"
                    : "Carte suivante"}
                </span>
                {step < GRILL_STEPS.length - 1 && (
                  <ArrowRight className="h-3.5 w-3.5" aria-hidden="true" />
                )}
              </Button>
            </div>
          </form>
        </section>

        <section className="at-card flex flex-col rounded-[20px] p-7">
          <div className="flex items-start gap-3.5">
            <FeatureIcon tone="success">
              <ScanSearch className="h-5 w-5" />
            </FeatureIcon>
            <div>
              <h2 className="font-display text-base font-semibold tracking-[-0.01em]">
                Scanner un projet Next.js
              </h2>
              <p className="mt-0.5 text-xs" style={{ color: "var(--text-med)" }}>
                Découverte statique de l&apos;architecture existante.
              </p>
            </div>
          </div>

          <div className="mt-5 flex flex-wrap gap-1.5">
            <Chip tone="neutral">App Router</Chip>
            <Chip tone="neutral">AST lecture seule</Chip>
            <Chip tone="success">Zéro exécution</Chip>
          </div>

          <p
            className="text-pretty mt-4 text-xs leading-relaxed"
            style={{ color: "var(--text-med)" }}
          >
            Analyse statique en lecture seule (routes,{" "}
            <code className="font-mono-code">loading.tsx</code>,{" "}
            <code className="font-mono-code">error.tsx</code>, liens{" "}
            <code className="font-mono-code">&lt;Link&gt;</code> et{" "}
            <code className="font-mono-code">router.push</code>). Aucun script n&apos;est
            exécuté.
          </p>

          <div className="mt-6 flex flex-1 flex-col gap-4">
            <Button
              variant="success"
              size="md"
              onClick={() => void runScan()}
              className="self-start"
            >
              <ScanSearch className="h-4 w-4" aria-hidden="true" />
              <span>Lancer le scan (lecture seule)</span>
            </Button>

            {lastScanResult && (
              <InfoNote
                tone="success"
                icon={<CheckCircle2 className="h-4 w-4" />}
                title={
                  <span className="tabular-nums">
                    {lastScanResult.scan.surfaces.length} route(s) détectée(s)
                  </span>
                }
              >
                <p className="tabular-nums text-xs" style={{ color: "var(--text-med)" }}>
                  {lastScanResult.scan.scanned_files} fichier(s) analysé(s),{" "}
                  {lastScanResult.scan.warnings.length} avertissement(s).
                </p>
                <p className="mt-2 text-xs" style={{ color: "var(--text-med)" }}>
                  Exécutez la commande suivante pour écrire les fiches dans{" "}
                  <code className="font-mono-code">.routeloom/surfaces/</code> :
                </p>
                <pre
                  className="font-mono-code mt-1.5 overflow-x-auto rounded-[8px] border px-3 py-2 text-[11px]"
                  style={{
                    backgroundColor: "var(--surface-s0)",
                    borderColor: "var(--outline-med)",
                    color: "var(--text-high)",
                  }}
                >
                  routeloom scan --apply
                </pre>
              </InfoNote>
            )}
          </div>
        </section>
      </div>

      <section className="space-y-3" aria-label="Archétypes Day-0">
        <div className="flex flex-wrap items-baseline justify-between gap-2">
          <div>
            <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-high)" }}>
              Archétypes Day-0 (opt-in)
            </h2>
            <p className="mt-0.5 text-xs" style={{ color: "var(--text-med)" }}>
              Génère en 1 clic une décision, un persona, des écrans Ghost / Sandbox reliés et des
              objets métier avec cycle de vie.
            </p>
          </div>
          <Chip tone="neutral" className="px-2 py-0.5 text-[10px]">
            4 modèles prêts
          </Chip>
        </div>

        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
          {DAY_ZERO_ARCHETYPES.map((arch) => {
            const Icon = ARCHETYPE_ICONS[arch.id];
            const isBusy = generatingArchetypeId === arch.id;
            const disabled =
              generatingArchetypeId !== null || generatingStarter || submitting;
            return (
              <article
                key={arch.id}
                className="at-card flex flex-col justify-between gap-3 rounded-[14px] p-4"
              >
                <div className="space-y-2">
                  <div className="flex items-center gap-2">
                    <FeatureIcon tone="brand" size="sm">
                      <Icon className="h-4 w-4" />
                    </FeatureIcon>
                    <h3
                      className="font-display text-xs font-semibold leading-snug"
                      style={{ color: "var(--text-high)" }}
                    >
                      {arch.label}
                    </h3>
                  </div>
                  <p
                    className="text-pretty text-[11px] leading-relaxed"
                    style={{ color: "var(--text-med)" }}
                  >
                    {arch.tagline}
                  </p>
                  <div className="flex flex-wrap gap-1 pt-0.5">
                    <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                      {arch.surfaces.length} écrans
                    </Chip>
                    <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">
                      {arch.objects.length} objet{arch.objects.length > 1 ? "s" : ""}
                    </Chip>
                  </div>
                </div>
                <Button
                  variant="secondary"
                  size="xs"
                  disabled={disabled}
                  onClick={() => void handleGenerateArchetype(arch)}
                  className="w-full justify-center"
                >
                  <span>{isBusy ? "Génération..." : `Utiliser ${arch.label}`}</span>
                </Button>
              </article>
            );
          })}
        </div>
      </section>

      <section
        className="at-card flex flex-wrap items-center justify-between gap-4 rounded-[16px] p-5"
        aria-label="Parcours initial rapide"
      >
        <div className="min-w-0 space-y-1">
          <div className="flex items-center gap-2">
            <Sparkles className="h-4 w-4 shrink-0" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
            <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-high)" }}>
              Démarrage instantané Day-0
            </h2>
          </div>
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            Crée <code className="font-mono-code">DEC-001</code>, 1 persona et 3 écrans reliés (
            <span className="font-medium">Entrée → Liste → Détail</span>) disposés de gauche à
            droite sur le Canvas.
          </p>
        </div>
        <Button
          variant="secondary"
          size="sm"
          disabled={generatingStarter || submitting || generatingArchetypeId !== null}
          onClick={() => void handleGenerateStarterFlow()}
        >
          <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
          <span>
            {generatingStarter
              ? "Génération..."
              : "Générer un parcours initial (3 écrans reliés)"}
          </span>
        </Button>
      </section>

      <aside
        aria-label="Escape hatch CLI et TOML"
        className="flex flex-wrap items-center justify-between gap-3 rounded-[12px] border px-4 py-3 text-xs"
        style={{
          backgroundColor: "var(--surface-s1)",
          borderColor: "var(--outline-low)",
          color: "var(--text-med)",
        }}
      >
        <div className="flex items-center gap-2">
          <Terminal className="h-3.5 w-3.5 shrink-0" style={{ color: "var(--text-low)" }} aria-hidden="true" />
          <span className="font-medium" style={{ color: "var(--text-high)" }}>
            Escape hatch CLI / TOML
          </span>
          <span className="hidden sm:inline">— tout reste versionné en fichiers lisibles dans</span>
          <code className="font-mono-code text-[11px]" style={{ color: "var(--text-high)" }}>
            .routeloom/
          </code>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <code
            className="font-mono-code rounded-[6px] border px-2 py-0.5 text-[11px]"
            style={{
              backgroundColor: "var(--surface-s0)",
              borderColor: "var(--outline-med)",
              color: "var(--text-high)",
            }}
          >
            routeloom init
          </code>
          <code
            className="font-mono-code rounded-[6px] border px-2 py-0.5 text-[11px]"
            style={{
              backgroundColor: "var(--surface-s0)",
              borderColor: "var(--outline-med)",
              color: "var(--text-high)",
            }}
          >
            routeloom scan --apply
          </code>
        </div>
      </aside>
    </div>
  );
}
