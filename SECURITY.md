# Sécurité & Modèle de Menaces — RouteLoom

RouteLoom est conçu pour être auditable par des équipes d'ingénierie et des RSSI dès le premier jour.

## Engagements de base

- **Zéro télémétrie** : aucun beacon, aucun traceur d'usage, aucun crash-reporter distant.
- **Mode `--offline` / `network_policy = "air-gapped"`** : désactive toute sortie réseau hors loopback au niveau du moteur.
- **Mode `--no-ai`** : fonctionnement complet sans aucun appel LLM (scan, graphe, Décisions, *Blast Radius*, Packs, CI/SARIF).
- **Environnements sensibles** : compatibilité proxys corporate (`HTTPS_PROXY`) et autorités de certification privées via `rustls` (magasin natif OS / `SSL_CERT_FILE`).

---

## Signaler une vulnérabilité

Merci de ne **pas** ouvrir d'issue publique pour une faille de sécurité active. Utilisez une signalisation privée (GitHub Security Advisories dès l'ouverture du dépôt public) en incluant :

1. Description et surface affectée.
2. Étapes de reproduction minimales (ou PoC sans données sensibles).
3. Impact estimé et version / commit concerné.

Nous accusons réception sous 72 h ouvrées et coordonnons un correctif avant publication de l'avis.

---

## Modèle de menaces (Threat Model)

| Surface d'attaque | Menaces identifiées | Garde-fous prévus par conception |
| :--- | :--- | :--- |
| **Serveur & reverse-proxy local `axum` (`127.0.0.1`)** | DNS rebinding, CSRF cross-origin, SSRF (previews / fetch registres), XSS SVG | Écoute strictement loopback ; jeton CSPRNG éphémère (`HttpOnly; SameSite=Strict` + en-tête anti-CSRF) ; validation stricte `Host` + `Origin` + `Sec-Fetch-Site` ; anti-SSRF (résolution DNS pré-connexion, blocage `169.254.169.254` et RFC1918 hors `localhost:<port-dev>` allowlisté, re-validation des redirections, quotas taille/timeout) ; CSP stricte et sanitization SVG. |
| **Profils de preview auth (`ADR-0007`)** | Fuite d'identifiants dans Git, prompts ou MCP ; ciblage accidentel de la prod | Stockage physique **hors dépôt** (`$XDG_DATA_HOME/routeloom/repos/<repo_id>/` + OS `keyring`, fallback chiffré `0600` sur headless/WSL) ; immunité contre `git add -f` ; **zéro accès FS depuis `routeloom mcp`** ; garde-fou dur bloquant tout ciblage hors origines loopback allowlistées. |
| **Scanner statique (`oxc_parser`)** | Path traversal, symlinks sortants, exécution de code cible, DoS AST, lecture `.env` | Canonicalisation + ancrage strict `starts_with(repo_root)`, rejet des symlinks sortants ; denylist hardcodée inamovible (`.env*`, `*.pem`, `*.key`, `.git/`, `.routeloom/local/`) ; limites taille/profondeur/timeout ; **zéro exécution** (jamais d'eval `next.config.*` ni de scripts npm). |
| **Serveur MCP (`ADR-0003`, `0005`, `0011`)** | Prompt injection indirecte (code, tracker, asset), *confused deputy*, flood | Quarantaine imposée par le typage Rust (`ReadOnlyGraph + ProposalWriter + AssetIngestor`, zéro écriture officielle, zéro écriture `TrackerPort`) ; validation JSON Schema + bornes taille/débit ; balisage `untrusted: true` et provenance sur tout contenu externe inclus dans un Pack ; mode `--mcp-mode read-only`. |
| **CLI locaux & clés BYOK/Linear** | Injection shell, fuite de secrets vers un CLI tiers | `Command::new(bin).args(...)` sans jamais invoquer de shell (`sh -c`) ; `env_clear()` + allowlist stricte d'environnement avant exécution de tout CLI externe (`claude`, `codex`, `agy`, etc.) ; clés API en OS `keyring` ou variables d'environnement éphémères. |

## Chaîne logistique (Supply Chain)

Au fur et à mesure de l'arrivée du code applicatif (paliers V0.1 → V1.0) :

- `cargo audit` et `cargo deny` (blocage des licences contaminantes incompatibles avec Apache-2.0).
- `pnpm audit --frozen-lockfile` pour `apps/studio`.
- Scan de secrets automatisé (`gitleaks`) en CI sur chaque PR.
- SBOM double (CycloneDX/SPDX couvrant Rust et JS), signatures **Sigstore Cosign** et **npm Trusted Publishing (OIDC)** à partir de la V1.0.
