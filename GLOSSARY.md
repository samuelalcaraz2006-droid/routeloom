# RouteLoom

Atelier de conception produit et d'ergonomie SaaS en canvas 2D qui relie le questionnement fondamental, les parcours visuels, les décisions officielles et le passage à la réalisation.

## Langage

**Arbre de Décisions** :
Graphe persistant et réversible des questions de conception produit et des choix tranchés par l'utilisateur.
_Éviter_ : Chat de cadrage, fil de discussion, historique de prompts

**Décision** :
Choix produit, ergonomique ou architectural identifié de manière unique, actif ou remplacé, qui fait autorité sur l'ensemble du projet.
_Éviter_ : Note, règle éparse, consigne

**À réconcilier** :
Statut attribué automatiquement à tout élément (surface, scénario, spécification ou ticket) qui dépend d'une décision modifiée ou remplacée, tant qu'il n'a pas été revu et revalidé.
_Éviter_ : Désynchronisé, cassé, obsolète

**Proposition** :
Suggestion structurée émise par un agent (cas d'usage manquant, amélioration ergonomique, surface fantôme ou brouillon de spécification) maintenue en quarantaine jusqu'à validation humaine explicite.
_Éviter_ : Édition directe, commentaire IA

**Pack de contexte** :
Sous-ensemble ciblé de la vérité active du projet (surface visée, voisinage direct, règles métier, extrait du Contrat Design System et décisions actives, sans aucun élément remplacé) assemblé pour guider un agent avec précision et sans bruit.
_Éviter_ : Export complet, documentation globale

**Surface** :
Contenant d'interaction complet représenté sur le canvas (page, tiroir latéral, modale, commande globale ou point de contact hors-app), affichable en vue compacte ou dépliée pour montrer et relier directement ses états (normal, vide, chargement, erreur, non autorisé).
_Éviter_ : Écran isolé, vue partielle

**Surface fantôme** :
Écran, tiroir, modale ou point d'interaction conceptuel posé sur le canvas avant son existence dans le produit codé.
_Éviter_ : Maquette vide, placeholder, écran fictif

**Surface hors-app** :
Surface de contact située en dehors des écrans principaux de l'application (email transactionnel, notification, étape d'onboarding ou événement de facturation), reliée au parcours global de façon progressive.
_Éviter_ : Annexe, notification isolée

**Fidélité progressive** :
Progression d'une surface en quatre paliers explicites — Intention, Wireframe (blocs schématiques), Maquette vivante, Livrée — permettant de valider le contenu et les parcours avant d'investir dans la réalisation détaillée.
_Éviter_ : Maquettage direct, refonte totale

**Wireframe sémantique** :
Esquisse basse fidélité d'une surface composée de blocs structurels nommés (en-tête, filtres, tableau, tiroir, action principale) permettant de valider le contenu et l'ergonomie avant de coder l'interface, complétable par des croquis externes en tant qu'Assets.
_Éviter_ : Dessin libre, maquette haute fidélité

**Persona** :
Profil d'utilisateur réel caractérisé par son rôle, son plan et son contexte d'usage concret (fréquence, niveau d'interruption, aisance numérique, coût d'une erreur) servant à évaluer les parcours et l'ergonomie.
_Éviter_ : Utilisateur générique, simple rôle technique

**Scénario d'usage** :
Enchaînement ordonné d'étapes vécues par un persona à travers une ou plusieurs surfaces (y compris hors-app), rejouable dès le stade d'intention pour détecter les frictions et optimiser le parcours avant réalisation.
_Éviter_ : Simple user story isolée, flux technique

**Matrice des trous** :
Vue transversale croisant les surfaces et les objets métier avec les rôles et les états critiques afin de révéler immédiatement les cas non couverts.
_Éviter_ : Tableau d'audit, checklist générale

**Grille d'empathie** :
Ensemble de critères ergonomiques humains adaptés au contexte d'usage du persona et à l'archétype de la surface (éditeur métier, dashboard, liste, validation), complétés au cas par cas pour challenger l'utilisabilité au-delà d'une simple navigation technique.
_Éviter_ : Checklist générique, audit visuel

**Passe Sécurité Fonctionnelle** :
Vérification systématique des risques métier sur chaque surface et objet métier (isolation entre comptes clients, contrôle des actions sensibles, entrées à risque) dont les exigences sont compilées en critères d'acceptation obligatoires.
_Éviter_ : Audit sécurité tardif, pentest uniquement

**Direction Artistique** :
Espace d'exploration visuelle (ambiance, moodboard, pistes de couleurs et références) conçu en continuité directe avec le Contrat Design System vers lequel les choix retenus sont promus.
_Éviter_ : Moodboard isolé, dossier d'images

**Contrat Design System** :
Référentiel centralisé des tokens visuels et des règles de patterns ergonomiques qui s'impose aux écrans et aux agents.
_Éviter_ : Charte graphique statique, feuille de style

**Asset** :
Élément visuel, média, modèle ou brique externe importé et attaché à une surface, à la Direction Artistique ou au Contrat Design System, en conservant sa provenance et sa référence source.
_Éviter_ : Pièce jointe brute, fichier orphelin

**Objet métier** :
Entité centrale manipulée par le produit (ex. Facture, Projet, Membre) portant ses attributs, ses règles d'accès et ses règles métier.
_Éviter_ : Table brute, simple champ

**Règle métier** :
Contrainte fonctionnelle unique identifiée par un code, rattachée à un objet métier, formulée de manière testable et référencée en badge sur les surfaces concernées sans jamais être dupliquée.
_Éviter_ : Note de page, commentaire fonctionnel

**Profil de preview** :
Identité de test prédéfinie (rôle, plan ou jeu de données) permettant de visualiser une surface dans des conditions réalistes sans intervention d'un agent.
_Éviter_ : Compte de prod, identifiant partagé

**Rails** :
Parcours de conception progressif et non-bloquant qui met en évidence les zones incomplètes ou contradictoires sans imposer un ordre rigide de travail.
_Éviter_ : Wizard obligatoire, workflow figé
