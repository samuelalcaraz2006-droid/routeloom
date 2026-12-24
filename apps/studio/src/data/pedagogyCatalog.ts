export type PedagogyKey =
  | "rls"
  | "service_role"
  | "api_auth"
  | "states"
  | "cognitive_overload"
  | "e2e"
  | "sandbox"
  | "lifecycle"
  | "destructive_sql";

export interface PedagogyEntry {
  key: PedagogyKey;
  title: string;
  shortLabel: string;
  risk: string;
  example: string;
  actionHint: string;
}

export const PEDAGOGY_CATALOG: Record<PedagogyKey, PedagogyEntry> = {
  rls: {
    key: "rls",
    title: "Isolation des données par ligne (RLS)",
    shortLabel: "RLS",
    risk: "Sans RLS actif, un utilisateur connecté peut lire ou modifier les données d'une autre organisation si une requête oublie un filtre.",
    example:
      "Un client de l'équipe A devine l'identifiant d'une facture de l'équipe B dans l'URL : la base bloque automatiquement l'accès si la règle RLS vérifie l'appartenance.",
    actionHint:
      "Activez RLS sur chaque table métier et vérifiez chaque persona dans la matrice Lecture / Création / Modification / Suppression.",
  },
  service_role: {
    key: "service_role",
    title: "Clé privilégiée serveur (service_role)",
    shortLabel: "service_role",
    risk: "Cette clé contourne toutes les protections RLS. Mal encadrée ou exposée côté client, elle ouvre un accès complet à toute la base.",
    example:
      "Une route d'API qui utilise la clé privilégiée sans vérifier d'abord la session permet à n'importe quel visiteur de déclencher une action administrateur.",
    actionHint:
      "Réservez cette clé aux traitements serveur de confiance, documentez la vérification de rôle préalable et ne l'importez jamais dans un composant client.",
  },
  api_auth: {
    key: "api_auth",
    title: "Contrôle d'authentification API",
    shortLabel: "Auth API",
    risk: "Un endpoint exposé sans vérification explicite de session ou de droit laisse passer des appels directs qui contournent l'interface graphique.",
    example:
      "Masquer un bouton « Supprimer » dans l'écran ne protège pas l'action : si la route API ne revérifie pas le rôle, un appel HTTP direct réussira quand même.",
    actionHint:
      "Ajoutez un garde d'authentification et de permission en tête de chaque route sensible, puis reliez l'endpoint à la fiche de son objet métier.",
  },
  states: {
    key: "states",
    title: "Couverture des 5 états d'écran",
    shortLabel: "5 états",
    risk: "Ne concevoir que l'écran « nominal » crée des bugs visibles dès la première utilisation : page blanche, blocage silencieux ou erreur opaque.",
    example:
      "Un nouvel utilisateur arrive sur une liste vide : sans état vide guidé avec une action claire, il ne comprend pas comment démarrer.",
    actionHint:
      "Définissez explicitement normal, vide, chargement, erreur et accès refusé pour chaque écran critique avant de lancer l'implémentation.",
  },
  cognitive_overload: {
    key: "cognitive_overload",
    title: "Surcharge cognitive d'interface",
    shortLabel: "Charge UX",
    risk: "Trop de blocs prioritaires ou d'actions concurrentes au même niveau diluent l'attention, augmentent les erreurs de saisie et ralentissent les tâches clés.",
    example:
      "Un écran d'édition qui affiche simultanément 12 métriques secondaires, 4 menus latéraux et 5 boutons primaires masque la seule action attendue.",
    actionHint:
      "Limitez la zone P1 à l'objectif principal, déplacez les réglages avancés en P2/P3 ou dans un tiroir contextuel dédié.",
  },
  e2e: {
    key: "e2e",
    title: "Couverture des parcours E2E",
    shortLabel: "E2E",
    risk: "Les tests unitaires ne détectent pas un lien cassé, une redirection en boucle ou une régression entre l'interface et les permissions serveur.",
    example:
      "Après une refonte de navigation, le parcours « créer puis valider un dossier » échoue à la dernière étape sans alerter la compilation.",
    actionHint:
      "Associez au moins un scénario E2E vérifiable à chaque flux critique et contrôlez qu'il couvre un persona autorisé et un cas refusé.",
  },
  sandbox: {
    key: "sandbox",
    title: "Zone Bac à sable (Sandbox)",
    shortLabel: "Sandbox",
    risk: "Mélanger des prototypes non validés avec les écrans de production crée de la confusion sur ce qui est réellement livré et fausse les scores d'audit.",
    example:
      "Vous explorez une nouvelle page de tarification avec un agent : en statut Sandbox, elle reste testable et visible sans polluer le socle actif.",
    actionHint:
      "Itérez librement dans la zone Sandbox, puis utilisez « Promouvoir » uniquement lorsque la sécurité, les états et les règles métier sont validés.",
  },
  lifecycle: {
    key: "lifecycle",
    title: "Cycle de vie métier (machine à états)",
    shortLabel: "Cycle de vie",
    risk: "Sans transitions autorisées explicites, un enregistrement peut sauter une étape obligatoire ou être modifié après clôture définitive.",
    example:
      "Une commande ne doit pas passer directement de « brouillon » à « expédiée » sans paiement validé, ni revenir en « brouillon » après livraison.",
    actionHint:
      "Déclarez l'état initial, les états finaux et chaque transition autorisée avec le rôle habilité et les effets de bord attendus.",
  },
  destructive_sql: {
    key: "destructive_sql",
    title: "Migration SQL destructive (Expand / Contract)",
    shortLabel: "SQL destructif",
    risk: "Supprimer ou renommer brutalement une colonne ou une table peut casser la version encore en ligne et entraîner une perte de données irréversible.",
    example:
      "Un DROP COLUMN exécuté avant le déploiement du code qui cesse de lire cette colonne provoque des erreurs 500 immédiates pour tous les utilisateurs actifs.",
    actionHint:
      "Appliquez le motif Expand / Contract : ajoutez d'abord la nouvelle structure, migrez les lectures/écritures, puis nettoyez dans une migration ultérieure.",
  },
};
